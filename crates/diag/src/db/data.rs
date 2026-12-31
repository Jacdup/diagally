//! How one value is packed into request and response bytes, and how it is shown.
//! Port of ddt4all's `ecu_data.py` and `data_item.py`.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;

use serde::{Deserialize, Deserializer, Serialize};

use crate::hex;

/// Byte order of multi-byte values: set per ECU file, optionally overridden per item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
pub enum Endian {
    Little,
    /// Anything other than "Little" is big endian, as in ddt4all.
    #[default]
    #[serde(other)]
    Big,
}

/// Where a value sits in a request or response.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct DataItem {
    /// 1-based index of the first byte.
    #[serde(rename = "firstbyte")]
    pub first_byte: usize,
    /// Bits to skip: from the MSB of the first byte (big endian) or the LSB of the
    /// last byte (little endian).
    #[serde(rename = "bitoffset")]
    pub bit_offset: usize,
    /// Overrides the ECU file's byte order.
    pub endian: Option<Endian>,
}

impl DataItem {
    fn is_little_endian(&self, ecu_endian: Endian) -> bool {
        self.endian.unwrap_or(ecu_endian) == Endian::Little
    }

    /// The bytes a `bits`-wide value covers, and the MSB-first bit index where it
    /// starts inside them.
    fn window(&self, bits: usize, ecu_endian: Endian) -> Option<(Range<usize>, usize)> {
        let first = self.first_byte.checked_sub(1)?;
        let len = (bits + self.bit_offset).div_ceil(8);
        let start = if self.is_little_endian(ecu_endian) {
            len * 8 - self.bit_offset - bits
        } else {
            self.bit_offset
        };
        Some((first..first + len, start))
    }
}

/// A data definition: width, type, scaling and value labels.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct EcuData {
    /// 0 for the few real definitions with a negative size: they decode to nothing,
    /// as in ddt4all, without stopping the rest of the file from loading.
    #[serde(rename = "bitscount", deserialize_with = "size")]
    pub bits_count: usize,
    /// Byte length for ASCII data; also selects the sign bit (8 or 16 bits only).
    #[serde(rename = "bytescount")]
    pub bytes_count: usize,
    #[serde(rename = "bytesascii")]
    pub bytes_ascii: bool,
    pub scaled: bool,
    pub signed: bool,
    pub step: f64,
    pub offset: f64,
    #[serde(rename = "divideby")]
    pub divide_by: f64,
    /// Display format such as "0.00": only the digit count after the '.' is used.
    pub format: String,
    pub unit: String,
    pub comment: String,
    pub description: String,
    /// Labels for raw values of unscaled data.
    pub lists: BTreeMap<i128, String>,
}

impl Default for EcuData {
    fn default() -> Self {
        Self {
            bits_count: 8,
            bytes_count: 1,
            bytes_ascii: false,
            scaled: false,
            signed: false,
            step: 1.0,
            offset: 0.0,
            divide_by: 1.0,
            format: String::new(),
            unit: String::new(),
            comment: String::new(),
            description: String::new(),
            lists: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    /// The input can't be read as this data's type.
    InvalidValue(String),
    /// The input doesn't fit the data's width or sign.
    OutOfRange(String),
    /// A little-endian value spanning bytes but not a whole number of them: its
    /// bytes can't be reversed. ddt4all's encoder disagrees with its own decoder here.
    UnsupportedLittleEndian,
    /// The request definition can't take the value.
    InvalidRequest(String),
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidValue(input) => write!(f, "invalid value {input:?}"),
            Self::OutOfRange(input) => write!(f, "value {input:?} is out of range"),
            Self::UnsupportedLittleEndian => {
                f.write_str("writing this little-endian value is not supported")
            }
            Self::InvalidRequest(reason) => write!(f, "invalid request: {reason}"),
        }
    }
}

impl std::error::Error for EncodeError {}

impl EcuData {
    /// The value's bits, right-aligned in `ceil(bits / 8)` bytes, in display byte
    /// order. `None` if the response is too short.
    pub fn raw(&self, response: &[u8], item: &DataItem, ecu_endian: Endian) -> Option<Vec<u8>> {
        if self.bits_count == 0 {
            return None;
        }
        let (range, start) = item.window(self.bits_count, ecu_endian)?;
        let mut raw = read_bits(response.get(range)?, start, self.bits_count);
        if item.is_little_endian(ecu_endian) {
            raw.reverse();
        }
        Some(raw)
    }

    /// The value as ddt4all shows it: text, a list label, a scaled number, or
    /// lowercase hex. `None` if the response is too short or the scaling is invalid.
    pub fn display(&self, response: &[u8], item: &DataItem, ecu_endian: Endian) -> Option<String> {
        let raw = self.raw(response, item, ecu_endian)?;
        if self.bytes_ascii {
            // Invalid UTF-8 is dropped, as in ddt4all.
            return Some(raw.utf8_chunks().map(|chunk| chunk.valid()).collect());
        }
        // Values wider than 64 bits can't be list keys or scaled numbers.
        let value = to_u64(&raw).map(|v| self.apply_sign(v));
        if !self.scaled {
            let label = value.and_then(|v| self.lists.get(&v));
            return Some(label.cloned().unwrap_or_else(|| hex::lower(&raw)));
        }
        if self.divide_by == 0.0 {
            return None;
        }
        let result = (value? as f64 * self.step + self.offset) / self.divide_by;
        Some(match self.format.split('.').nth(1) {
            Some(decimals) => format!("{:.*}", decimals.len(), result),
            // `+ 0.0` turns -0.0 into 0.0, so it shows as "0".
            None if result.fract() == 0.0 => format!("{:.0}", result + 0.0),
            None => python_float(result),
        })
    }

    /// Writes `input` into `request` at `item`'s position. `input` is text for ASCII
    /// data, a decimal number for scaled data, or a list label or hex otherwise.
    ///
    /// Unlike ddt4all, rounds scaled input to the nearest step instead of truncating
    /// (0.3 with step 0.1 writes 3, not 2), rejects values that don't fit, and
    /// writes little-endian values as [`EcuData::raw`] reads them, bytes reversed.
    pub fn encode(
        &self,
        input: &str,
        request: &mut [u8],
        item: &DataItem,
        ecu_endian: Endian,
    ) -> Result<(), EncodeError> {
        if self.bits_count == 0 {
            return Err(EncodeError::InvalidRequest("data has no size".into()));
        }
        let mut value = fit(&self.parse_input(input)?, self.bits_count)
            .ok_or_else(|| EncodeError::OutOfRange(input.to_owned()))?;
        let outside = || EncodeError::InvalidRequest("data item lies outside the request".into());
        let (range, start) = item
            .window(self.bits_count, ecu_endian)
            .ok_or_else(outside)?;
        if item.is_little_endian(ecu_endian) && range.len() > 1 {
            if !self.bits_count.is_multiple_of(8) {
                return Err(EncodeError::UnsupportedLittleEndian);
            }
            value.reverse();
        }
        let window = request.get_mut(range).ok_or_else(outside)?;
        write_bits(window, start, self.bits_count, &value);
        Ok(())
    }

    /// The input's raw value as big-endian bytes of any length.
    fn parse_input(&self, input: &str) -> Result<Vec<u8>, EncodeError> {
        let invalid = || EncodeError::InvalidValue(input.to_owned());
        let out_of_range = || EncodeError::OutOfRange(input.to_owned());
        if self.bytes_ascii {
            if !input.is_ascii() {
                return Err(invalid());
            }
            // Space-padded or truncated to the field, as in ddt4all.
            let mut text = input.as_bytes().to_vec();
            text.resize(self.bytes_count, b' ');
            return Ok(text);
        }
        if self.scaled {
            let number: f64 = input.trim().parse().map_err(|_| invalid())?;
            let raw = ((number * self.divide_by - self.offset) / self.step).round();
            if !raw.is_finite() {
                return Err(invalid());
            }
            // `as` saturates; out-of-range values are rejected by `int_to_raw` or `fit`.
            return self.int_to_raw(raw as i128).ok_or_else(out_of_range);
        }
        if let Some(&key) = self
            .lists
            .iter()
            .find(|(_, label)| *label == input)
            .map(|(k, _)| k)
        {
            return self.int_to_raw(key).ok_or_else(out_of_range);
        }
        let digits: String = input.split_whitespace().collect();
        if digits.is_empty() {
            return Err(invalid());
        }
        let digits = if digits.len() % 2 == 1 {
            format!("0{digits}")
        } else {
            digits
        };
        hex::parse(&digits).ok_or_else(invalid)
    }

    /// Two's complement over the sign bit `display` reads, for signed 1- and 2-byte data.
    fn int_to_raw(&self, value: i128) -> Option<Vec<u8>> {
        let raw = match self.sign_width() {
            Some(width) => {
                let half = 1i128 << (width - 1);
                if !(-half..half).contains(&value) {
                    return None;
                }
                value.rem_euclid(1 << width)
            }
            None if value >= 0 => value,
            None => return None,
        };
        Some(raw.to_be_bytes().to_vec())
    }

    fn apply_sign(&self, value: u64) -> i128 {
        let value = i128::from(value);
        match self.sign_width() {
            // Same as ddt4all: only the sign bit and the bits below it count.
            Some(width) => {
                let sign = 1i128 << (width - 1);
                -(value & sign) | (value & (sign - 1))
            }
            None => value,
        }
    }

    fn sign_width(&self) -> Option<u32> {
        match (self.signed, self.bytes_count) {
            (true, 1) => Some(8),
            (true, 2) => Some(16),
            _ => None,
        }
    }
}

/// `x` as Python's `str(float)` writes it, which ddt4all users know: shortest
/// round-trip digits, in exponent form below 1e-4 ("1.5e-07"). Python also uses
/// exponents from 1e16 up, but those values are whole and never reach here.
pub(crate) fn python_float(x: f64) -> String {
    if x == 0.0 || x.abs() >= 1e-4 {
        return x.to_string();
    }
    let scientific = format!("{x:e}");
    let (mantissa, exponent) = scientific.split_once('e').expect("{:e} has an exponent");
    let exponent: i32 = exponent.parse().expect("{:e} exponent is an integer");
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{mantissa}e{sign}{:02}", exponent.abs())
}

fn size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<usize, D::Error> {
    Ok(usize::try_from(i64::deserialize(deserializer)?).unwrap_or(0))
}

fn to_u64(bytes: &[u8]) -> Option<u64> {
    let first = bytes.iter().position(|&b| b != 0).unwrap_or(bytes.len());
    let significant = &bytes[first..];
    (significant.len() <= 8).then(|| {
        significant
            .iter()
            .fold(0, |acc, &b| acc << 8 | u64::from(b))
    })
}

/// `value` as exactly `ceil(bits / 8)` bytes, if it fits in `bits` bits.
fn fit(value: &[u8], bits: usize) -> Option<Vec<u8>> {
    let first = value.iter().position(|&b| b != 0).unwrap_or(value.len());
    let significant = &value[first..];
    let used_bits = significant
        .first()
        .map_or(0, |b| significant.len() * 8 - b.leading_zeros() as usize);
    if used_bits > bits {
        return None;
    }
    let mut out = vec![0; bits.div_ceil(8) - significant.len()];
    out.extend_from_slice(significant);
    Some(out)
}

/// Reads `len` bits from MSB-first bit index `start`, right-aligned in `ceil(len / 8)` bytes.
fn read_bits(src: &[u8], start: usize, len: usize) -> Vec<u8> {
    let mut out = vec![0; len.div_ceil(8)];
    let pad = out.len() * 8 - len;
    for i in 0..len {
        set_bit(&mut out, pad + i, bit(src, start + i));
    }
    out
}

/// Writes the low `len` bits of right-aligned `value` at MSB-first bit index `start`.
fn write_bits(dst: &mut [u8], start: usize, len: usize, value: &[u8]) {
    let pad = value.len() * 8 - len;
    for i in 0..len {
        set_bit(dst, start + i, bit(value, pad + i));
    }
}

fn bit(bytes: &[u8], index: usize) -> bool {
    bytes[index / 8] & (0x80 >> (index % 8)) != 0
}

fn set_bit(bytes: &mut [u8], index: usize, on: bool) {
    let mask = 0x80 >> (index % 8);
    if on {
        bytes[index / 8] |= mask;
    } else {
        bytes[index / 8] &= !mask;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(json: &str) -> EcuData {
        serde_json::from_str(json).unwrap()
    }

    fn item(json: &str) -> DataItem {
        serde_json::from_str(json).unwrap()
    }

    fn bytes(text: &str) -> Vec<u8> {
        hex::parse(text).unwrap()
    }

    fn raw_hex(data: &EcuData, response: &str, item: &DataItem, ecu: Endian) -> Option<String> {
        data.raw(&bytes(response), item, ecu)
            .map(|raw| hex::lower(&raw))
    }

    // The next five tests are ported from ddt4all's tests/unit/core/ecu/test_ecu_data.py.

    #[test]
    fn little_endian_reverses_bytes() {
        let little = item(r#"{"firstbyte": 1, "endian": "Little"}"#);
        for (response, bits, expected) in [
            ("72 0B", 16, "0b72"),
            ("11 22 33", 24, "332211"),
            ("11 22 33 44", 32, "44332211"),
        ] {
            let data = data(&format!(r#"{{"bitscount": {bits}}}"#));
            assert_eq!(
                raw_hex(&data, response, &little, Endian::Big).as_deref(),
                Some(expected)
            );
        }
    }

    #[test]
    fn item_endian_overrides_ecu_endian() {
        let data = data(r#"{"bitscount": 16}"#);
        let little = item(r#"{"firstbyte": 1, "endian": "Little"}"#);
        let big = item(r#"{"firstbyte": 1, "endian": "Big"}"#);
        assert_eq!(
            raw_hex(&data, "720B", &little, Endian::Big).as_deref(),
            Some("0b72")
        );
        assert_eq!(
            raw_hex(&data, "720B", &big, Endian::Little).as_deref(),
            Some("720b")
        );
    }

    #[test]
    fn decodes_signed_little_endian_sensor_value() {
        let data = data(r#"{"bitscount": 16, "bytescount": 2, "scaled": true, "signed": true}"#);
        let item = item(r#"{"firstbyte": 1, "endian": "Little"}"#);
        assert_eq!(
            data.display(&bytes("D903"), &item, Endian::Big).as_deref(),
            Some("985")
        );
    }

    #[test]
    fn decodes_value_at_byte_seven() {
        let data = data(r#"{"bitscount": 16}"#);
        let item = item(r#"{"firstbyte": 7, "endian": "Little"}"#);
        let response = format!("61A20000000072 0B{}", "00".repeat(62));
        assert_eq!(
            raw_hex(&data, &response, &item, Endian::Big).as_deref(),
            Some("0b72")
        );
    }

    #[test]
    fn little_endian_respects_bit_offset() {
        let data = data(r#"{"bitscount": 8}"#);
        let item = item(r#"{"firstbyte": 1, "bitoffset": 7, "endian": "Little"}"#);
        assert_eq!(
            raw_hex(&data, "FF01", &item, Endian::Big).as_deref(),
            Some("fe")
        );
        assert_eq!(raw_hex(&data, "FF", &item, Endian::Big), None);
    }

    #[test]
    fn display_uses_labels_ascii_and_format() {
        let first = item(r#"{"firstbyte": 1}"#);
        let mode = data(r#"{"lists": {"1": "ON", "2": "OFF"}}"#);
        assert_eq!(
            mode.display(&[2], &first, Endian::Big).as_deref(),
            Some("OFF")
        );
        assert_eq!(
            mode.display(&[3], &first, Endian::Big).as_deref(),
            Some("03")
        );

        let text = data(r#"{"bitscount": 24, "bytescount": 3, "bytesascii": true}"#);
        assert_eq!(
            text.display(b"V\xFFF1", &first, Endian::Big).as_deref(),
            Some("VF")
        );

        let volts = data(r#"{"scaled": true, "step": 0.1, "format": "0.00", "unit": "V"}"#);
        assert_eq!(
            volts.display(&[125], &first, Endian::Big).as_deref(),
            Some("12.50")
        );
        let zero = data(r#"{"scaled": true, "divideby": 0}"#);
        assert_eq!(zero.display(&[1], &first, Endian::Big), None);
    }

    #[test]
    fn ascii_encoding_preserves_leading_zero_bytes() {
        let field = data(r#"{"bitscount":24,"bytescount":3,"bytesascii":true}"#);
        let mut request = [0xff; 3];
        field
            .encode(
                "\x00A0",
                &mut request,
                &item(r#"{"firstbyte":1}"#),
                Endian::Big,
            )
            .unwrap();
        assert_eq!(request, [0, 65, 48]);
    }

    #[test]
    fn encode_round_trips_with_display() {
        let at_two = item(r#"{"firstbyte": 2, "bitoffset": 4}"#);
        let temp = data(
            r#"{"bitscount": 12, "bytescount": 2, "scaled": true, "step": 0.1, "offset": -40, "format": "0.0"}"#,
        );
        let mut request = bytes("2E1234FF");
        temp.encode("21.3", &mut request, &at_two, Endian::Big)
            .unwrap();
        // 21.3 °C -> raw 613 = 0x265, written after the first nibble of byte 2.
        assert_eq!(hex::upper(&request), "2E1265FF");
        assert_eq!(
            temp.display(&request, &at_two, Endian::Big).as_deref(),
            Some("21.3")
        );
    }

    #[test]
    fn encode_rounds_instead_of_truncating() {
        let first = item(r#"{"firstbyte": 1}"#);
        let data = data(r#"{"scaled": true, "step": 0.1}"#);
        let mut request = [0];
        data.encode("0.3", &mut request, &first, Endian::Big)
            .unwrap();
        assert_eq!(request, [3]);
    }

    #[test]
    fn encode_accepts_labels_and_signed_values() {
        let first = item(r#"{"firstbyte": 1}"#);
        let mode = data(r#"{"lists": {"1": "ON", "2": "OFF"}}"#);
        let mut request = [0];
        mode.encode("OFF", &mut request, &first, Endian::Big)
            .unwrap();
        assert_eq!(request, [2]);

        let offset = data(r#"{"bitscount": 16, "bytescount": 2, "scaled": true, "signed": true}"#);
        let mut request = [0, 0];
        offset
            .encode("-2", &mut request, &first, Endian::Big)
            .unwrap();
        assert_eq!(request, [0xFF, 0xFE]);
        assert_eq!(
            offset.display(&request, &first, Endian::Big).as_deref(),
            Some("-2")
        );
    }

    #[test]
    fn encode_rejects_values_that_do_not_fit() {
        let first = item(r#"{"firstbyte": 1}"#);
        let nibble = data(r#"{"bitscount": 4}"#);
        let signed = data(r#"{"scaled": true, "signed": true}"#);
        let unsigned = data(r#"{"scaled": true}"#);
        let mut request = [0];
        let out_of_range = |s: &str| Err(EncodeError::OutOfRange(s.into()));
        assert_eq!(
            nibble.encode("1F", &mut request, &first, Endian::Big),
            out_of_range("1F")
        );
        assert_eq!(
            signed.encode("128", &mut request, &first, Endian::Big),
            out_of_range("128")
        );
        assert_eq!(
            signed.encode("-129", &mut request, &first, Endian::Big),
            out_of_range("-129")
        );
        assert_eq!(
            unsigned.encode("-1", &mut request, &first, Endian::Big),
            out_of_range("-1")
        );
        assert_eq!(
            request,
            [0],
            "a rejected value must leave the request untouched"
        );
    }

    #[test]
    fn encode_rejects_bad_input_and_positions() {
        let hex_data = data("{}");
        let first = item(r#"{"firstbyte": 1}"#);
        let mut request = [0];
        assert!(matches!(
            hex_data.encode("XY", &mut request, &first, Endian::Big),
            Err(EncodeError::InvalidValue(_))
        ));
        assert!(matches!(
            hex_data.encode("", &mut request, &first, Endian::Big),
            Err(EncodeError::InvalidValue(_))
        ));
        let beyond = item(r#"{"firstbyte": 2}"#);
        assert!(matches!(
            hex_data.encode("01", &mut request, &beyond, Endian::Big),
            Err(EncodeError::InvalidRequest(_))
        ));
        let odd = data(r#"{"bitscount": 12}"#);
        let mut request = [0, 0];
        assert_eq!(
            odd.encode("102", &mut request, &first, Endian::Little),
            Err(EncodeError::UnsupportedLittleEndian)
        );
    }

    #[test]
    fn writes_little_endian_values_as_it_reads_them() {
        let wide = data(r#"{"bitscount": 16}"#);
        let aligned = item(r#"{"firstbyte": 2}"#);
        let shifted = item(r#"{"firstbyte": 2, "bitoffset": 4}"#);
        for (item, written) in [
            (aligned, [0xAA, 0x34, 0x12, 0xAA]),
            (shifted, [0xAA, 0xA3, 0x41, 0x2A]),
        ] {
            let mut request = [0xAA; 4];
            wide.encode("1234", &mut request, &item, Endian::Little)
                .unwrap();
            assert_eq!(request, written);
            assert_eq!(
                wide.display(&request, &item, Endian::Little).unwrap(),
                "1234"
            );
        }
    }

    #[test]
    fn formats_numbers_like_python() {
        assert_eq!(python_float(0.1), "0.1");
        assert_eq!(python_float(-12.25), "-12.25");
        assert_eq!(python_float(0.0001), "0.0001");
        assert_eq!(python_float(1e-5), "1e-05");
        assert_eq!(
            python_float(-1.525900000020023e-7),
            "-1.525900000020023e-07"
        );
        assert_eq!(python_float(3.268e-123), "3.268e-123");
    }

    #[test]
    fn negative_size_loads_as_unusable() {
        let broken = data(r#"{"bitscount": -6, "bytescount": 0}"#);
        let first = item(r#"{"firstbyte": 1}"#);
        assert_eq!(broken.bits_count, 0);
        assert_eq!(broken.display(&[0xFF], &first, Endian::Big), None);
        assert!(matches!(
            broken.encode("0", &mut [0xFF], &first, Endian::Big),
            Err(EncodeError::InvalidRequest(_))
        ));
    }

    #[test]
    fn encode_preserves_neighbouring_bits() {
        let flag = data(r#"{"bitscount": 1}"#);
        let bit3 = item(r#"{"firstbyte": 1, "bitoffset": 3}"#);
        let mut request = [0xFF];
        flag.encode("0", &mut request, &bit3, Endian::Big).unwrap();
        assert_eq!(request, [0b1110_1111]);
        let little_bit3 = item(r#"{"firstbyte": 1, "bitoffset": 3, "endian": "Little"}"#);
        flag.encode("0", &mut request, &little_bit3, Endian::Big)
            .unwrap();
        assert_eq!(request, [0b1110_0111]);
    }
}
