//! Negative responses: `7F <service> <code>` in KWP2000 and UDS.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegativeResponse {
    /// The rejected request's service ID.
    pub service: u8,
    pub code: u8,
}

impl NegativeResponse {
    /// First byte of every negative response.
    pub const SID: u8 = 0x7F;
    /// "Request correctly received, response pending": the real reply follows.
    pub const RESPONSE_PENDING: u8 = 0x78;

    pub fn parse(reply: &[u8]) -> Option<Self> {
        match *reply {
            [Self::SID, service, code, ..] => Some(Self { service, code }),
            _ => None,
        }
    }

    pub fn is_pending(&self) -> bool {
        self.code == Self::RESPONSE_PENDING
    }

    /// The code's meaning, from ddt4all's table (ISO 14229 and KWP2000 codes).
    pub fn description(&self) -> &'static str {
        match self.code {
            0x10 => "General reject",
            0x11 => "Service not supported",
            0x12 => "Sub-function not supported",
            0x13 => "Incorrect message length or invalid format",
            0x21 => "Busy, repeat request",
            0x22 => "Conditions not correct",
            0x23 => "Routine not complete",
            0x24 => "Request sequence error",
            0x31 => "Request out of range",
            0x33 => "Security access denied",
            0x35 => "Invalid key",
            0x36 => "Exceeded number of attempts",
            0x37 => "Required time delay not expired",
            0x40 => "Download not accepted",
            0x41 => "Improper download type",
            0x42 => "Cannot download to specified address",
            0x43 => "Cannot download number of bytes requested",
            0x50 => "Upload not accepted",
            0x51 => "Improper upload type",
            0x52 => "Cannot upload from specified address",
            0x53 => "Cannot upload number of bytes requested",
            0x70 => "Upload/download not accepted",
            0x71 => "Transfer data suspended",
            0x72 => "General programming failure",
            0x73 => "Wrong block sequence counter",
            0x74 => "Illegal address in block transfer",
            0x75 => "Illegal byte count in block transfer",
            0x76 => "Illegal block transfer type",
            0x77 => "Block transfer data checksum error",
            0x78 => "Request received, response pending",
            0x79 => "Incorrect byte count during block transfer",
            0x7E => "Sub-function not supported in active session",
            0x7F => "Service not supported in active session",
            0x80 => "Service not supported in active diagnostic mode",
            0x81 => "RPM too high",
            0x82 => "RPM too low",
            0x83 => "Engine is running",
            0x84 => "Engine is not running",
            0x85 => "Engine run time too low",
            0x86 => "Temperature too high",
            0x87 => "Temperature too low",
            0x88 => "Vehicle speed too high",
            0x89 => "Vehicle speed too low",
            0x8A => "Throttle/pedal too high",
            0x8B => "Throttle/pedal too low",
            0x8C => "Transmission range in neutral",
            0x8D => "Transmission range in gear",
            0x8F => "Brake switch not closed",
            0x90 => "Shifter lever not in park",
            0x91 => "Torque converter clutch locked",
            0x92 => "Voltage too high",
            0x93 => "Voltage too low",
            _ => "Unregistered error",
        }
    }
}

impl fmt::Display for NegativeResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} (service {:02X}, code {:02X})",
            self.description(),
            self.service,
            self.code
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_negative_replies_only() {
        assert_eq!(
            NegativeResponse::parse(&[0x7F, 0x22, 0x31]),
            Some(NegativeResponse {
                service: 0x22,
                code: 0x31
            })
        );
        assert_eq!(NegativeResponse::parse(&[0x7F, 0x22]), None);
        assert_eq!(NegativeResponse::parse(&[0x62, 0xF1, 0x90]), None);
    }

    #[test]
    fn describes_codes() {
        let pending = NegativeResponse::parse(&[0x7F, 0x31, 0x78, 0xAA]).unwrap();
        assert!(pending.is_pending());
        assert_eq!(
            pending.to_string(),
            "Request received, response pending (service 31, code 78)"
        );
        let unknown = NegativeResponse {
            service: 0x22,
            code: 0xFE,
        };
        assert!(!unknown.is_pending());
        assert_eq!(unknown.description(), "Unregistered error");
    }
}
