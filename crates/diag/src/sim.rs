//! A pretend vehicle for working without hardware: each ECU in the database
//! answers as its definition says, with steady live values, like a parked car,
//! and two faults until they are cleared.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};
use std::ops::ControlFlow;
use std::thread;
use std::time::Duration;

use crate::db::{Addressing, AutoIdent, Database, EcuEntry, EcuFile, Protocol, Request};
use crate::elm::{self, CanBitRate, KLineInit};
use crate::hex;
use crate::session::Adapter;

/// A bus (`Can` or `Kwp2000` for K-line) and a diagnostic address.
type Target = (Protocol, String);

pub struct Simulator<R> {
    db: Database<R>,
    /// The definition each target answers as: the first a scan can identify.
    hrefs: BTreeMap<Target, String>,
    /// CAN request ID -> address.
    addresses: BTreeMap<String, String>,
    target: Option<Target>,
    /// The last definition loaded, by href.
    file: Option<(String, EcuFile)>,
    /// Targets whose faults were cleared.
    cleared: BTreeSet<Target>,
}

impl<R: Read + Seek> Simulator<R> {
    pub fn new(db: Database<R>) -> Self {
        let mut hrefs = BTreeMap::new();
        for (href, ecu) in &db.ecus {
            if let Some(bus) = identifiable_on(ecu) {
                hrefs
                    .entry((bus, ecu.address.clone()))
                    .or_insert_with(|| href.clone());
            }
        }
        let addressing = Addressing::builtin();
        let mut addresses = BTreeMap::new();
        for (_, address) in hrefs.keys().filter(|(bus, _)| *bus == Protocol::Can) {
            for extended in [false, true] {
                if let Some((tx, _)) = addressing.can_ids(address, extended) {
                    addresses.insert(tx.to_owned(), address.clone());
                }
            }
        }
        Self {
            db,
            hrefs,
            addresses,
            target: None,
            file: None,
            cleared: BTreeSet::new(),
        }
    }

    fn reply(&mut self, target: &Target, payload: &[u8]) -> Option<Vec<u8>> {
        let href = self.hrefs.get(target)?.clone();
        let ident = self.db.ecus[&href].autoidents[0].clone();
        Some(match payload {
            [0x10, session, ..] => vec![0x50, *session],
            [0x3E, rest @ ..] => [&[0x7E], rest].concat(),
            [0x14, ..] => {
                self.cleared.insert(target.clone());
                vec![0x54]
            }
            [0x22, 0xF1, did @ (0xA0 | 0x8A | 0x94 | 0x95)] => {
                [vec![0x62, 0xF1, *did], identity_field(&ident, *did)].concat()
            }
            [0x21, 0x80] => identification_record(&ident),
            _ => {
                let cleared = self.cleared.contains(target);
                let file = self.definition(&href)?;
                let request = find_request(file, payload)?;
                if file
                    .fault_read_request()
                    .is_some_and(|read| read.name == request.name)
                {
                    faults(file, request, cleared)
                } else {
                    live_reply(file, request, payload)
                }
            }
        })
    }

    fn definition(&mut self, href: &str) -> Option<&EcuFile> {
        if self.file.as_ref().is_none_or(|(loaded, _)| loaded != href) {
            self.file = Some((href.to_owned(), self.db.ecu_file(href).ok()?));
        }
        self.file.as_ref().map(|(_, file)| file)
    }
}

impl<R: Read + Seek> Adapter for Simulator<R> {
    fn connect_can(&mut self, request_id: &str, _: &str, _: CanBitRate) -> Result<(), elm::Error> {
        let address = self.addresses.get(&request_id.to_ascii_uppercase());
        self.target = address.map(|address| (Protocol::Can, address.clone()));
        Ok(())
    }

    fn connect_kline(&mut self, address: &str, _: KLineInit) -> Result<(), elm::Error> {
        self.target = Some((Protocol::Kwp2000, address.to_ascii_uppercase()));
        Ok(())
    }

    fn start_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        self.request(request)
    }

    fn request(&mut self, payload: &[u8]) -> Result<Vec<u8>, elm::Error> {
        let target = self.target.clone();
        target
            .and_then(|target| self.reply(&target, payload))
            .ok_or_else(|| elm::Error::Adapter("NO DATA".into()))
    }

    /// The frame ddt4all's simulation hears, every 100 ms, whatever the ID.
    fn sniff(
        &mut self,
        _: &str,
        _: CanBitRate,
        frame: &mut dyn FnMut(Option<&[u8]>) -> ControlFlow<()>,
    ) -> Result<(), elm::Error> {
        loop {
            thread::sleep(Duration::from_millis(100));
            if frame(Some(&[0x03, 0, 0, 0, 0, 0x40, 0, 0])).is_break() {
                return Ok(());
            }
        }
    }
}

/// The bus a scan finds this definition on, if its identity can be reported so
/// that the scan matches it. ddt4all reads the diagnostic version as a decimal
/// byte, and keeps 63 characters of a UDS supplier and 16 of a version; K-line
/// identification records hold a 4-character supplier and 2-byte software and
/// version numbers.
fn identifiable_on(ecu: &EcuEntry) -> Option<Protocol> {
    let ident = ecu.autoidents.first()?;
    ident.diagnostic_version.trim().parse::<u8>().ok()?;
    match ecu.protocol {
        Protocol::Can => {
            let fits =
                ident.supplier_code.trim_end().len() <= 63 && ident.version.trim_end().len() <= 16;
            fits.then_some(Protocol::Can)
        }
        Protocol::Kwp2000 => {
            let two_bytes = |text: &str| text.len() == 4 && hex::parse(text).is_some();
            let fits = ident.supplier_code.len() <= 4
                && two_bytes(&ident.soft_version)
                && two_bytes(&ident.version);
            fits.then_some(Protocol::Kwp2000)
        }
        _ => None,
    }
}

/// A UDS identification reply's data, which the scan reads back as `ident`.
fn identity_field(ident: &AutoIdent, did: u8) -> Vec<u8> {
    match did {
        // The scan reads the diagnostic version byte as a decimal number.
        0xA0 => vec![ident.diagnostic_version.trim().parse().unwrap_or(0)],
        // The database holds a prefix; ECUs send their name padded out.
        0x8A => format!("{:<16}", ident.supplier_code).into_bytes(),
        0x94 => ident.soft_version.as_bytes().to_vec(),
        _ => ident.version.as_bytes().to_vec(),
    }
}

/// A KWP2000 identification record (21 80 reply) for `ident`.
fn identification_record(ident: &AutoIdent) -> Vec<u8> {
    let mut record = vec![0; 20];
    record[..2].copy_from_slice(&[0x61, 0x80]);
    record[7] = ident.diagnostic_version.trim().parse().unwrap_or(0);
    for (slot, byte) in record[8..12]
        .iter_mut()
        .zip(ident.supplier_code.bytes().chain([b' '; 4]))
    {
        *slot = byte;
    }
    for (range, text) in [(16..18, &ident.soft_version), (18..20, &ident.version)] {
        let bytes = hex::parse(text.get(..4).unwrap_or(text)).unwrap_or_default();
        for (slot, byte) in record[range].iter_mut().zip(bytes) {
            *slot = byte;
        }
    }
    record
}

/// The request these bytes are for: exactly, or one with the same service and
/// identifier and inputs filled in.
fn find_request<'a>(file: &'a EcuFile, payload: &[u8]) -> Option<&'a Request> {
    let sent = |request: &Request| hex::parse(&request.sent_bytes).unwrap_or_default();
    file.requests
        .iter()
        .find(|r| sent(r) == payload)
        .or_else(|| {
            file.requests.iter().find(|r| {
                let bytes = sent(r);
                bytes.len() == payload.len() && bytes.get(..2) == payload.get(..2)
            })
        })
}

/// The sample reply, lengthened to cover every output with made-up bytes. They
/// stay the same from read to read: changing ones flip flags and labels on every
/// refresh.
fn live_reply(file: &EcuFile, request: &Request, payload: &[u8]) -> Vec<u8> {
    let mut reply = hex::parse(&request.reply_bytes)
        .filter(|sample| !sample.is_empty())
        .unwrap_or_else(|| {
            let echo = payload.iter().skip(1).take(2).copied();
            std::iter::once(payload[0].wrapping_add(0x40))
                .chain(echo)
                .collect()
        });
    let needed = file.response_len(request);
    while reply.len() < needed {
        reply.push((reply.len() as u8).wrapping_mul(37));
    }
    reply
}

/// A fault-read reply with two faults, each field set to one of its labels; none
/// once cleared.
fn faults(file: &EcuFile, request: &Request, cleared: bool) -> Vec<u8> {
    let uds = request.sent_bytes.starts_with("19");
    let (mut reply, header) = if uds {
        (vec![0x59, 0x02, 0xFF], 3)
    } else {
        (
            vec![
                request.sent_bytes.as_bytes().first().map_or(0x57, |_| 0x57),
                0,
            ],
            2,
        )
    };
    let record_len = request.shift_bytes_count;
    if cleared || record_len == 0 {
        return reply;
    }
    for nth in 0..2 {
        // Outputs are positioned in the whole reply, so build the record after a header.
        let mut buffer = vec![0; header + record_len];
        for (name, item) in request
            .outputs
            .iter()
            .filter(|(_, item)| item.first_byte > header)
        {
            if let Some(data) = file.data.get(name)
                && let Some(label) = data.lists.values().nth(nth)
            {
                let _ = data.encode(label, &mut buffer, item, file.endian);
            }
        }
        reply.extend_from_slice(&buffer[header..]);
    }
    if !uds {
        reply[1] = 2;
    }
    reply
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;
    use crate::db::{Layout, Match, Protocol};
    use crate::session::Session;

    const INDEX: &str = r#"{
        "UCH.json": {"ecuname": "UCH", "group": "UCH", "protocol": "CAN", "address": "26",
            "projects": ["X84"], "autoidents": [{"diagnostic_version": "12",
            "supplier_code": "CONTI", "soft_version": "1426", "version": "1000"}]},
        "INJ.json": {"ecuname": "Injection", "group": "Injection", "protocol": "KWP2000",
            "address": "7A", "projects": ["X84"], "autoidents": [{"diagnostic_version": "130",
            "supplier_code": "SGM", "soft_version": "0A0B", "version": "0C0D"}]}
    }"#;

    const UCH: &str = r#"{
        "ecuname": "UCH",
        "obd": {"protocol": "CAN", "send_id": "745", "recv_id": "765", "funcaddr": "26"},
        "devices": [],
        "requests": [
            {"name": "ReadSpeed", "sentbytes": "2101", "replybytes": "6101",
                "receivebyte_dataitems": {"Speed": {"firstbyte": 3}, "Odometer": {"firstbyte": 4}}},
            {"name": "ReadDTCInformation.ReportDTC", "sentbytes": "1902FF", "shiftbytescount": 4,
                "receivebyte_dataitems": {"DTCDeviceIdentifier": {"firstbyte": 4},
                "DTCStatusAvailabilityMask": {"firstbyte": 3}}},
            {"name": "ClearDiagnosticInformation.All", "sentbytes": "14FFFFFF"}
        ],
        "data": {
            "Speed": {"scaled": true}, "Odometer": {"bitscount": 24, "bytescount": 3, "scaled": true},
            "DTCStatusAvailabilityMask": {},
            "DTCDeviceIdentifier": {"bitscount": 16, "bytescount": 2,
                "lists": {"36882": "Battery voltage", "37428": "Door switch"}}
        }
    }"#;

    fn database() -> Database<Cursor<Vec<u8>>> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in [("db.json", INDEX), ("UCH.json", UCH)] {
            writer
                .start_file(name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        let mut archive = writer.finish().unwrap();
        archive.set_position(0);
        Database::from_reader(archive).unwrap()
    }

    fn opened() -> Session<Simulator<Cursor<Vec<u8>>>> {
        let mut session = Session::new(Simulator::new(database()));
        session
            .open(EcuFile::from_json(UCH.as_bytes()).unwrap())
            .unwrap();
        session
    }

    #[test]
    fn scans_as_the_database_says() {
        let mut session = Session::new(Simulator::new(database()));
        let found = session
            .scan(&database(), Some("X84"), |_, _, _| {})
            .unwrap();
        let identified: Vec<_> = found
            .iter()
            .map(|ecu| (ecu.address.as_str(), ecu.bus, ecu.definition.clone()))
            .collect();
        assert_eq!(
            identified,
            [
                (
                    "26",
                    Protocol::Can,
                    Some(("UCH.json".to_owned(), Match::Exact))
                ),
                (
                    "7A",
                    Protocol::Kwp2000,
                    Some(("INJ.json".to_owned(), Match::Exact))
                ),
            ]
        );
    }

    #[test]
    fn live_values_hold_steady() {
        let mut session = opened();
        let screen = Layout::from_json(
            br#"{"screens": {"Main": {"displays": [{"text": "Odometer", "request": "ReadSpeed"}]}}}"#,
        )
        .unwrap()
        .screens
        .remove("Main")
        .unwrap();
        let odometer = |session: &mut Session<_>| {
            session.read_screen(&screen).unwrap()["ReadSpeed"].values["Odometer"].clone()
        };
        let first = odometer(&mut session);
        assert!(first.is_some());
        assert_eq!(odometer(&mut session), first);
    }

    #[test]
    fn has_faults_until_cleared() {
        let mut session = opened();
        let faults = session.read_faults().unwrap();
        let devices: Vec<&str> = faults
            .iter()
            .map(|f| f["DTCDeviceIdentifier"].as_str())
            .collect();
        assert_eq!(devices, ["Battery voltage", "Door switch"]);
        session.clear_faults().unwrap();
        assert!(session.read_faults().unwrap().is_empty());
    }

    #[test]
    fn unknown_ecus_stay_silent() {
        let mut simulator = Simulator::new(database());
        // Address 01 (ABS) has no ECU in the database.
        simulator
            .connect_can("740", "760", CanBitRate::Kbps500)
            .unwrap();
        assert!(matches!(
            simulator.request(&[0x10, 0x03]),
            Err(elm::Error::Adapter(_))
        ));
    }
}
