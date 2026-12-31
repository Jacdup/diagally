//! Fault codes (DTCs): the requests that read and clear them, and splitting a
//! fault-read reply into faults. Port of ddt4all's `readDTC` and `clearDTC`.

use std::collections::BTreeMap;

use super::{EcuFile, EncodeError, Request};

/// Requests that read faults, by preference.
const READ: [&str; 2] = ["ReadDTCInformation.ReportDTC", "ReadDTC"];
/// Requests that clear all faults, by preference.
const CLEAR: [&str; 3] = [
    "ClearDiagnosticInformation.All",
    "ClearDTC",
    "Clear Diagnostic Information",
];
/// Sent to clear faults when the ECU file defines no request for it, as in ddt4all.
const DEFAULT_CLEAR: [u8; 3] = [0x14, 0xFF, 0x00];

/// One fault: the display value of each of its fields, by field name.
pub type Fault = BTreeMap<String, String>;

/// Partial replies can establish presence, never absence.
#[derive(serde::Serialize)]
pub struct FaultList {
    pub faults: Vec<Fault>,
    pub complete: bool,
}

impl EcuFile {
    pub fn fault_read_request(&self) -> Option<&Request> {
        self.named(&READ)
    }

    /// The bytes that clear all faults: the ECU's own request, or 14 FF 00.
    pub fn fault_clear_request(&self) -> Result<Vec<u8>, EncodeError> {
        match self.named(&CLEAR) {
            Some(request) => self.build_request(request, &[]),
            None => Ok(DEFAULT_CLEAR.to_vec()),
        }
    }

    /// The faults in a reply to `request` (from `fault_read_request`). Each fault
    /// record is decoded with the request's outputs, which describe the first
    /// record; header outputs (fault count, status mask) are left out, though
    /// ddt4all shows them with every fault. `None` if the reply can't be split:
    /// it is too short or the request gives no record length.
    pub fn decode_faults(&self, request: &Request, reply: &[u8]) -> Option<Vec<Fault>> {
        self.decode_fault_list(request, reply)
            .map(|list| list.faults)
    }

    pub fn decode_fault_list(&self, request: &Request, reply: &[u8]) -> Option<FaultList> {
        let record_len = request.shift_bytes_count;
        let (header, count) = match *reply {
            _ if record_len == 0 => return None,
            // UDS reportDTCByStatusMask: 59 02 <availability mask>, then records.
            [0x59, 0x02, ..] => (3, reply.len().saturating_sub(3) / record_len),
            // KWP2000: <service> <count>, then records.
            [_, count, ..] => (2, usize::from(count)),
            _ => return None,
        };
        let faults: Vec<_> = (0..count)
            .map(|i| {
                // Each record is read with the first record's positions.
                let record = reply.get(i * record_len..).unwrap_or_default();
                request
                    .outputs
                    .iter()
                    .filter(|(_, item)| item.first_byte > header)
                    .filter_map(|(name, item)| {
                        let value = self.data.get(name)?.display(record, item, self.endian)?;
                        Some((name.clone(), value))
                    })
                    .collect::<Fault>()
            })
            // A count larger than the reply leaves empty records.
            .filter(|fault| !fault.is_empty())
            .collect();
        let complete = reply.len().checked_sub(header) == Some(count.checked_mul(record_len)?)
            && faults.len() == count;
        Some(FaultList { faults, complete })
    }

    fn named(&self, names: &[&str]) -> Option<&Request> {
        names
            .iter()
            .find_map(|name| self.requests.iter().find(|r| r.name == *name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex;

    const ECU: &str = r#"{
        "devices": [],
        "requests": [
            {"name": "ReadDTC", "sentbytes": "17FF00", "shiftbytescount": 3, "receivebyte_dataitems": {
                "NDTC": {"firstbyte": 2}, "FirstDTC": {"firstbyte": 3}, "Status DTC": {"firstbyte": 5}}},
            {"name": "ReadDTCInformation.ReportDTC", "sentbytes": "1902FF", "shiftbytescount": 4,
                "receivebyte_dataitems": {
                "DTCStatusAvailabilityMask": {"firstbyte": 3},
                "DTCDeviceIdentifier": {"firstbyte": 4},
                "DTCFailureType": {"firstbyte": 6},
                "DTCStatus.testFailed": {"firstbyte": 7, "bitoffset": 7}}},
            {"name": "NoRecordLength", "sentbytes": "1902FF", "receivebyte_dataitems": {}},
            {"name": "ClearDTC", "sentbytes": "14FFFFFF"}
        ],
        "data": {
            "NDTC": {},
            "FirstDTC": {"bitscount": 16, "bytescount": 2, "lists": {"291": "Injector 1"}},
            "Status DTC": {"lists": {"224": "Present", "32": "Stored"}},
            "DTCStatusAvailabilityMask": {},
            "DTCDeviceIdentifier": {"bitscount": 16, "bytescount": 2,
                "lists": {"36882": "Battery voltage", "37428": "Door switch"}},
            "DTCFailureType": {"lists": {"22": "Circuit voltage below threshold"}},
            "DTCStatus.testFailed": {"bitscount": 1, "lists": {"0": "No", "1": "Yes"}}
        }
    }"#;

    fn ecu() -> EcuFile {
        EcuFile::from_json(ECU.as_bytes()).unwrap()
    }

    fn faults(ecu: &EcuFile, request: &str, reply: &str) -> Option<Vec<Fault>> {
        let request = ecu.request(request).unwrap();
        ecu.decode_faults(request, &hex::parse(reply).unwrap())
    }

    fn fault(fields: &[(&str, &str)]) -> Fault {
        fields
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn prefers_the_uds_read_request() {
        let ecu = ecu();
        assert_eq!(
            ecu.fault_read_request().unwrap().name,
            "ReadDTCInformation.ReportDTC"
        );
    }

    #[test]
    fn clears_with_own_request_or_default() {
        assert_eq!(
            ecu().fault_clear_request().unwrap(),
            [0x14, 0xFF, 0xFF, 0xFF]
        );
        let bare = EcuFile::from_json(br#"{"devices": [], "requests": [], "data": {}}"#).unwrap();
        assert!(bare.fault_read_request().is_none());
        assert_eq!(bare.fault_clear_request().unwrap(), [0x14, 0xFF, 0x00]);
    }

    #[test]
    fn splits_uds_reply_into_faults() {
        let ecu = ecu();
        let faults = faults(
            &ecu,
            "ReadDTCInformation.ReportDTC",
            "5902FF 90121609 92340008",
        );
        assert_eq!(
            faults.unwrap(),
            [
                fault(&[
                    ("DTCDeviceIdentifier", "Battery voltage"),
                    ("DTCFailureType", "Circuit voltage below threshold"),
                    ("DTCStatus.testFailed", "Yes"),
                ]),
                fault(&[
                    ("DTCDeviceIdentifier", "Door switch"),
                    ("DTCFailureType", "00"),
                    ("DTCStatus.testFailed", "No"),
                ]),
            ]
        );
    }

    #[test]
    fn splits_kwp_reply_into_faults() {
        let ecu = ecu();
        assert_eq!(
            faults(&ecu, "ReadDTC", "5702 0123E0 045620").unwrap(),
            [
                fault(&[("FirstDTC", "Injector 1"), ("Status DTC", "Present")]),
                fault(&[("FirstDTC", "0456"), ("Status DTC", "Stored")]),
            ]
        );
        // A count above what the reply holds yields only the faults present.
        let overcounted = faults(&ecu, "ReadDTC", "5703 0123E0 045620").unwrap();
        assert_eq!(overcounted.len(), 2);
    }

    #[test]
    fn no_faults() {
        let ecu = ecu();
        assert_eq!(
            faults(&ecu, "ReadDTCInformation.ReportDTC", "5902FF"),
            Some(vec![])
        );
        // Sample replies in real databases omit even the status mask.
        let uds = "ReadDTCInformation.ReportDTC";
        assert_eq!(faults(&ecu, uds, "5902"), Some(vec![]));
        assert_eq!(faults(&ecu, "ReadDTC", "5700"), Some(vec![]));
    }

    #[test]
    fn undecodable_replies() {
        let ecu = ecu();
        assert_eq!(faults(&ecu, "ReadDTC", "57"), None);
        assert_eq!(faults(&ecu, "NoRecordLength", "5902FF90121609"), None);
    }
}
