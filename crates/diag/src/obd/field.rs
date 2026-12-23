//! A wire PID identifies a record. Its fields have stable numeric keys so a
//! saved gauge can select one sensor without asking the car for it twice.
use super::catalog::RECORDS;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pid {
    /// Low byte is the wire PID. High byte zero preserves existing selections.
    pub id: u16,
    pub unit: &'static str,
    pub min: f64,
    pub max: f64,
    bit: usize,
    width: usize,
    scale: f64,
    offset: f64,
    signed: bool,
    support: Option<usize>,
    compression: Option<bool>,
    unavailable: Option<usize>,
    skip_max: bool,
}

pub(super) const fn field(
    id: u16,
    unit: &'static str,
    (bit, width): (usize, usize),
    (scale, offset): (f64, f64),
    (min, max): (f64, f64),
) -> Pid {
    Pid {
        id,
        unit,
        min,
        max,
        bit,
        width,
        scale,
        offset,
        signed: false,
        support: None,
        compression: None,
        unavailable: None,
        skip_max: false,
    }
}

fn set(bytes: &[u8], bit: usize) -> bool {
    bytes
        .get(bit / 8)
        .is_some_and(|b| b & (0x80 >> (bit % 8)) != 0)
}

impl Pid {
    pub(super) const fn compression(mut self, diesel: bool) -> Self {
        self.compression = Some(diesel);
        self
    }

    pub(super) const fn signed(mut self) -> Self {
        self.signed = true;
        self
    }
    pub(super) const fn when(mut self, bit: usize) -> Self {
        self.support = Some(bit);
        self
    }
    pub(super) const fn unless(mut self, bit: usize) -> Self {
        self.unavailable = Some(bit);
        self
    }
    pub(super) const fn skip_max(mut self) -> Self {
        self.skip_max = true;
        self
    }
    pub(super) fn optional(&self) -> bool {
        self.support.is_some()
    }
    pub(super) fn len(&self) -> usize {
        (self.bit + self.width).div_ceil(8)
    }

    pub(super) fn present(&self, data: &[u8]) -> bool {
        data.len() >= self.len()
            && self
                .compression
                .is_none_or(|diesel| set(data, 12) == diesel)
            && self.support.is_none_or(|bit| set(data, bit))
    }

    pub fn decode(&self, data: &[u8]) -> Option<f64> {
        if !self.present(data) || self.unavailable.is_some_and(|bit| set(data, bit)) {
            return None;
        }
        // A record can exceed 32 bytes. Extract just this field, MSB first.
        let raw = (self.bit..self.bit + self.width)
            .fold(0_i64, |v, bit| v << 1 | i64::from(set(data, bit)));
        let modulus = 1_i64 << self.width;
        if self.skip_max && raw == modulus - 1 {
            return None;
        }
        let value = if self.signed && raw >= modulus / 2 {
            raw - modulus
        } else {
            raw
        };
        Some(value as f64 * self.scale + self.offset)
    }

    /// The simulator emits byte-aligned scalar readings.
    pub(crate) fn encode(&self, value: f64) -> Vec<u8> {
        debug_assert!(self.bit == 0 && self.width.is_multiple_of(8) && !self.signed);
        let most = (1u64 << self.width) - 1;
        let raw = ((value - self.offset) / self.scale)
            .round()
            .clamp(0., most as f64) as u64;
        raw.to_be_bytes()[8 - self.len()..].to_vec()
    }
}

pub(super) fn record(id: u8) -> Option<(usize, &'static [Pid])> {
    let index = RECORDS.binary_search_by_key(&id, |r| r.0).ok()?;
    let (_, len, fields) = RECORDS[index];
    Some((len, fields))
}

pub fn find(id: u8) -> Option<&'static Pid> {
    record(id)?.1.first()
}

pub fn signal(id: u16) -> Option<&'static Pid> {
    record(id as u8)?.1.get(usize::from(id >> 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_fit_their_records_and_use_unique_stable_keys() {
        for &(wire, len, fields) in RECORDS {
            assert_ne!(wire % 32, 0);
            assert!(!fields.is_empty());
            for (i, pid) in fields.iter().enumerate() {
                assert_eq!(pid.id, wire as u16 | (i as u16) << 8);
                assert_eq!(signal(pid.id), Some(pid));
                assert!(pid.min < pid.max && pid.width <= 32 && pid.len() <= len);
                assert!(
                    pid.support
                        .into_iter()
                        .chain(pid.unavailable)
                        .all(|bit| bit < len * 8)
                );
            }
        }
    }

    #[test]
    fn encodes_what_it_decodes() {
        for &(_, _, fields) in RECORDS {
            let pid = &fields[0];
            if pid.bit != 0 || !pid.width.is_multiple_of(8) || pid.signed {
                continue;
            }
            let middle = (pid.min + pid.max) / 2.0;
            let back = pid.decode(&pid.encode(middle)).unwrap();
            assert!(
                (back - middle).abs() <= pid.scale,
                "{:02X}: {back} for {middle}",
                pid.id
            );
        }
        assert_eq!(find(0x05).unwrap().encode(-100.0), [0]);
    }

    #[test]
    fn decodes_a_late_timer_and_skips_inactive_and_unavailable_sensors() {
        let mut timers = [0; 41];
        timers[0] = 16;
        timers[37..].copy_from_slice(&1234567u32.to_be_bytes());
        assert_eq!(signal(0x981).unwrap().decode(&timers), Some(1234567.));
        assert_eq!(signal(0x81).unwrap().decode(&timers), None);
        assert_eq!(signal(0x83).unwrap().decode(&[0x11, 0, 42]), None);
        assert_eq!(
            signal(0x19a).unwrap().decode(&[4, 0, 0, 0, 255, 246]),
            Some(-1.)
        );
        assert_eq!(signal(0x5d).unwrap().decode(&[105, 0]), Some(0.));
    }
}
