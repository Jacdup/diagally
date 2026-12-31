//! A pretend vehicle for working without hardware: each ECU in the database
//! answers as its definition says, with steady live values, like a parked car,
//! and two faults until they are cleared. Its OBD values follow a gentle drive
//! instead, so that dashboards move and the history adds up, and its engine and
//! gearbox have emissions faults until cleared. OBD needs no database.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};
use std::ops::ControlFlow;
use std::thread;
use std::time::{Duration, Instant};

use crate::db::{AutoIdent, Database, EcuEntry, EcuFile, Protocol, Request};
use crate::elm::{self, CanBitRate, KLineInit};
use crate::hex;
use crate::obd;
use crate::session::Adapter;

/// A bus (`Can`, `Kwp2000` for K-line, or `Doip`) and a diagnostic address.
type Target = (Protocol, String);

/// The IDs the engine and the gearbox are asked OBD on.
const OBD_ENGINE: &str = "7E0";
const OBD_GEARBOX: &str = "7E1";

pub struct Simulator<R> {
    db: Database<R>,
    /// Each target's definitions whose identity it can report, in database order.
    candidates: BTreeMap<Target, Vec<String>>,
    /// The definition each target answers as, chosen when first asked.
    hrefs: BTreeMap<Target, String>,
    target: Option<Target>,
    /// The last definition loaded, by href.
    file: Option<(String, EcuFile)>,
    /// Targets whose faults were cleared.
    cleared: BTreeSet<Target>,
    /// When the drive its OBD values follow began.
    started: Instant,
    /// The engine's emissions fault was cleared.
    obd_cleared: bool,
}

impl<R: Read + Seek> Simulator<R> {
    pub fn new(db: Database<R>) -> Self {
        let mut candidates = BTreeMap::<_, Vec<_>>::new();
        for (href, ecu) in &db.ecus {
            if let Some(bus) = identifiable_on(ecu) {
                candidates
                    .entry((bus, ecu.address.clone()))
                    .or_default()
                    .push(href.clone());
            }
        }
        // A manually created definition may have values but no identity.
        // Never let it displace a scannable ECU at the same address.
        for (href, ecu) in &db.ecus {
            if ecu.autoidents.is_empty() {
                candidates
                    .entry((ecu.protocol, ecu.address.clone()))
                    .or_insert_with(|| vec![href.clone()]);
            }
        }
        Self {
            db,
            candidates,
            hrefs: BTreeMap::new(),
            target: None,
            file: None,
            cleared: BTreeSet::new(),
            started: Instant::now(),
            obd_cleared: false,
        }
    }

    /// The definition `target` answers as: the first of its candidates that the
    /// scan identifies as itself and that has screens, else the first. Some share
    /// their identity with an earlier one, which the scan finds instead, and some
    /// have no screens.
    fn href(&mut self, target: &Target) -> Option<String> {
        if let Some(href) = self.hrefs.get(target) {
            return Some(href.clone());
        }
        let (bus, address) = target;
        let candidates = self.candidates.get(target)?;
        let mut chosen = candidates.first();
        for href in candidates {
            let Some(ident) = self.db.ecus[href].autoidents.first() else {
                continue;
            };
            let itself = self
                .db
                .identify(*bus, address, ident)
                .is_some_and(|(found, _)| found == href);
            if itself
                && self
                    .db
                    .layout(href)
                    .ok()
                    .flatten()
                    .is_some_and(|l| l.has_screens())
            {
                chosen = Some(href);
                break;
            }
        }
        let href = chosen?.clone();
        self.hrefs.insert(target.clone(), href.clone());
        Some(href)
    }

    fn reply(&mut self, target: &Target, payload: &[u8]) -> Option<Vec<u8>> {
        let href = self.href(target)?;
        if let Some(value) = self
            .definition(&href)
            .and_then(|file| file.simulation.get(&hex::upper(payload)))
        {
            return hex::parse(value).filter(|bytes| !bytes.is_empty());
        }
        let ident = self.db.ecus[&href].autoidents.first();
        Some(match payload {
            [0x22, 0xf1, 0x90] => b"\x62\xf1\x90ZZZTEST0000000001".to_vec(),
            [0x10, session, ..] => vec![0x50, *session],
            [0x3E, kind, ..] => vec![0x7E, kind & 0x7f],
            [0x3E] => vec![0x7E],
            [0x14, ..] => {
                self.cleared.insert(target.clone());
                vec![0x54]
            }
            [0x22, 0xF1, did @ (0xA0 | 0x8A | 0x94 | 0x95)] => {
                [vec![0x62, 0xF1, *did], identity_field(ident?, *did)].concat()
            }
            [0x21, 0x80] => identification_record(ident?),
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
    fn obd_rate(&self) -> Result<Option<CanBitRate>, elm::Error> {
        Ok(Some(CanBitRate::Kbps500))
    }
    fn connect_can(
        &mut self,
        address: &str,
        _: &str,
        _: &str,
        _: Option<CanBitRate>,
    ) -> Result<(), elm::Error> {
        self.target = Some((Protocol::Can, address.to_ascii_uppercase()));
        Ok(())
    }

    fn connect_kline(&mut self, address: &str, init: KLineInit) -> Result<(), elm::Error> {
        let protocol = match init {
            KLineInit::Iso9141 | KLineInit::Iso9141At(_) => Protocol::Iso8,
            _ => Protocol::Kwp2000,
        };
        self.target = Some((protocol, address.to_ascii_uppercase()));
        Ok(())
    }

    fn connect_doip(&mut self, address: &str) -> Result<(), elm::Error> {
        self.target = Some((Protocol::Doip, address.to_ascii_uppercase()));
        Ok(())
    }

    fn start_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        self.request(request)
    }

    fn request(&mut self, payload: &[u8]) -> Result<Vec<u8>, elm::Error> {
        let target = self.target.clone();
        let obd = match &target {
            Some((Protocol::Can, address))
                if [OBD_ENGINE, OBD_GEARBOX].contains(&address.as_str()) =>
            {
                Some(address.as_str())
            }
            _ => None,
        };
        let reply = match (obd, payload) {
            (Some(OBD_ENGINE), [0x09, 0x00]) => Some(vec![0x49, 0x00, 0x55, 0x40, 0x00, 0x00]),
            (Some(OBD_ENGINE), [0x09, 0x08]) => {
                let mut reply = vec![0x49, 0x08, 16, 0, 100, 0x01, 0xf4];
                reply.resize(35, 0);
                Some(reply)
            }
            (Some(_), [0x09, 0x02]) => {
                Some([&[0x49, 0x02, 0x01][..], b"ZZZTEST0000000001"].concat())
            }
            (Some(OBD_ENGINE), [0x09, 0x04]) => Some(b"\x49\x04\x01DEMO-ENG-01\0\0\0\0\0".to_vec()),
            (Some(OBD_GEARBOX), [0x09, 0x04]) => {
                Some(b"\x49\x04\x01DEMO-BOX-01\0\0\0\0\0".to_vec())
            }
            (Some(OBD_ENGINE), [0x09, 0x06]) => {
                Some(vec![0x49, 0x06, 0x01, 0xDE, 0xAD, 0xBE, 0xEF])
            }
            (Some(OBD_ENGINE), [0x09, 0x0a]) => {
                Some(b"\x49\x0a\x01ECM\0-EngineControl\0\0".to_vec())
            }
            (Some(OBD_ENGINE), [0x22, 0xf1, 0x89]) => Some(b"\x62\xf1\x89DEMO-1.2".to_vec()),
            (Some(OBD_ENGINE), [0x22, 0xff, 0x00]) => Some(vec![0x62, 0xff, 0x00, 3, 0, 0, 0]),
            (Some(OBD_ENGINE), [0x01, pids @ ..]) => {
                obd_reply(pids, self.started.elapsed(), self.obd_cleared)
            }
            (Some(OBD_ENGINE), [2, id, 0]) if !self.obd_cleared => {
                let value: &[u8] = match id {
                    2 => &[0x04, 0x20],
                    4 => &[128],
                    5 => &[130],
                    0x0c => &[0x1f, 0x40],
                    0x0d => &[65],
                    _ => return Err(elm::Error::UnsupportedService),
                };
                Some([&[0x42, *id, 0][..], value].concat())
            }
            // The gearbox has PID 01 alone.
            (Some(_), [0x01, 0x00]) => Some(vec![0x41, 0x00, 0x80, 0x00, 0x00, 0x00]),
            (Some(ecu), [service @ (obd::STORED | obd::PENDING | obd::PERMANENT)]) => {
                obd_codes(ecu, *service, self.obd_cleared)
            }
            (Some(_), [obd::CLEAR]) => {
                self.obd_cleared = true;
                Some(vec![obd::CLEAR + obd::REPLY])
            }
            _ => target.and_then(|target| self.reply(&target, payload)),
        };
        reply.ok_or_else(|| elm::Error::Adapter("NO DATA".into()))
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
/// byte; K-line identification records hold a 4-character supplier and 2-byte
/// software and version numbers.
fn identifiable_on(ecu: &EcuEntry) -> Option<Protocol> {
    let ident = ecu.autoidents.first()?;
    ident.diagnostic_version.trim().parse::<u8>().ok()?;
    match ecu.protocol {
        // UDS identification, which holds any identity.
        Protocol::Can | Protocol::Doip => Some(ecu.protocol),
        Protocol::Kwp2000 | Protocol::Iso8 => {
            let two_bytes = |text: &str| text.len() == 4 && hex::parse(text).is_some();
            let fits = ident.supplier_code.len() <= 4
                && two_bytes(&ident.soft_version)
                && two_bytes(&ident.version);
            fits.then_some(ecu.protocol)
        }
        _ => None,
    }
}

/// The simulated drive's OBD value of `pid`, `at` into it: the speed swings
/// between 20 and 80 km/h every two minutes, the engine follows, and the rest
/// holds steady. A petrol engine, which reports its fuel rate.
fn driving(pid: u8, at: Duration) -> Option<f64> {
    let speed = 50.0 + 30.0 * (at.as_secs_f64() * std::f64::consts::TAU / 120.0).sin();
    Some(match pid {
        0x04 => 20.0 + speed / 2.0,
        0x05 => 88.0,
        0x06 => 1.6,
        0x07 => -2.3,
        0x0A => 300.,
        0x0B => 30.0 + speed / 2.0,
        0x0C => 800.0 + 25.0 * speed,
        0x0D => speed,
        0x0F => 24.0,
        0x10 => 2.0 + speed / 8.0,
        0x11 => 12.0 + speed / 5.0,
        0x1F => at.as_secs() as f64,
        0xA6 => {
            let omega = std::f64::consts::TAU / 120.0;
            let t = at.as_secs_f64();
            10000.0 + (50.0 * t + 30.0 * (1.0 - (omega * t).cos()) / omega) / 3600.0
        }
        0x2F => 62.0,
        0x33 => 101.0,
        0x42 => 14.1,
        0x46 => 17.0,
        obd::FUEL_TYPE => 1.0,
        0x52 => 10.,
        0x5C => 92.0,
        0x5E => 1.0 + 0.06 * speed,
        _ => return None,
    })
}

/// The bitmap answering 01 `block`: the simulated PIDs among the next 32, the
/// last bit set while more follow.
fn support(block: u8) -> [u8; 4] {
    let simulated = |pid: u32| {
        u8::try_from(pid).is_ok_and(|pid| {
            matches!(pid, obd::MONITOR_STATUS | 0x14 | 0x30 | 0x31 | 0x67 | 0x7f)
                || driving(pid, Duration::ZERO).is_some()
        })
    };
    let next = u32::from(block) + 32;
    let bits = (1..=32u32)
        .filter(|i| {
            let pid = u32::from(block) + i;
            simulated(pid) || (pid == next && (next + 1..=0xFF).any(simulated))
        })
        .fold(0u32, |bits, i| bits | 1 << (32 - i));
    bits.to_be_bytes()
}

/// A reply to service 01 for `pids`, `at` into the drive. Like an ECU, it leaves
/// out the PIDs it doesn't have, and says nothing if it has none of them.
fn obd_reply(pids: &[u8], at: Duration, cleared: bool) -> Option<Vec<u8>> {
    let mut reply = vec![0x41];
    for &pid in pids {
        if pid % 0x20 == 0 {
            reply.push(pid);
            reply.extend(support(pid));
        } else if pid == obd::MONITOR_STATUS {
            reply.push(pid);
            reply.extend(monitor_status(cleared));
        } else if pid == 0x14 {
            reply.extend([pid, 100, 130]);
        } else if pid == 0x67 {
            reply.extend([pid, 3, 128, 119]);
        } else if pid == 0x30 {
            reply.extend([pid, if cleared { 0 } else { 16 }]);
        } else if pid == 0x31 {
            reply.push(pid);
            reply.extend(if cleared { 0u16 } else { 315 }.to_be_bytes());
        } else if pid == 0x7f {
            reply.extend([pid, 1]);
            reply.extend(900000u32.to_be_bytes());
            reply.extend([0; 8]);
        } else if let (Some(value), Some(known)) = (driving(pid, at), obd::find(pid)) {
            reply.push(pid);
            reply.extend(known.encode(value));
        }
    }
    (reply.len() > 1).then_some(reply)
}

/// PID 01 of a spark ignition engine whose continuous monitors are ready, and
/// whose catalyst, evaporative system and oxygen sensor monitors are until the
/// faults are cleared. Till then the lamp is on, for one code.
fn monitor_status(cleared: bool) -> [u8; 4] {
    let periodic = 0b0010_0101;
    if cleared {
        [0x00, 0x07, periodic, periodic]
    } else {
        [0x81, 0x07, periodic, 0x00]
    }
}

/// `ecu`'s reply to service 03, 07 or 0A. The engine has a catalyst fault,
/// stored until cleared and permanent, as its test never passes here. The
/// gearbox has a speed sensor fault pending until cleared, and keeps no
/// permanent codes.
fn obd_codes(ecu: &str, service: u8, cleared: bool) -> Option<Vec<u8>> {
    let codes: &[u8] = match (ecu, service) {
        (OBD_GEARBOX, obd::PERMANENT) => return None,
        (OBD_ENGINE, obd::PERMANENT) => &[0x04, 0x20],
        (OBD_ENGINE, obd::STORED) if !cleared => &[0x04, 0x20],
        (OBD_GEARBOX, obd::PENDING) if !cleared => &[0x07, 0x15],
        _ => &[],
    };
    Some([&[service + obd::REPLY, (codes.len() / 2) as u8], codes].concat())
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
        .filter(|sample| elm::answers(payload, sample))
        .unwrap_or_else(|| {
            let mut answer =
                payload[..payload.len().min(if payload[0] == 0x31 { 4 } else { 3 })].to_vec();
            answer[0] = payload[0].wrapping_add(0x40);
            if answer.len() > 1 && matches!(payload[0], 0x11 | 0x19 | 0x27 | 0x28 | 0x31 | 0x85) {
                answer[1] &= 0x7f;
            }
            answer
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
        zip(&[("db.json", INDEX), ("UCH.json", UCH)])
    }

    fn zip(files: &[(&str, &str)]) -> Database<Cursor<Vec<u8>>> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for &(name, content) in files {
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
        let found = session
            .scan(&database(), Some("X84"), |_, _, _| {})
            .unwrap();
        session
            .open_found(EcuFile::from_json(UCH.as_bytes()).unwrap(), &found[0])
            .unwrap();
        session
    }

    #[test]
    fn replays_canned_identification_and_screen_responses_only_on_the_selected_ecu() {
        let file = UCH.replacen(
            '{',
            r#"{"simulation":{"22F1A0":"62 F1 A0 03","2101":"61 01 04","2102":""},"#,
            1,
        );
        let mut adapter = Simulator::new(zip(&[("db.json", INDEX), ("UCH.json", &file)]));
        adapter.connect_can("26", "745", "765", None).unwrap();
        assert_eq!(
            adapter.request(&[0x22, 0xf1, 0xa0]).unwrap(),
            [0x62, 0xf1, 0xa0, 3]
        );
        assert_eq!(adapter.request(&[0x21, 1]).unwrap(), [0x61, 1, 4]);
        assert!(adapter.request(&[0x21, 2]).is_err());
        adapter.connect_can("FF", "700", "710", None).unwrap();
        assert!(adapter.request(&[0x21, 1]).is_err());
    }

    #[test]
    fn a_manual_definition_can_supply_demo_values_without_a_scan_identity() {
        let index = r#"{"Read.json":{"ecuname":"Test","group":"Test","address":"26","protocol":"CAN","projects":[],"autoidents":[]}}"#;
        let file = r#"{"simulation":{"2101":"61 01 05"},"data":{},"devices":[],"requests":[]}"#;
        let mut adapter = Simulator::new(zip(&[("db.json", index), ("Read.json", file)]));
        adapter.connect_can("26", "745", "765", None).unwrap();
        assert_eq!(adapter.request(&[0x21, 1]).unwrap(), [0x61, 1, 5]);
        assert!(adapter.request(&[0x21, 0x80]).is_err());
        assert!(adapter.request(&[0x22, 0xf1, 0xa0]).is_err());
    }

    #[test]
    fn inspection_keeps_ignition_cycles_separate_from_engine_starts() {
        let mut session = Session::new(Simulator::new(Database::empty()));
        let counters = session.inspection_counters().unwrap();
        let cycles = counters.ignition_cycles.unwrap();
        assert_eq!((cycles.ecu, cycles.value), ("7E0", 500));
        assert_eq!(counters.engine_hours.unwrap().value, 250.0);
        assert_eq!(counters.frames.len(), 1);
        assert_eq!(counters.warmups, Some(16.0));
        assert!(counters.odometer_km.unwrap() >= 10000.0);
    }

    #[test]
    fn reports_standard_demo_identification_without_an_ecu_database() {
        let mut session = Session::new(Simulator::new(Database::empty()));
        session.obd_pids().unwrap();
        let info = session
            .vehicle_information(Instant::now() + crate::identification::READ_BUDGET)
            .unwrap();
        let engine = &info.obd[0];
        assert_eq!(engine.vin.as_deref(), Some("ZZZTEST0000000001"));
        assert_eq!(engine.ecu_name.as_deref(), Some("ECM - EngineControl"));
        assert_eq!(engine.calibration_ids, ["DEMO-ENG-01"]);
        assert_eq!(engine.calibration_verification_numbers, ["DEADBEEF"]);
        assert_eq!(info.uds[0].software_version.as_deref(), Some("DEMO-1.2"));
        assert_eq!(info.uds[0].uds_version.as_deref(), Some("3.0.0.0"));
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

    /// Shared identities: a placeholder one, twins', and two cameras'.
    const SHARED: &str = r#"{
        "A_EPS.json": {"ecuname": "EPS dummy", "group": "EPS", "protocol": "CAN", "address": "04",
            "projects": ["X84"], "autoidents": [{"diagnostic_version": "16",
            "supplier_code": "1111", "soft_version": "11112222", "version": "1111222233334444"}]},
        "B_EPS.json": {"ecuname": "EPS", "group": "EPS", "protocol": "CAN", "address": "04",
            "projects": ["X84"], "autoidents": [{"diagnostic_version": "33",
            "supplier_code": "NSK", "soft_version": "S400", "version": "0200"}]},
        "C_BMS.json": {"ecuname": "BMS dummy", "group": "BMS", "protocol": "CAN", "address": "DC",
            "projects": ["X84"], "autoidents": [{"diagnostic_version": "16",
            "supplier_code": "1111", "soft_version": "11112222", "version": "1111222233334444"}]},
        "E_DSMU.json": {"ecuname": "DSMU dummy", "group": "DSMU", "protocol": "CAN", "address": "2A",
            "projects": ["X84"], "autoidents": [{"diagnostic_version": "16",
            "supplier_code": "1111", "soft_version": "11112222", "version": "1111222233334444"}]},
        "F_RADAR_L.json": {"ecuname": "Radar left", "group": "Radar", "protocol": "CAN", "address": "63",
            "projects": ["X84"], "autoidents": [{"diagnostic_version": "10",
            "supplier_code": "RADAR", "soft_version": "R1", "version": "0100"}]},
        "G_RADAR_R.json": {"ecuname": "Radar right", "group": "Radar", "protocol": "CAN", "address": "64",
            "projects": ["X84"], "autoidents": [{"diagnostic_version": "10",
            "supplier_code": "RADAR", "soft_version": "R1", "version": "0100"}]},
        "H_CAMERA.json": {"ecuname": "Camera", "group": "Camera", "protocol": "CAN", "address": "65",
            "projects": ["X84"], "autoidents": [{"diagnostic_version": "10",
            "supplier_code": "CAM", "soft_version": "C1", "version": "0100"}]},
        "I_CAMERA.json": {"ecuname": "Camera", "group": "Camera", "protocol": "CAN", "address": "65",
            "projects": ["X84"], "autoidents": [{"diagnostic_version": "10",
            "supplier_code": "CAM", "soft_version": "C1", "version": "0100"}]},
        "J_CAMERA.json": {"ecuname": "Camera", "group": "Camera", "protocol": "CAN", "address": "65",
            "projects": ["X84"], "autoidents": [{"diagnostic_version": "10",
            "supplier_code": "CAM", "soft_version": "C2", "version": "0100"}]}
    }"#;

    const SCREENS: &str = r#"{"categories": {"Main": ["Values"]}, "screens": {"Values": {}}}"#;

    #[test]
    fn answers_as_definitions_the_scan_identifies_with_screens() {
        let database = || {
            zip(&[
                ("db.json", SHARED),
                ("B_EPS.json.layout", SCREENS),
                ("C_BMS.json.layout", SCREENS),
                ("F_RADAR_L.json.layout", SCREENS),
                ("G_RADAR_R.json.layout", SCREENS),
                ("I_CAMERA.json.layout", SCREENS),
                ("J_CAMERA.json.layout", SCREENS),
            ])
        };
        let mut session = Session::new(Simulator::new(database()));
        let found = session
            .scan(&database(), Some("X84"), |_, _, _| {})
            .unwrap();
        let identified: Vec<_> = found
            .iter()
            .map(|ecu| (ecu.address.as_str(), ecu.definition.clone().unwrap()))
            .collect();
        let exact = |href: &str| (href.to_owned(), Match::Exact);
        assert_eq!(
            identified,
            [
                // Not A_EPS, which has no screens.
                ("04", exact("B_EPS.json")),
                // None at 2A has screens.
                ("2A", exact("E_DSMU.json")),
                ("63", exact("F_RADAR_L.json")),
                ("64", exact("G_RADAR_R.json")),
                // Not I_CAMERA, which the scan would find as H_CAMERA.
                ("65", exact("J_CAMERA.json")),
                // Its placeholder identity is A_EPS's too.
                ("DC", exact("C_BMS.json")),
            ]
        );
    }

    #[test]
    fn answers_as_definitions_without_screens_where_none_has_any() {
        let mut simulator = Simulator::new(zip(&[("db.json", SHARED)]));
        simulator.connect_can("04", "", "", None).unwrap();
        simulator.request(&[0x10, 0x03]).unwrap();
        assert_eq!(simulator.hrefs[&(Protocol::Can, "04".into())], "A_EPS.json");
    }

    #[test]
    fn screen_replies_match_the_active_request_even_with_stale_samples() {
        let mut file = EcuFile::from_json(UCH.as_bytes()).unwrap();
        file.requests[0].reply_bytes = "6102".into();
        for payload in [&[0x21, 1][..], &[0x31, 1, 2, 3]] {
            assert!(elm::answers(
                payload,
                &live_reply(&file, &file.requests[0], payload)
            ));
        }
        let mut session = opened();
        assert_eq!(session.send_command(&[0x3e, 0x80]).unwrap(), [0x7e, 0]);
    }

    #[test]
    fn backup_uses_the_simulated_ecu_even_when_the_display_is_stale() {
        use crate::session::backup::{Backup, Choice, Failure, Prompt};
        use std::sync::{Arc, OnceLock};

        #[derive(Default)]
        struct Saved(OnceLock<Backup>);
        impl Prompt for Saved {
            fn choose(&self) -> Choice {
                Choice::Save
            }
            fn save(&self, backup: &Backup) -> Result<(), Failure> {
                assert!(self.0.set(backup.clone()).is_ok());
                Ok(())
            }
            fn retry(&self, _: Failure) -> bool {
                panic!("backup should succeed")
            }
        }

        // Two definitions sharing a complete identity reproduce a Demo unit
        // that displays live data but cannot pass a unique-match check.
        let mut db = database();
        db.ecus
            .insert("Twin.json".into(), db.ecus["UCH.json"].clone());
        let mut session = Session::new(Simulator::new(database()));
        let found = session.scan(&db, Some("X84"), |_, _, _| {}).unwrap();
        assert!(matches!(found[0].definition, Some((_, Match::Exact))));
        session
            .open_found(EcuFile::from_json(UCH.as_bytes()).unwrap(), &found[0])
            .unwrap();
        let set_speed = |session: &mut Session<Simulator<Cursor<Vec<u8>>>>, value: &str| {
            session.run_on_adapter(|sim| {
                sim.file.as_mut().unwrap().1.simulation.extend([
                    ("2101".into(), format!("6101{value}000001")),
                    ("3B0164000001".into(), "7B01".into()),
                ]);
            });
        };
        let screen = Layout::from_json(
            br#"{"screens": {"Main": {"displays": [{"text": "Speed", "request": "ReadSpeed"}]}}}"#,
        )
        .unwrap()
        .screens
        .remove("Main")
        .unwrap();
        // Load the definition and leave the display showing the old value.
        session.read_screen(&screen).unwrap();
        set_speed(&mut session, "32");
        let displayed = session.read_screen(&screen).unwrap();
        assert_eq!(
            displayed["ReadSpeed"].values["Speed"].as_deref(),
            Some("50")
        );
        set_speed(&mut session, "5A");
        let saved = Arc::new(Saved::default());
        session.backup = Some(saved.clone());
        session.expert = true;
        session.send_command(&[0x3b, 1, 100, 0, 0, 1]).unwrap();
        let original = &saved.0.get().unwrap().settings[0];
        assert_eq!(original.values["Speed"].as_deref(), Some("90"));
        assert_eq!(original.bytes.as_deref(), Some("5A000001"));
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
        session.expert = true;
        session.clear_faults().unwrap();
        assert!(session.read_faults().unwrap().is_empty());
    }

    #[test]
    fn answers_obd_as_a_car_on_the_move() {
        let mut simulator = Simulator::new(Database::empty());
        let mut link = obd::connect(&mut simulator, None).unwrap();
        let simulated: Vec<u8> = (1..=0xFF)
            .filter(|&pid| driving(pid, Duration::ZERO).is_some())
            .collect();
        assert!(
            simulated.iter().all(|pid| link.supported.contains(pid)),
            "{:?}",
            link.supported
        );
        let simulated: Vec<_> = simulated.into_iter().map(u16::from).collect();
        let values = obd::read(&mut simulator, &mut link, &simulated).unwrap();
        assert_eq!(values.len(), simulated.len());
        assert!((20.0..=80.0).contains(&values[&0x0D]), "{values:?}");
        assert_eq!(values[&0x05], 88.0);
        assert_eq!(values[&u16::from(obd::FUEL_TYPE)], 1.0);
        let values = obd::read(&mut simulator, &mut link, &[0x14, 0x114, 0x167]).unwrap();
        assert_eq!(values[&0x14], 0.5);
        assert_eq!(values[&0x114], 1.5625);
        assert_eq!(values[&0x167], 79.);
    }

    #[test]
    fn has_an_emissions_fault_until_cleared() {
        let mut simulator = Simulator::new(Database::empty());
        let mut link = obd::connect(&mut simulator, None).unwrap();
        assert!(link.supported.contains(&obd::MONITOR_STATUS));
        let codes = |faults: &obd::Faults| -> Vec<_> {
            faults
                .codes
                .iter()
                .map(|c| (c.code.clone(), c.ecu, [c.stored, c.pending, c.permanent]))
                .collect()
        };
        let before = obd::faults(&mut simulator, &mut link).unwrap();
        assert_eq!(before.readiness[0].lamp, Some(true));
        assert_eq!(before.targets, [OBD_ENGINE, OBD_GEARBOX]);
        assert_eq!(
            codes(&before),
            [
                ("P0420".to_owned(), OBD_ENGINE, [true, false, true]),
                ("P0715".to_owned(), OBD_GEARBOX, [false, true, false])
            ]
        );
        assert!(
            obd::readiness(&mut simulator, &link).unwrap()[0]
                .monitors
                .iter()
                .all(|monitor| monitor.ready)
        );
        assert!(!obd::clear(&mut simulator, &link, &before.targets).1);
        let after = obd::faults(&mut simulator, &mut link).unwrap();
        assert_eq!(after.readiness[0].lamp, Some(false));
        assert_eq!(
            codes(&after),
            [("P0420".to_owned(), OBD_ENGINE, [false, false, true])],
            "a permanent code stays until its test passes"
        );
        assert!(
            obd::readiness(&mut simulator, &link).unwrap()[0]
                .monitors
                .iter()
                .any(|monitor| !monitor.ready)
        );
    }

    #[test]
    fn unknown_ecus_stay_silent() {
        let mut simulator = Simulator::new(database());
        // Address 01 (ABS) has no ECU in the database.
        simulator.connect_can("01", "740", "760", None).unwrap();
        assert!(matches!(
            simulator.request(&[0x10, 0x03]),
            Err(elm::Error::Adapter(_))
        ));
    }
}
