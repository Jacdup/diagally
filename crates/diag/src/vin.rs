//! Vehicle identification numbers: the CRC some ECUs keep beside the VIN
//! (ddt4all's "CRC calculator" plugin, `plugins/vin_crc.py`).

/// The CRC-16/X-25 of `vin`'s text, as ECUs store it: low byte first, in hex,
/// e.g. "6E90" for a CRC of 0x906E. ddt4all upper-cases the VIN first; so
/// does this.
pub fn crc(vin: &str) -> String {
    let mut crc: u16 = 0xFFFF;
    for byte in vin.trim().to_uppercase().bytes() {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0x8408
            } else {
                crc >> 1
            };
        }
    }
    let [low, high] = (!crc).to_le_bytes();
    format!("{low:02X}{high:02X}")
}

#[cfg(test)]
mod tests {
    use super::crc;

    #[test]
    fn computes_ddt4alls_crc() {
        // CRC-16/X-25's check value is 0x906E; ddt4all shows it byte-swapped.
        assert_eq!(crc("123456789"), "6E90");
        assert_eq!(crc(""), "0000");
        assert_eq!(crc("vf1abc"), crc("VF1ABC"));
    }
}
