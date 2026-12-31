//! One ECU's definition: how to reach it, its requests and its data.
//! Port of the JSON path of ddt4all's `ecu_file.py`, `ecu_request.py` and `ecu_device.py`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{DataItem, EcuData, EncodeError, Endian};
use crate::hex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Deserialize, Serialize)]
pub enum Protocol {
    #[serde(rename = "CAN")]
    Can,
    #[serde(rename = "KWP2000")]
    Kwp2000,
    /// ISO 9141 (K-line, 5-baud init).
    #[serde(rename = "ISO8")]
    Iso8,
    /// Diagnostics over IP, on the car's Ethernet. ddt4all's converter writes no
    /// protocol for these ECUs, whose files have neither a CAN nor a K-line
    /// section; the few other such files are of old ECUs no adapter reaches.
    #[serde(rename = "DoIP", alias = "")]
    Doip,
    /// Unknown.
    #[default]
    #[serde(other)]
    Other,
}

/// How to reach the ECU.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(default)]
pub struct Obd {
    pub protocol: Protocol,
    /// CAN request ID in hex, e.g. "745" or "18DA26F1".
    pub send_id: String,
    /// CAN response ID in hex.
    pub recv_id: String,
    /// CAN bit rate; 0 when unknown.
    pub baudrate: u32,
    /// KWP2000: fast init rather than 5-baud init.
    pub fastinit: bool,
    #[serde(rename = "slowInit", alias = "slowinit")]
    pub slow_init: Option<String>,
    /// Diagnostic address in hex, e.g. "26".
    #[serde(rename = "funcaddr")]
    pub address: String,
    /// ECU group, e.g. "Injection".
    #[serde(rename = "funcname")]
    pub group: String,
}

impl Default for Obd {
    fn default() -> Self {
        Self {
            protocol: Protocol::Other,
            send_id: "00".into(),
            recv_id: "00".into(),
            baudrate: 0,
            fastinit: false,
            slow_init: None,
            address: "00".into(),
            group: String::new(),
        }
    }
}

/// A component whose faults the ECU reports.
#[derive(Debug, Clone, Deserialize)]
pub struct Device {
    pub name: String,
    pub dtc: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Request {
    pub name: String,
    #[serde(default, rename = "minbytes")]
    pub min_bytes: usize,
    #[serde(default)]
    pub deny_sds: Vec<String>,
    /// Bytes to send, in hex, with placeholder bytes where inputs go.
    #[serde(default, rename = "sentbytes")]
    pub sent_bytes: String,
    /// A sample positive reply, in hex.
    #[serde(default, rename = "replybytes")]
    pub reply_bytes: String,
    /// Sent only on user action, never polled.
    #[serde(default, rename = "manualsend")]
    pub manual_send: bool,
    /// For fault reads: the length of one fault record in the response.
    #[serde(default, rename = "shiftbytescount")]
    pub shift_bytes_count: usize,
    #[serde(default, rename = "sendbyte_dataitems")]
    pub inputs: BTreeMap<String, DataItem>,
    #[serde(default, rename = "receivebyte_dataitems")]
    pub outputs: BTreeMap<String, DataItem>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EcuFile {
    #[serde(default, rename = "ecuname")]
    pub name: String,
    #[serde(default)]
    pub obd: Obd,
    #[serde(default)]
    pub endian: Endian,
    /// Optional exact request/reply pairs for Demo. Never consulted on a real connection.
    #[serde(default)]
    pub simulation: BTreeMap<String, String>,
    pub devices: Vec<Device>,
    pub requests: Vec<Request>,
    pub data: BTreeMap<String, EcuData>,
}

impl EcuFile {
    pub fn from_json(json: &[u8]) -> serde_json::Result<Self> {
        serde_json::from_slice(json)
    }

    /// Finds a request by name, ignoring case if there is no exact match.
    pub fn request(&self, name: &str) -> Option<&Request> {
        self.requests.iter().find(|r| r.name == name).or_else(|| {
            let name = name.to_lowercase();
            self.requests.iter().find(|r| r.name.to_lowercase() == name)
        })
    }

    /// Preview a complete manual write. Reject missing inputs and mappings
    /// that would overwrite the service or identifier.
    pub fn prepare_write(
        &self,
        name: &str,
        inputs: &BTreeMap<String, String>,
    ) -> Result<Vec<u8>, EncodeError> {
        let invalid = || EncodeError::InvalidRequest(name.into());
        let request = self.request(name).ok_or_else(invalid)?;
        let template = hex::parse(&request.sent_bytes).ok_or_else(invalid)?;
        let header = match template.first() {
            Some(0x2e) => 3,
            Some(0x3b) => 2,
            _ => return Err(invalid()),
        };
        if template.len() <= header
            || inputs.len() != request.inputs.len()
            || request.inputs.iter().any(|(key, item)| {
                item.first_byte <= header || inputs.get(key).is_none_or(|v| v.trim().is_empty())
            })
        {
            return Err(invalid());
        }
        let pairs = inputs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect::<Vec<_>>();
        let bytes = self.build_request(request, &pairs)?;
        if template[..header] != bytes[..header] {
            return Err(invalid());
        }
        Ok(bytes)
    }

    /// The bytes to send for `request`, with each `(data name, value)` input written in.
    pub fn build_request(
        &self,
        request: &Request,
        inputs: &[(&str, &str)],
    ) -> Result<Vec<u8>, EncodeError> {
        let mut bytes = hex::parse(&request.sent_bytes).ok_or_else(|| {
            EncodeError::InvalidRequest(format!(
                "{}: sent bytes {:?} are not hex",
                request.name, request.sent_bytes
            ))
        })?;
        for &(name, value) in inputs {
            let (item, data) = request
                .inputs
                .get(name)
                .zip(self.data.get(name))
                .ok_or_else(|| {
                    EncodeError::InvalidRequest(format!("{} has no input {name:?}", request.name))
                })?;
            data.encode(value, &mut bytes, item, self.endian)?;
        }
        Ok(bytes)
    }

    /// The shortest response that holds every output.
    pub fn response_len(&self, request: &Request) -> usize {
        request
            .outputs
            .iter()
            .map(|(name, item)| {
                let bits = self.data.get(name).map_or(8, |data| data.bits_count);
                item.first_byte.saturating_sub(1) + (item.bit_offset + bits).div_ceil(8)
            })
            .max()
            .unwrap_or(0)
            .max(request.min_bytes.min(65535))
    }

    /// Each output's display value: `None` where the response is too short or the
    /// output has no data definition.
    pub fn decode_response(
        &self,
        request: &Request,
        response: &[u8],
    ) -> BTreeMap<String, Option<String>> {
        request
            .outputs
            .iter()
            .map(|(name, item)| {
                let data = self
                    .data
                    .get(name)
                    .filter(|_| response.len() >= request.min_bytes);
                let value = data.and_then(|data| data.display(response, item, self.endian));
                (name.clone(), value)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UCH: &str = r#"{
        "ecuname": "UCH_X84",
        "obd": {"protocol": "CAN", "send_id": "745", "recv_id": "765", "funcaddr": "26", "funcname": "UCH"},
        "devices": [{"name": "Battery", "dtc": 4660, "dtctype": 0, "devicedata": {}}],
        "requests": [
            {"name": "ReadSpeed", "sentbytes": "2101", "receivebyte_dataitems": {
                "Speed": {"firstbyte": 3}, "Gear": {"firstbyte": 4}, "Undefined": {"firstbyte": 1}}},
            {"name": "WriteSpeedLimit", "sentbytes": "2E0100", "manualsend": true,
                "sendbyte_dataitems": {"Speed": {"firstbyte": 3}}},
            {"name": "Broken", "sentbytes": "2E01G"}
        ],
        "data": {"Speed": {"scaled": true, "unit": "km/h"}, "Gear": {"lists": {"1": "D", "2": "R"}}}
    }"#;

    fn uch() -> EcuFile {
        EcuFile::from_json(UCH.as_bytes()).unwrap()
    }

    /// Ported from ddt4all's tests/integration/core/ecu/test_ecu_file.py.
    #[test]
    fn loads_ddt4all_json_file() {
        let ecu =
            EcuFile::from_json(include_bytes!("../../tests/fixtures/dummy_ecu_can.json")).unwrap();
        assert_eq!(ecu.name, "JSON_ECU");
        assert_eq!(ecu.obd.protocol, Protocol::Can);
        assert_eq!(ecu.obd.send_id, "7E0");
        assert_eq!(ecu.obd.recv_id, "7E8");
        assert_eq!(ecu.obd.baudrate, 250000);
        assert_eq!(ecu.obd.address, "1A");
        assert_eq!(ecu.obd.group, "Injection");
        assert_eq!(ecu.endian, Endian::Little);
        assert_eq!(ecu.devices[0].name, "DEVICE_1");
        assert_eq!(ecu.devices[0].dtc, 4660);
        let request = ecu.request("ReadVIN").unwrap();
        assert!(request.manual_send);
        assert_eq!(request.shift_bytes_count, 1);
        assert_eq!(request.sent_bytes, "22F190");
        assert!(request.outputs.contains_key("VIN"));
        let vin = &ecu.data["VIN"];
        assert!(vin.bytes_ascii);
        assert_eq!((vin.bytes_count, vin.bits_count), (17, 136));
    }

    #[test]
    fn missing_obd_section_keeps_defaults() {
        let ecu = EcuFile::from_json(br#"{"devices": [], "requests": [], "data": {}}"#).unwrap();
        assert_eq!(ecu.obd.protocol, Protocol::Other);
        assert_eq!(
            (ecu.obd.send_id.as_str(), ecu.obd.address.as_str()),
            ("00", "00")
        );
        assert_eq!(ecu.endian, Endian::Big);
    }

    #[test]
    fn reads_protocols() {
        let protocol = |name: &str| {
            let json = format!(
                r#"{{"obd": {{"protocol": "{name}"}}, "devices": [], "requests": [], "data": {{}}}}"#
            );
            EcuFile::from_json(json.as_bytes()).unwrap().obd.protocol
        };
        assert_eq!(protocol("CAN"), Protocol::Can);
        assert_eq!(protocol("DoIP"), Protocol::Doip);
        // As ddt4all's converter writes DoIP ECUs.
        assert_eq!(protocol(""), Protocol::Doip);
        assert_eq!(protocol("J1850"), Protocol::Other);
    }

    #[test]
    fn finds_requests_ignoring_case() {
        let ecu = uch();
        assert_eq!(ecu.request("readspeed").unwrap().name, "ReadSpeed");
        assert!(ecu.request("ReadVIN").is_none());
    }

    #[test]
    fn decodes_each_output() {
        let ecu = uch();
        let values = ecu.decode_response(ecu.request("ReadSpeed").unwrap(), &[0x61, 0x01, 80, 2]);
        assert_eq!(values["Speed"].as_deref(), Some("80"));
        assert_eq!(values["Gear"].as_deref(), Some("R"));
        assert_eq!(values["Undefined"], None);

        let short = ecu.decode_response(ecu.request("ReadSpeed").unwrap(), &[0x61, 0x01]);
        assert_eq!(short["Speed"], None);
    }

    #[test]
    fn manual_writes_require_complete_fields_and_preserve_the_identifier() {
        let file = EcuFile::from_json(br#"{"devices":[],"requests":[
            {"name":"fixed","sentbytes":"3B0102"},
            {"name":"both","sentbytes":"2E12340000","sendbyte_dataitems":{"a":{"firstbyte":4},"b":{"firstbyte":5}}},
            {"name":"bad","sentbytes":"2E123400","sendbyte_dataitems":{"a":{"firstbyte":1}}},
            {"name":"read","sentbytes":"2101","minbytes":4,"receivebyte_dataitems":{"a":{"firstbyte":3}}}],
            "data":{"a":{},"b":{}}}"#).unwrap();
        let mut inputs = BTreeMap::new();
        assert_eq!(file.prepare_write("fixed", &inputs).unwrap(), [0x3b, 1, 2]);
        inputs.insert("a".into(), "11".into());
        assert!(file.prepare_write("bad", &inputs).is_err());
        assert!(file.prepare_write("both", &inputs).is_err());
        inputs.insert("b".into(), "22".into());
        assert_eq!(
            file.prepare_write("both", &inputs).unwrap(),
            [0x2e, 0x12, 0x34, 0x11, 0x22]
        );
        let read = file.request("read").unwrap();
        assert_eq!(file.response_len(read), 4);
        assert!(file.decode_response(read, &[0x61, 1, 5])["a"].is_none());
    }

    #[test]
    fn builds_request_with_inputs() {
        let ecu = uch();
        let write = ecu.request("WriteSpeedLimit").unwrap();
        assert_eq!(ecu.build_request(write, &[]).unwrap(), [0x2E, 0x01, 0x00]);
        assert_eq!(
            ecu.build_request(write, &[("Speed", "130")]).unwrap(),
            [0x2E, 0x01, 130]
        );
        assert!(matches!(
            ecu.build_request(write, &[("Gear", "D")]),
            Err(EncodeError::InvalidRequest(_))
        ));
        assert!(matches!(
            ecu.build_request(ecu.request("Broken").unwrap(), &[]),
            Err(EncodeError::InvalidRequest(_))
        ));
    }
}
