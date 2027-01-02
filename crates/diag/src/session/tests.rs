use std::io::{Cursor, Write};

use serde_json::json;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;
use crate::db::{Addressing, Layout};
use crate::elm::log::tests::Captured;

/// ECUs answering by connection and request; logs what it is asked. A request
/// written "<session>:<request>" gets its reply only in that session.
#[derive(Default)]
struct Fake {
    bus_error: bool,
    physical: bool,
    fail_setup: bool,
    stale: Option<Vec<u8>>,
    replies: BTreeMap<(String, String), String>,
    target: String,
    session: String,
    log: Vec<String>,
}

impl Fake {
    fn answers(mut self, target: &str, exchanges: &[(&str, &str)]) -> Self {
        for (request, reply) in exchanges {
            self.replies
                .insert((target.into(), (*request).into()), (*reply).into());
        }
        self
    }
}

impl Adapter for Fake {
    fn physical_can(&self) -> bool {
        self.physical
    }
    fn can_line(&self) -> Option<bool> {
        Some(false)
    }
    fn select_can_line(&mut self, second: bool) -> Result<(), elm::Error> {
        self.log.push(format!("second {second}"));
        if self.fail_setup {
            Err(elm::Error::Configuration("STP 53".into()))
        } else {
            Ok(())
        }
    }
    fn connect_can(
        &mut self,
        _: &str,
        tx: &str,
        rx: &str,
        rate: Option<CanBitRate>,
    ) -> Result<(), elm::Error> {
        if self.fail_setup {
            return Err(elm::Error::Configuration("AT SH".into()));
        }
        self.target = tx.into();
        self.log.push(format!("can {tx} {rx} {rate:?}"));
        Ok(())
    }

    fn connect_kline(&mut self, address: &str, init: KLineInit) -> Result<(), elm::Error> {
        self.target = address.into();
        self.log.push(format!("kline {address} {init:?}"));
        Ok(())
    }

    fn connect_doip(&mut self, address: &str) -> Result<(), elm::Error> {
        self.target = address.into();
        self.log.push(format!("doip {address}"));
        Ok(())
    }

    fn start_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        self.request(request)
    }

    fn quick_scan_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        self.log.push(format!("short {}", self.target));
        self.request(request)
    }

    fn request(&mut self, payload: &[u8]) -> Result<Vec<u8>, elm::Error> {
        let request = hex::upper(payload);
        self.log.push(request.clone());
        if self.bus_error {
            return Err(elm::Error::Adapter("CAN ERROR".into()));
        }
        if let Some(stale) = self.stale.take() {
            return Ok(stale);
        }
        let in_session = format!("{}:{request}", self.session);
        let reply = [in_session, request.clone()]
            .into_iter()
            .find_map(|key| self.replies.get(&(self.target.clone(), key)))
            .ok_or_else(|| elm::Error::Adapter("NO DATA".into()))?;
        if request.starts_with("10") {
            self.session = request;
        }
        Ok(hex::parse(reply).unwrap())
    }
}

fn ascii(text: &str) -> String {
    hex::upper(text.as_bytes())
}

fn database() -> Database<Cursor<Vec<u8>>> {
    let index = r#"{
        "UCH.json": {"ecuname": "UCH", "group": "UCH", "protocol": "CAN", "address": "26",
            "projects": ["X84"], "autoidents": [{"diagnostic_version": "8",
            "supplier_code": "CONTI", "soft_version": "1426", "version": "1000"}]},
        "EPS.json": {"ecuname": "EPS", "group": "EPS", "protocol": "CAN", "address": "04",
            "projects": ["X84"], "autoidents": [{"diagnostic_version": "4",
            "supplier_code": "TRW", "soft_version": "0101", "version": "0203"}]},
        "INJ.json": {"ecuname": "Injection", "group": "Injection", "protocol": "KWP2000",
            "address": "7A", "projects": ["X84"], "autoidents": [{"diagnostic_version": "130",
            "supplier_code": "SGM", "soft_version": "0A0B", "version": "0C0D"}]},
        "ABS.json": {"ecuname": "ABS", "group": "ABS", "protocol": "CAN", "address": "01",
            "projects": ["X95"], "autoidents": []}
    }"#;
    archive(&[("db.json", index)])
}

fn archive(files: &[(&str, &str)]) -> Database<Cursor<Vec<u8>>> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(content.as_bytes()).unwrap();
    }
    let mut archive = writer.finish().unwrap();
    archive.set_position(0);
    Database::from_reader(archive).unwrap()
}

fn eps_record(supplier: &str) -> String {
    format!(
        "6180000000000004{}000000000101020300000000000000",
        ascii(supplier)
    )
}

/// UCH (CAN, UDS), EPS (CAN, refuses UDS), injection (K-line).
fn vehicle() -> Fake {
    let supplier = format!("62F18A{}", ascii("CONTINENTAL "));
    let soft = format!("62F194{}FFFF", ascii("1426"));
    let version = format!("62F195{}", ascii("1000    "));
    let eps = eps_record("TRW ");
    let injection = format!("618082{}0A0B00000C0D0000", ascii("SGM "));
    Fake::default()
        .answers(
            "745",
            &[
                ("1003", "5003"),
                ("22F1A0", "62F1A008"),
                ("22F18A", &supplier),
                ("22F194", &soft),
                ("22F195", &version),
                ("1001", "5001"),
            ],
        )
        .answers(
            "742",
            &[
                ("1003", "7F1012"),
                ("10C0", "50C0"),
                ("2180", &eps),
                ("1081", "5081"),
            ],
        )
        .answers("7A", &[("10C0", "50C0"), ("2180", &injection)])
}

fn found(address: &str, bus: Protocol, href: &str, ident: [&str; 4]) -> Found {
    let [diagnostic_version, supplier_code, soft_version, version] = ident.map(String::from);
    Found {
        can_route: None,
        address: address.into(),
        bus,
        ident: AutoIdent {
            diagnostic_version,
            supplier_code,
            soft_version,
            version,
        },
        definition: Some((href.into(), Match::Exact)),
    }
}

#[test]
fn only_shortens_the_next_probe_of_a_fully_silent_can_pair() {
    let mut db = database();
    db.ecus
        .get_mut("ABS.json")
        .unwrap()
        .projects
        .push("X84".into());
    let mut adapter = vehicle();
    adapter.physical = true;
    adapter.replies.retain(|(target, _), _| target != "745");
    let mut session = Session::new(adapter);
    let scan = |session: &mut Session<Fake>| {
        session.adapter.log.clear();
        session.scan(&db, Some("X84"), |_, _, _| {}).unwrap();
        session
            .adapter
            .log
            .iter()
            .filter(|line| line.starts_with("short"))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert!(scan(&mut session).is_empty());
    let cancel = AtomicBool::new(true);
    assert!(matches!(
        session.scan_cancellable(&db, Some("X84"), &cancel, |_, _, _| {}),
        Err(Error::Cancelled)
    ));
    assert!(scan(&mut session).is_empty());
    // The first target is silent too, but no other CAN unit has answered yet.
    assert_eq!(scan(&mut session), ["short 745", "short 745"]);
    assert!(scan(&mut session).is_empty());
    session
        .adapter
        .replies
        .insert(("745".into(), "1003".into()), "7F1012".into());
    assert_eq!(scan(&mut session), ["short 745"]);
    assert!(scan(&mut session).is_empty());
    session.adapter.replies.clear();
    assert!(scan(&mut session).is_empty());
    session.forget_vehicle();
    session.adapter = vehicle();
    session.adapter.physical = true;
    assert!(scan(&mut session).is_empty());
}

#[test]
fn one_physical_route_is_identified_once_but_keeps_both_editor_addresses() {
    let mut db = database();
    db.projects
        .entry("X84".into())
        .or_default()
        .routes
        .insert("04".into(), Some(("745".into(), "765".into())));
    let mut adapter = vehicle();
    adapter.physical = true;
    let mut session = Session::new(adapter);
    let found = session.scan(&db, Some("X84"), |_, _, _| {}).unwrap();
    assert_eq!(found.len(), 3);
    assert_eq!(found[0].ident, found[1].ident);
    assert_eq!(
        session
            .adapter
            .log
            .iter()
            .filter(|q| *q == "22F1A0")
            .count(),
        1
    );
    session.discovered_mut()[0].definition = None;
    assert_eq!(
        session
            .coverage()
            .map(|u| u.address.as_str())
            .collect::<Vec<_>>(),
        ["26", "7A"]
    );
    session.adapter.log.clear();
    session
        .vehicle_information(std::time::Instant::now() + crate::identification::READ_BUDGET)
        .unwrap();
    assert_eq!(
        session
            .adapter
            .log
            .iter()
            .filter(|q| *q == "22F190")
            .count(),
        1
    );
    // A logical gateway may use the diagnostic address even with identical CAN IDs.
    session.adapter.physical = false;
    assert_eq!(session.coverage().count(), 3);
    session.adapter.physical = true;
    session.discovered_mut()[0].can_route.as_mut().unwrap().rx = "766".into();
    assert_eq!(session.coverage().count(), 3);
    session.discovered_mut()[0].can_route = None;
    assert_eq!(session.coverage().count(), 3);
}

#[test]
fn cancelling_discovery_discards_partial_results_and_allows_a_fresh_scan() {
    let mut session = Session::new(vehicle());
    let db = database();
    let cancel = AtomicBool::new(false);
    let result = session.scan_cancellable(&db, Some("X84"), &cancel, |done, _, ecu| {
        assert_eq!(done, 1);
        assert!(ecu.is_some());
        cancel.store(true, Ordering::Relaxed);
    });
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(session.discovered().is_empty());
    assert!(!session.connection.live_scan);
    assert_eq!(
        session.scan(&db, Some("X84"), |_, _, _| {}).unwrap().len(),
        3
    );
}

#[test]
fn scan_stops_on_failed_adapter_setup() {
    let mut adapter = vehicle();
    adapter.fail_setup = true;
    let mut session = Session::new(adapter);
    let result = session.scan(&database(), Some("X84"), |_, _, _| {});
    assert!(matches!(
        result,
        Err(Error::Adapter(elm::Error::Configuration(_)))
    ));
}

#[test]
fn closes_uds_and_tries_legacy_identification_after_a_refusal() {
    let mut session = Session::new(Fake::default().answers(
        "745",
        &[
            ("1003", "5003"),
            ("22F1A0", "7F2231"),
            ("1001", "5001"),
            ("10C0", "50C0"),
            ("2180", "618001414243440102030405060708"),
            ("1081", "5081"),
        ],
    ));
    let (ident, _) = session
        .identify_on_can(&database(), "26", Some("X84"), &mut CanScan::default())
        .unwrap()
        .unwrap();
    assert_eq!(ident.supplier_code, "ABCD");
    assert_eq!(
        session.adapter.log[1..],
        ["1003", "22F1A0", "1001", "10C0", "2180", "1081"]
    );
}

#[test]
fn preserves_supplier_bytes_and_strips_version_padding() {
    let mut session = Session::new(Fake::default().answers(
        "745",
        &[
            ("22F1A0", "62F1A008"),
            ("22F18A", "62F18A41DEFF"),
            ("22F194", "62F1945300"),
            ("22F195", "62F19556312000FF"),
        ],
    ));
    session
        .adapter
        .connect_can("26", "745", "765", None)
        .unwrap();
    let ident = session.read_uds_ident().unwrap().unwrap();
    assert_eq!(ident.supplier_code, "A\u{de}\u{ff}");
    assert_eq!(ident.version, "V1");
}

#[test]
fn scans_a_vehicle_like_ddt4all() {
    let mut session = Session::new(vehicle());
    let mut progress = Vec::new();
    let ecus = session
        .scan(&database(), Some("X84"), |done, total, ecu| {
            progress.push((done, total, ecu.map(|e| e.address.clone())));
        })
        .unwrap();
    assert_eq!(
        ecus,
        [
            Found {
                can_route: Some(CanRoute {
                    tx: "742".into(),
                    rx: "762".into()
                }),
                ..found(
                    "04",
                    Protocol::Can,
                    "EPS.json",
                    ["4", "TRW ", "0101", "0203"]
                )
            },
            Found {
                can_route: Some(CanRoute {
                    tx: "745".into(),
                    rx: "765".into()
                }),
                ..found(
                    "26",
                    Protocol::Can,
                    "UCH.json",
                    ["8", "CONTINENTAL ", "1426", "1000"]
                )
            },
            found(
                "7A",
                Protocol::Kwp2000,
                "INJ.json",
                ["130", "SGM ", "0A0B0000", "0C0D0000"]
            ),
        ]
    );
    let at = |address: &str| Some(address.to_owned());
    assert_eq!(
        progress,
        [(1, 3, at("04")), (2, 3, at("26")), (3, 3, at("7A"))]
    );
    let expected = [
        // EPS refuses UDS: the KWP2000 identification record instead.
        "can 742 762 None",
        "1003",
        "10C0",
        "2180",
        "1081",
        // UCH identifies over UDS, then goes back to its default session.
        "can 745 765 None",
        "1003",
        "22F1A0",
        "22F18A",
        "22F194",
        "22F195",
        "1001",
        // Injection on K-line: 5-baud init, session, record.
        "kline 7A Slow",
        "10C0",
        "2180",
    ];
    assert_eq!(session.adapter.log, expected);
}

#[test]
fn scans_iso9141_without_starting_a_diagnostic_session() {
    let mut db = database();
    db.ecus.retain(|name, _| name == "INJ.json");
    db.ecus.get_mut("INJ.json").unwrap().protocol = Protocol::Iso8;
    let mut session = Session::new(vehicle());
    let found = session.scan(&db, None, |_, _, _| {}).unwrap();
    assert_eq!(found[0].definition, Some(("INJ.json".into(), Match::Exact)));
    assert_eq!(session.adapter.log, ["kline 7A Iso9141", "2180"]);
}

#[test]
fn scans_every_address_without_a_vehicle() {
    let mut session = Session::new(vehicle());
    let mut tried = 0;
    let ecus = session
        .scan(&database(), None, |done, _, _| tried = done)
        .unwrap();
    assert_eq!((tried, ecus.len()), (4, 3), "ABS at 01 doesn't answer");
}

#[test]
fn rejects_obd_before_any_traffic_on_non_can_adapters() {
    let mut session = Session::new(Fake::default());
    assert!(
        session
            .obd_faults()
            .unwrap_err()
            .to_string()
            .contains("Ethernet")
    );
    assert!(session.obd_pids().is_err());
    assert!(session.adapter.log.is_empty());
}

#[test]
fn scans_and_opens_ecus_on_ethernet() {
    // As ddt4all's converter lists them: no protocol.
    let index = r#"{"GW.json": {"ecuname": "Gateway", "group": "GW", "protocol": "",
        "address": "D4", "projects": ["XHN"], "autoidents": [{"diagnostic_version": "8",
        "supplier_code": "SUPPLIER", "soft_version": "SOFT-1", "version": "VERSION-0001-0002-3"}]}}"#;
    // Versions this long are why identities are read whole.
    let (supplier, soft, version) = (
        ascii("SUPPLIER"),
        ascii("SOFT-1"),
        ascii("VERSION-0001-0002-3"),
    );
    let adapter = Fake::default().answers(
        "D4",
        &[
            ("1003", "5003"),
            ("22F1A0", "62F1A008"),
            ("22F18A", &format!("62F18A{supplier}")),
            ("22F194", &format!("62F194{soft}")),
            ("22F195", &format!("62F195{version}")),
            ("1001", "5001"),
        ],
    );
    let mut session = Session::new(adapter);
    let ecus = session
        .scan(&archive(&[("db.json", index)]), Some("XHN"), |_, _, _| {})
        .unwrap();
    assert_eq!(
        ecus,
        [found(
            "D4",
            Protocol::Doip,
            "GW.json",
            ["8", "SUPPLIER", "SOFT-1", "VERSION-0001-0002-3"]
        )]
    );
    assert_eq!(session.adapter.log[0], "doip D4");
    let obd = Obd {
        protocol: Protocol::Doip,
        address: "D4".into(),
        ..Obd::default()
    };
    connect(&mut session.adapter, &obd).unwrap();
    assert_eq!(session.adapter.log.last().unwrap(), "doip D4");
}

#[test]
fn lists_ecus_missing_from_the_database() {
    let acme = eps_record("ACME");
    let stranger = Fake::default().answers(
        "742",
        &[("1003", "7F1012"), ("10C0", "50C0"), ("2180", &acme)],
    );
    let mut session = Session::new(stranger);
    let ecus = session
        .scan(&database(), Some("X84"), |_, _, _| {})
        .unwrap();
    assert_eq!(ecus.len(), 1);
    assert_eq!(ecus[0].definition, None);
    assert_eq!(ecus[0].ident.supplier_code, "ACME");
}

/// A definition's href, address and reads: sent bytes, and the length a reply
/// needs to hold the read's one-byte output.
type Definition<'a> = (&'a str, &'a str, &'a [(&'a str, usize)]);

fn definitions(ecus: &[Definition]) -> Database<Cursor<Vec<u8>>> {
    let mut index = serde_json::Map::new();
    let mut files = Vec::new();
    for &(href, address, reads) in ecus {
        index.insert(
            href.into(),
            json!({"ecuname": href, "group": "UCH", "protocol": "CAN", "address": address,
                "projects": [], "autoidents": []}),
        );
        let requests: Vec<_> = reads
            .iter()
            .map(|&(sent, len)| {
                json!({"name": sent, "sentbytes": sent,
                    "receivebyte_dataitems": {"Value": {"firstbyte": len}}})
            })
            .collect();
        let (tx, rx) = Addressing::builtin().can_ids(address, false).unwrap();
        let file = json!({"obd": {"protocol": "CAN", "send_id": tx, "recv_id": rx,
            "funcaddr": address}, "devices": [], "requests": requests, "data": {"Value": {}}});
        files.push((href, file.to_string()));
    }
    let index = serde_json::Value::Object(index).to_string();
    let mut all = vec![("db.json", index.as_str())];
    all.extend(files.iter().map(|(href, json)| (*href, json.as_str())));
    archive(&all)
}

/// An ECU at 26 that answers 2101 and 2102 but refuses 2103.
fn unidentified() -> (Session<Fake>, Vec<Found>) {
    let ecu = Fake::default().answers(
        "745",
        &[
            ("10C0", "50C0"),
            ("2101", "61015002"),
            ("2102", "610207"),
            ("2103", "7F2112"),
            ("3101", "7101"),
        ],
    );
    let unknown = Found {
        can_route: None,
        address: "26".into(),
        bus: Protocol::Can,
        ident: AutoIdent::default(),
        definition: None,
    };
    let exact = found("04", Protocol::Can, "D.json", ["", "", "", ""]);
    (Session::new(ecu), vec![unknown, exact])
}

#[test]
fn finds_the_definition_an_ecu_answers_in_full() {
    let mut db = definitions(&[
        ("A.json", "26", &[("2101", 3), ("2103", 3)]),
        ("B.json", "26", &[("2101", 3), ("2102", 3), ("3101", 3)]),
        ("C.json", "26", &[("2104", 3)]),
        ("D.json", "04", &[("2105", 3)]),
    ]);
    let (mut session, mut found) = unidentified();
    session.expert = true;
    let mut progress = Vec::new();
    session
        .find_closest(
            &mut db,
            &mut found,
            None,
            &AtomicBool::new(false),
            |stage, done, total| progress.push((stage, done, total)),
        )
        .unwrap();
    let tested = Match::Tested {
        answered: 2,
        reads: 2,
    };
    assert_eq!(found[0].definition, Some(("B.json".into(), tested)));
    assert_eq!(found[1].definition.as_ref().unwrap().1, Match::Exact);
    // Four distinct commands; C's is never sent.
    let (reading, testing) = (Stage::Reading, Stage::Testing);
    assert_eq!(
        progress,
        [
            (reading, 1, 3),
            (reading, 2, 3),
            (reading, 3, 3),
            (testing, 1, 4),
            (testing, 2, 4),
            (testing, 3, 4),
            (testing, 4, 4),
        ]
    );
    // One connection for both; B's 2101 comes from A's test, and its routine
    // isn't a read.
    assert_eq!(
        session.adapter.log,
        ["can 745 765 None", "10C0", "2101", "2103", "2102"]
    );
}

#[test]
fn keeps_the_closest_when_none_answers_in_full() {
    let mut db = definitions(&[
        // The reply to 2101 is too short for an output at byte 5.
        ("A.json", "26", &[("2101", 5), ("2102", 3)]),
        // After 2103, it can't beat A's half: 2106 isn't sent.
        ("B.json", "26", &[("2103", 3), ("2106", 3)]),
        ("C.json", "26", &[("2107", 3)]),
    ]);
    let (mut session, mut found) = unidentified();
    let mut checked = Vec::new();
    let cancel = AtomicBool::new(false);
    session
        .find_closest(&mut db, &mut found, None, &cancel, |stage, done, total| {
            if stage == Stage::Testing {
                checked.push((done, total));
            }
        })
        .unwrap();
    let tested = Match::Tested {
        answered: 1,
        reads: 2,
    };
    assert_eq!(found[0].definition, Some(("A.json".into(), tested)));
    assert!(!session.adapter.log.contains(&"2106".to_owned()));
    assert!(session.adapter.log.contains(&"2107".to_owned()));
    // 2106 counts as checked once B, its last reader, is dropped.
    let done: Vec<usize> = checked.iter().map(|&(done, _)| done).collect();
    assert_eq!(done, [1, 2, 3, 4, 5, 5]);
    assert!(checked.iter().all(|&(_, total)| total == 5));
}

#[test]
fn stops_when_cancelled() {
    let mut db = definitions(&[("A.json", "26", &[("2101", 3), ("2102", 3)])]);
    let (mut session, mut found) = unidentified();
    let cancel = AtomicBool::new(false);
    let result = session.find_closest(&mut db, &mut found, None, &cancel, |stage, _, _| {
        if stage == Stage::Testing {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(found[0].definition, None);
    assert_eq!(session.adapter.log.last().unwrap(), "2101");
}

#[test]
fn reads_identification_records() {
    let long = hex::parse(&eps_record("TRW ")).unwrap();
    assert_eq!(kwp_ident(&long).unwrap().supplier_code, "TRW ");
    let short = hex::parse(&format!("618082{}0A0B00000C0D0000", ascii("SGM "))).unwrap();
    assert_eq!(kwp_ident(&short).unwrap().diagnostic_version, "130");
    assert_eq!(kwp_ident(&[0x61, 0x80, 0x01]), None);
}

const UCH: &str = r#"{
    "ecuname": "UCH",
    "obd": {"protocol": "CAN", "send_id": "745", "recv_id": "765", "baudrate": 250000, "funcaddr": "26"},
    "devices": [],
    "requests": [
        {"name": "StartDiagnosticSession", "sentbytes": "1081",
            "sendbyte_dataitems": {"Session Name": {"firstbyte": 2}}},
        {"name": "Tester Present", "sentbytes": "3E00"},
        {"name": "ReadSpeed", "sentbytes": "2101",
            "receivebyte_dataitems": {"Speed": {"firstbyte": 3}, "Gear": {"firstbyte": 4}}},
        {"name": "ReadCounter", "sentbytes": "2102", "manualsend": true,
            "receivebyte_dataitems": {"Counter": {"firstbyte": 3}}},
        {"name": "ReadOdometer", "sentbytes": "2103",
            "receivebyte_dataitems": {"Odometer": {"firstbyte": 3}}},
        {"name": "RoutineReset", "sentbytes": "3101FF00",
            "receivebyte_dataitems": {"Result": {"firstbyte": 3}}},
        {"name": "WriteLimit", "sentbytes": "2E010000",
            "sendbyte_dataitems": {"Limit": {"firstbyte": 3}}},
        {"name": "ReadDTCInformation.ReportDTC", "sentbytes": "1902FF", "shiftbytescount": 4,
            "receivebyte_dataitems": {"DTCDeviceIdentifier": {"firstbyte": 4}}},
        {"name": "ClearDiagnosticInformation.All", "sentbytes": "14FFFFFF"}
    ],
    "data": {
        "Session Name": {"lists": {"129": "Default", "192": "After sales", "3": "Extended diagnostic"}},
        "Speed": {"scaled": true}, "Gear": {"lists": {"1": "D", "2": "R"}},
        "Counter": {}, "Odometer": {}, "Result": {},
        "Limit": {"bitscount": 16, "bytescount": 2, "scaled": true},
        "DTCDeviceIdentifier": {"bitscount": 16, "bytescount": 2, "lists": {"36882": "Battery voltage"}}
    }
}"#;

#[test]
fn opens_and_reconnects_to_a_scanned_ecu_on_its_project_route() {
    let db = archive(&[(
        "db.json",
        r#"{
        "BODY.json": {"ecuname": "Body", "group": "Body", "protocol": "CAN", "address": "2D",
            "projects": ["PZ1A"], "autoidents": [{"diagnostic_version": "8",
            "supplier_code": "BODY", "soft_version": "1426", "version": "1000"}]}
    }"#,
    )]);
    let adapter = Fake::default().answers(
        "18DA2DF1",
        &[
            ("1003", "5003"),
            ("22F1A0", "62F1A008"),
            ("22F18A", "62F18A424F4459"),
            ("22F194", "62F19431343236"),
            ("22F195", "62F19531303030"),
            ("1001", "5001"),
            ("2101", "61015002"),
        ],
    );
    let mut session = Session::new(adapter);
    let scanned = session.scan(&db, Some("PZ1A"), |_, _, _| {}).unwrap();
    let [found] = scanned.as_slice() else {
        panic!("expected one ECU");
    };
    assert_eq!(found.definition, Some(("BODY.json".into(), Match::Exact)));
    let saved = serde_json::to_string(found).unwrap();
    let found: Found = serde_json::from_str(&saved).unwrap();

    let mut file = EcuFile::from_json(UCH.as_bytes()).unwrap();
    file.obd.address = "2D".into();
    file.obd.send_id = "740".into();
    file.obd.recv_id = "760".into();
    session.adapter.log.clear();
    session.open_found(file.clone(), &found).unwrap();
    assert_eq!(
        session.send_command(&[0x21, 1]).unwrap(),
        [0x61, 1, 0x50, 2]
    );
    session
        .run_on_adapter(|adapter| adapter.connect_can("26", "745", "765", None))
        .unwrap();
    assert_eq!(
        session.send_command(&[0x21, 1]).unwrap(),
        [0x61, 1, 0x50, 2]
    );
    session.open(file).unwrap();
    let routes: Vec<_> = session
        .adapter
        .log
        .iter()
        .filter(|s| s.starts_with("can "))
        .map(String::as_str)
        .collect();
    assert_eq!(
        routes,
        [
            "can 18DA2DF1 18DAF12D None",
            "can 745 765 None",
            "can 18DA2DF1 18DAF12D None",
            "can 740 760 None",
        ]
    );
}

const SCREEN: &str = r#"{"screens": {"Main": {
    "presend": [{"Delay": "0", "RequestName": "ReadCounter"}],
    "displays": [
        {"text": "Speed", "request": "ReadSpeed"}, {"text": "Gear", "request": "ReadSpeed"},
        {"text": "Counter", "request": "ReadCounter"}, {"text": "Odometer", "request": "ReadOdometer"},
        {"text": "Result", "request": "RoutineReset"}, {"text": "Ghost", "request": "NoSuchRequest"}
    ],
    "buttons": [{"text": "Set limit", "send": [{"Delay": "0", "RequestName": "WriteLimit"}]}]
}}}"#;

fn opened() -> Session<Fake> {
    let uch = vehicle().answers(
        "745",
        &[
            ("22F190", &format!("62F190{}", ascii("ZZZTEST0000000001"))),
            ("22F18A", &format!("62F18A{}", ascii("CONTI   "))),
            ("1003", "5003"),
            ("10C0", "50C0"),
            ("3E00", "7E00"),
            ("2101", "61015002"),
            ("2102", "610207"),
            ("2103", "7F2112"),
            ("2E010082", "6E0100"),
            ("1902FF", "5902FF90121609"),
            ("14FFFFFF", "7F1422"),
        ],
    );
    let mut session = Session::new(uch);
    let scan = session
        .scan(&database(), Some("X84"), |_, _, _| {})
        .unwrap();
    session.adapter.log.clear();
    session
        .open_found(EcuFile::from_json(UCH.as_bytes()).unwrap(), &scan[1])
        .unwrap();
    session
}

#[test]
fn an_ordinary_read_allows_changes_even_with_ambiguous_or_partial_identities() {
    for version in ["10", "", "1000"] {
        let mut db = database();
        db.ecus.get_mut("UCH.json").unwrap().autoidents[0].version = version.into();
        if version == "1000" {
            db.ecus
                .insert("Twin.json".into(), db.ecus["UCH.json"].clone());
        }
        let mut session = opened();
        session.expert = true;
        let file = session.ecu().unwrap().clone();
        let found = session.scan(&db, Some("X84"), |_, _, _| {}).unwrap();
        assert!(matches!(found[1].definition, Some((_, Match::Exact))));
        session.open_found(file, &found[1]).unwrap();
        assert!(session.send_command(&[0x2e, 1, 0, 130]).is_err());
        session.send_command(&[0x21, 1]).unwrap();
        session.adapter.log.clear();
        session.send_command(&[0x2e, 1, 0, 130]).unwrap();
        assert_eq!(session.adapter.log, ["2E010082"]);
    }
}

#[test]
fn report_invalidation_follows_attempted_writes_even_when_the_reply_is_lost() {
    let mut session = opened();
    session.expert = true;
    session.send_command(&[0x21, 1]).unwrap();
    assert!(!session.take_write_attempt());
    session.send_command(&[0x2e, 1, 0, 130]).unwrap();
    assert!(session.take_write_attempt());
    assert!(!session.take_write_attempt());
    assert!(session.send_command(&[0x2e, 1, 0, 131]).is_err());
    assert_eq!(session.adapter.log.last().unwrap(), "2E010083");
    assert!(session.take_write_attempt());
}

#[test]
fn a_saved_match_or_manual_open_still_needs_a_read() {
    let mut session = opened();
    session.expert = true;
    let file = session.ecu().unwrap().clone();
    let saved = session.discovered().to_vec();
    session.open(file.clone()).unwrap();
    assert!(session.send_command(&[0x2e, 1, 0, 130]).is_err());
    *session.discovered_mut() = saved.clone();
    session.open_found(file, &saved[1]).unwrap();
    assert!(session.clear_faults().is_err());
    assert!(session.send_command(&[0x21, 1]).is_ok());
    session.send_command(&[0x2e, 1, 0, 130]).unwrap();
    assert!(!session.adapter.log.iter().any(|s| s.starts_with("14")));
}

#[test]
fn a_different_route_cannot_reuse_a_read() {
    let mut session = opened();
    session.expert = true;
    let file = session.ecu().unwrap().clone();
    let exact = session.discovered()[1].clone();
    for how in [
        Match::Closest,
        Match::Tested {
            answered: 1,
            reads: 1,
        },
        Match::Chosen,
    ] {
        let mut other = exact.clone();
        other.definition = Some(("UCH.json".into(), how));
        session.open_found(file.clone(), &other).unwrap();
        assert!(session.send_command(&[0x2e, 1, 0, 130]).is_err());
    }
    session.send_command(&[0x21, 1]).unwrap();
    let mut other = exact.clone();
    other.can_route.as_mut().unwrap().rx = "766".into();
    session.open_found(file.clone(), &other).unwrap();
    assert!(session.send_command(&[0x2e, 1, 0, 130]).is_err());
    session.replace_adapter(vehicle()).unwrap();
    session.open_found(file, &exact).unwrap();
    assert!(matches!(
        session.send_command(&[0x2e, 1, 0, 130]),
        Err(Error::Adapter(elm::Error::UnverifiedTarget))
    ));
}

#[test]
fn failed_empty_and_session_replies_do_not_enable_changes() {
    let mut session = opened();
    session.expert = true;
    session.tester_present().unwrap();
    session.send_command(&[0x10, 0xc0]).unwrap();
    assert!(session.send_command(&[0x21, 3]).is_err());
    for reply in ["6101", "6102FF", "7F2131"] {
        session
            .adapter
            .replies
            .insert(("745".into(), "2101".into()), reply.into());
        let _ = session.send_command(&[0x21, 1]);
        assert!(matches!(
            session.send_command(&[0x31, 1, 0xff, 0]),
            Err(Error::Adapter(elm::Error::UnverifiedTarget))
        ));
    }
    assert!(
        !session
            .adapter
            .log
            .iter()
            .any(|line| line.starts_with("31"))
    );
}

#[test]
fn utilities_require_a_read_on_the_selected_route_and_cannot_bypass_obd_confirmation() {
    let mut session = opened();
    session.expert = true;
    let file = EcuFile::from_json(UCH.as_bytes()).unwrap();
    for source in [
        UtilitySource::Plugin("Other.json", &file),
        UtilitySource::Macro(&mut |_| None),
    ] {
        session.run_utility(source, |adapter| {
            adapter.connect_can("26", "745", "766", None).unwrap();
            assert!(adapter.request(&[0x2e, 1, 0, 130]).is_err());
            adapter.connect_can("26", "745", "765", None).unwrap();
            adapter.request(&[0x21, 1]).unwrap();
            assert!(adapter.request(&[4]).is_err());
            assert!(adapter.start_session(&[0x14, 0xff]).is_err());
            adapter.request(&[0x2e, 1, 0, 130]).unwrap();
        });
    }
    assert!(session.send_command(&[4]).is_err());
    assert_eq!(
        session
            .adapter
            .log
            .iter()
            .filter(|s| s.starts_with("2E"))
            .count(),
        2
    );
    assert!(
        !session
            .adapter
            .log
            .iter()
            .any(|s| s == "04" || s.starts_with("14") || s.starts_with("22F1"))
    );
}

fn screen() -> Screen {
    Layout::from_json(SCREEN.as_bytes())
        .unwrap()
        .screens
        .remove("Main")
        .unwrap()
}

mod backups;

#[test]
fn opens_in_the_extended_session_at_the_scans_speed() {
    // The definition says 250 kbit/s, but the scan found the ECU at 500.
    let session = opened();
    assert_eq!(session.adapter.log, ["can 745 765 None", "1003"]);
    let names: Vec<&str> = session
        .sessions()
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "After sales (default) [10C0]",
            "Extended diagnostic [1003]",
            "Default [1081]",
            "After sales [10C0]",
        ]
    );
}

#[test]
fn screen_switch_discards_a_stale_echo_and_only_retries_reads() {
    let mut session = opened();
    session.adapter.stale = Some(vec![0x61, 1, 42]);
    session.open_screen(&screen()).unwrap();
    assert_eq!(session.adapter.log[2..], ["2102", "2102"]);
    session.expert = true;
    session
        .adapter
        .replies
        .insert(("745".into(), "2E010082".into()), "61022A".into());
    assert!(matches!(
        session.screen_request(&[0x2e, 1, 0, 0x82]),
        Err(Error::Adapter(elm::Error::Mismatch))
    ));
    assert_eq!(session.adapter.log[4..], ["2E010082"]);
    let sent = session.adapter.log.len();
    session
        .adapter
        .replies
        .insert(("745".into(), "2102".into()), "610144".into());
    assert!(session.open_screen(&screen()).is_err());
    assert_eq!(session.adapter.log[sent..], ["2102", "2102"]);
}

#[test]
fn reads_a_screen() {
    let mut session = opened();
    let screen = screen();
    session.open_screen(&screen).unwrap();
    let read = session.read_screen(&screen).unwrap();
    let value = |request: &str, data: &str| read[request].values[data].clone();
    assert_eq!(value("ReadSpeed", "Speed").as_deref(), Some("80"));
    assert_eq!(value("ReadSpeed", "Gear").as_deref(), Some("R"));
    assert_eq!(value("ReadOdometer", "Odometer"), None);
    let problem = |request: &str| read[request].problem.clone().unwrap();
    assert!(problem("ReadOdometer").contains("refused"));
    assert!(!read.contains_key("RoutineReset"));
    assert_eq!(problem("NoSuchRequest"), "not in the ECU file");
    assert!(!read.contains_key("ReadCounter"), "sent only on demand");
    // The presend once, then each display request once, in the session already open.
    assert_eq!(session.adapter.log[2..], ["2102", "2103", "2101"]);
}

#[test]
fn a_screen_read_enables_explicit_actions_but_polling_cannot_run_them() {
    let mut session = opened();
    session.expert = true;
    let routine = [0x31, 1, 0xff, 0];
    assert!(matches!(
        session.send_command(&routine),
        Err(Error::Adapter(elm::Error::UnverifiedTarget))
    ));
    session
        .adapter
        .replies
        .insert(("745".into(), "3101FF00".into()), "7101FF00".into());
    session.adapter.log.clear();
    session.read_screen(&screen()).unwrap();
    assert_eq!(session.adapter.log, ["2103", "2101"]);
    session.send_command(&routine).unwrap();
    assert_eq!(session.adapter.log, ["2103", "2101", "3101FF00"]);
}

#[test]
fn an_undecodable_screen_read_does_not_enable_changes() {
    let mut session = opened();
    session.expert = true;
    let mut screen = screen();
    screen.displays.retain(|d| d.request == "ReadSpeed");
    session
        .ecu
        .as_mut()
        .unwrap()
        .file
        .requests
        .iter_mut()
        .find(|r| r.name == "ReadSpeed")
        .unwrap()
        .min_bytes = 9;
    let read = session.read_screen(&screen).unwrap();
    assert!(read["ReadSpeed"].values.values().all(Option::is_none));
    assert!(matches!(
        session.send_command(&[0x2e, 1, 0, 130]),
        Err(Error::Adapter(elm::Error::UnverifiedTarget))
    ));
    assert!(
        !session
            .adapter
            .log
            .iter()
            .any(|line| line.starts_with("2E"))
    );
}

#[test]
fn writes_need_expert_mode() {
    let mut session = opened();
    session.read_screen(&screen()).unwrap();
    let button = &screen().buttons[0];
    let inputs = BTreeMap::from([("Limit".to_owned(), "130".to_owned())]);
    assert!(matches!(
        session.press_button(button, &inputs),
        Err(Error::Blocked(0x2E))
    ));
    session.expert = true;
    let replies = session.press_button(button, &inputs).unwrap();
    assert_eq!(replies["WriteLimit"].problem, None);
    assert_eq!(session.adapter.log.last().unwrap(), "2E010082");
}

#[test]
fn logs_what_buttons_write() {
    let mut session = opened();
    session.read_screen(&screen()).unwrap();
    let out = Captured::default();
    session.log_screens_to(ScreenLog::new(out.clone()));
    let layout = Layout::from_json(
        br#"{"screens": {"Main": {"buttons": [{"text": "Set", "send": [
            {"Delay": "0", "RequestName": "WriteLimit"}, {"Delay": "0", "RequestName": "RoutineReset"}]}]}}}"#,
    )
    .unwrap();
    let button = &layout.screens["Main"].buttons[0];
    let inputs = |limit: &str| {
        BTreeMap::from([
            ("Limit".to_owned(), limit.to_owned()),
            ("Unsent".to_owned(), "1".to_owned()),
        ])
    };
    assert!(session.press_button(button, &inputs("130")).is_err());
    session.expert = true;
    // The reset sends no inputs, so goes unlogged; the ECU doesn't answer it.
    assert!(session.press_button(button, &inputs("130")).is_err());
    // A write the ECU doesn't answer is logged all the same, as in ddt4all.
    assert!(session.press_button(button, &inputs("131")).is_err());
    let text = out.text();
    let logged: Vec<&str> = text.lines().filter(|l| !l.starts_with("	@ ")).collect();
    assert_eq!(
        logged,
        [
            "	Blocked writing parameter: ",
            "		{\"Limit\": \"130\"}",
            "	Writing parameter: ",
            "		{\"Limit\": \"130\"}",
            "	Writing parameter: ",
            "		{\"Limit\": \"131\"}",
        ]
    );
    assert_eq!(text.lines().filter(|l| l.starts_with("	@ ")).count(), 3);
}

#[test]
fn follows_more_dtc_until_all_reported_records_arrive() {
    let mut session = opened();
    let file = &mut session.ecu.as_mut().unwrap().file;
    let request = file
        .requests
        .iter_mut()
        .find(|r| r.sent_bytes == "1902FF")
        .unwrap();
    request.sent_bytes = "170000".into();
    request.inputs.insert(
        "MoreDTC".into(),
        crate::db::DataItem {
            first_byte: 3,
            ..Default::default()
        },
    );
    request.shift_bytes_count = 4;
    for item in request.outputs.values_mut() {
        item.first_byte -= 1;
    }
    session.adapter = Fake::default().answers(
        "745",
        &[
            ("10C0", "50C0"),
            ("170000", "570290121609"),
            ("1700FF", "570190131609"),
        ],
    );
    session.adapter.target = "745".into();
    assert_eq!(session.read_faults().unwrap().len(), 2);
    assert_eq!(session.adapter.log, ["10C0", "170000", "1700FF"]);
    session
        .adapter
        .replies
        .insert(("745".into(), "1700FF".into()), "570290121609".into());
    assert!(matches!(session.read_faults(), Err(Error::Undecodable)));
}

#[test]
fn history_requires_the_live_controller_definition_route_and_line() {
    let mut session = opened();
    let mut file = session.open_ecu().unwrap().file.clone();
    let found = session.discovered()[1].clone();
    let original = found.fault_history_key(&file, false).unwrap();
    assert_eq!(
        session.fault_history_key("26", Protocol::Can, &file),
        Some(original.clone())
    );
    assert_ne!(found.fault_history_key(&file, true).unwrap(), original);
    let mut changed = found.clone();
    changed.ident.version.push('1');
    assert_ne!(changed.fault_history_key(&file, false).unwrap(), original);
    changed = found.clone();
    changed.definition = Some(("other".into(), Match::Exact));
    assert_ne!(changed.fault_history_key(&file, false).unwrap(), original);
    changed = found.clone();
    changed.can_route.as_mut().unwrap().tx = "701".into();
    changed.apply_can_route(&mut file);
    assert_ne!(changed.fault_history_key(&file, false).unwrap(), original);
    found.apply_can_route(&mut file);
    file.data.get_mut("DTCDeviceIdentifier").unwrap().bits_count = 8;
    assert_ne!(found.fault_history_key(&file, false).unwrap(), original);
    session.forget_vehicle();
    session.discovered_mut().push(found);
    assert_eq!(session.fault_history_key("26", Protocol::Can, &file), None);
}

#[test]
fn truncated_fault_lists_keep_the_returned_records_without_certifying_absences() {
    for (reply, complete) in [
        ("5902FF90121609", true),
        ("5902FF901216099013", false),
        ("570190121609", true),
        ("570290121609", false),
    ] {
        let mut session = opened();
        let mut command = "1902FF";
        if reply.starts_with("57") {
            let file = &mut session.ecu.as_mut().unwrap().file;
            let request = file
                .requests
                .iter_mut()
                .find(|r| r.sent_bytes == command)
                .unwrap();
            command = "170000";
            request.sent_bytes = command.into();
            for output in request.outputs.values_mut() {
                output.first_byte -= 1;
            }
        }
        session
            .adapter
            .replies
            .insert(("745".into(), command.into()), reply.into());
        let list = session.read_fault_list().unwrap();
        assert_eq!(list.faults.len(), 1);
        assert_eq!(list.complete, complete, "{reply}");
    }
}

#[test]
fn reads_faults_in_the_after_sales_session() {
    let mut session = opened();
    let faults = session.read_faults().unwrap();
    assert_eq!(faults.len(), 1);
    assert_eq!(faults[0]["DTCDeviceIdentifier"], "Battery voltage");
    // Screens go back to their own session.
    session.read_screen(&Screen::default()).unwrap();
    assert_eq!(session.adapter.log[2..], ["10C0", "1902FF", "1003"]);
}

#[test]
fn reads_faults_in_the_default_session_if_refused_in_the_current_one() {
    // A UDS climate control unit: no after-sales session, faults only in default.
    let hvac = Fake::default().answers(
        "745",
        &[
            ("1003", "5003"),
            ("1001", "5001"),
            ("1003:1902FF", "7F197F"),
            ("1001:1902FF", "5902FF90121609"),
        ],
    );
    let mut session = Session::new(hvac);
    session
        .open(EcuFile::from_json(UCH.as_bytes()).unwrap())
        .unwrap();
    assert_eq!(session.read_faults().unwrap().len(), 1);
    assert_eq!(
        session.adapter.log[1..],
        ["1003", "10C0", "1902FF", "1001", "1902FF"]
    );
}

#[test]
fn definitions_cannot_disguise_programming_as_a_session_or_read() {
    let mut session = opened();
    session.expert = true;
    let sent = session.adapter.log.len();
    for bytes in [&[0x10, 2][..], &[0x10, 0x82], &[0x10, 0x85], &[0x36, 1]] {
        assert!(session.send(bytes).is_err());
        assert!(session.set_session(bytes).is_err());
    }
    assert!(session.set_session(&[0x14, 0xff]).is_err());
    assert_eq!(session.adapter.log.len(), sent);
    let mut file = EcuFile::from_json(UCH.as_bytes()).unwrap();
    file.requests.truncate(1);
    file.requests[0].inputs.clear();
    file.requests[0].name = "Start Diagnostic Session Extended".into();
    for bytes in ["1002", "1001", "10", "14FFFFFF", "3400"] {
        file.requests[0].sent_bytes = bytes.into();
        assert_eq!(
            diagnostic_sessions(&file).len(),
            if bytes == "1001" { 2 } else { 1 }
        );
    }
}

#[test]
fn clearing_faults_reports_a_refusal() {
    let mut session = opened();
    session.read_faults().unwrap();
    let sent = session.adapter.log.len();
    assert!(matches!(session.clear_faults(), Err(Error::Blocked(0x14))));
    assert_eq!(session.adapter.log.len(), sent);
    session.expert = true;
    assert!(matches!(session.clear_faults(), Err(Error::Refused(n)) if n.code == 0x22));
    assert_eq!(session.adapter.log.last().unwrap(), "14FFFFFF");
}

#[test]
fn replacement_requires_an_explicit_reopen_before_any_command() {
    let mut session = opened();
    session.expert = true;
    let other = Fake::default().answers("746", &[("1003", "5003")]);
    session.replace_adapter(other).unwrap();
    assert!(session.ecu().is_none());
    assert!(session.read_screen(&screen()).is_err());
    assert!(session.send_command(&[0x2e, 1, 0, 1]).is_err());
    assert!(session.adapter.log.is_empty());
}

#[test]
fn permits_only_short_iso8_reads_without_expert_mode() {
    let mut session = opened();
    assert!(session.send_command(&[0x33, 0x50]).is_err());
    let mut file = session.ecu().unwrap().clone();
    file.obd.protocol = Protocol::Iso8;
    session.adapter = Fake::default().answers("7A", &[("3350", "735001")]);
    file.obd.address = "7A".into();
    session.open(file).unwrap();
    assert_eq!(
        session.send_command(&[0x33, 0x50]).unwrap(),
        [0x73, 0x50, 1]
    );
    assert!(session.send_command(&[0x33, 0x50, 1]).is_err());
}

#[test]
fn sends_commands_typed_by_the_user() {
    let mut session = opened();
    assert_eq!(
        session.send_command(&[0x21, 0x01]).unwrap(),
        [0x61, 0x01, 0x50, 0x02]
    );
    // Writes need Write Mode, as on screens.
    let write = [0x2E, 0x01, 0x00, 0x82];
    assert!(matches!(
        session.send_command(&write),
        Err(Error::Blocked(0x2E))
    ));
    session.expert = true;
    assert_eq!(session.send_command(&write).unwrap(), [0x6E, 0x01, 0]);
    assert!(
        matches!(session.send_command(&[0x21, 0x03]), Err(Error::Refused(n)) if n.code == 0x12)
    );
    // A session start becomes the ECU's session: screens stay in it.
    assert_eq!(session.send_command(&[0x10, 0xC0]).unwrap(), [0x50, 0xC0]);
    session.read_screen(&screen()).unwrap();
    assert!(
        !session
            .adapter
            .log
            .iter()
            .skip(2)
            .any(|sent| sent == "1003")
    );
    // Even in Write Mode, nothing that reprograms the ECU goes out.
    let sent = session.adapter.log.len();
    for request in [
        &[0x10, 0x02][..],
        &[0x10, 0x85],
        &[0x34, 0x00, 0x44],
        &[0x36, 0x01],
    ] {
        assert!(matches!(
            session.send_command(request),
            Err(Error::Unsupported(_))
        ));
    }
    assert_eq!(session.adapter.log.len(), sent);
}

#[test]
fn changing_can_line_discards_the_ecu_and_generation_even_when_setup_fails() {
    for fail in [true, false] {
        let mut session = opened();
        let generation = session.generation();
        session.adapter.fail_setup = fail;
        assert_eq!(session.select_can_line(true).is_err(), fail);
        assert_ne!(session.generation(), generation);
        assert!(session.ecu().is_none());
        assert!(session.read_screen(&screen()).is_err());
        assert_eq!(session.adapter.log.last().unwrap(), "second true");
    }
}

#[test]
fn reconnects_the_open_ecu_after_working_on_the_adapter() {
    let mut session = opened();
    session
        .run_on_adapter(|adapter| adapter.connect_can("7A", "7E0", "7E8", None))
        .unwrap();
    session.read_screen(&screen()).unwrap();
    let log = &session.adapter.log;
    let macro_at = log.iter().position(|l| l.starts_with("can 7E0")).unwrap();
    assert!(log[macro_at + 1].starts_with("can 745 "), "{log:?}");
    assert_eq!(log[macro_at + 2], "1003", "the session is entered again");
}

#[test]
fn lends_the_adapter_over_and_over_without_reconnecting_the_open_ecu() {
    let mut session = opened();
    session.adapter.log.clear();
    for _ in 0..2 {
        session
            .run_on_adapter(|adapter| adapter.connect_can("7E0", "7E0", "7E8", None))
            .unwrap();
    }
    assert!(
        session.adapter.log.iter().all(|l| l.starts_with("can 7E0")),
        "{:?}",
        session.adapter.log
    );
    session.send_command(&[0x10, 0x03]).unwrap();
    assert!(session.adapter.log[2].starts_with("can 745 "));
    assert_eq!(session.adapter.log[3], "1003");
}

#[test]
fn restores_even_an_empty_target_after_a_diagnostic_job() {
    for opened_first in [true, false] {
        for success in [true, false] {
            let mut session = opened();
            if !opened_first {
                session.ecu = None;
            }
            let other = UCH.replace("745", "746");
            let result = session.aside(|session| {
                session
                    .open(EcuFile::from_json(other.as_bytes()).unwrap())
                    .unwrap();
                if success { Ok(()) } else { Err(()) }
            });
            assert_eq!(result.is_ok(), success);
            assert_eq!(
                session.ecu().map(|f| f.obd.send_id.as_str()),
                opened_first.then_some("745")
            );
        }
    }
}
#[test]
fn puts_back_the_open_ecu_after_working_on_others() {
    let mut session = opened();
    session.aside(|session| {
        assert!(session.read_faults().is_err(), "no ECU is open meanwhile");
        session
            .adapter
            .connect_can("7E0", "7E0", "7E8", None)
            .unwrap();
    });
    session.adapter.log.clear();
    session.read_screen(&screen()).unwrap();
    let log = &session.adapter.log;
    assert!(log[0].starts_with("can 745 "), "{log:?}");
    assert_eq!(log[1], "1003", "the session is entered again");
}

#[test]
fn starts_the_session_again_after_the_ignition_was_off() {
    let mut session = opened();
    let awake = std::mem::take(&mut session.adapter.replies);
    assert!(session.tester_present().is_err());
    session.adapter.replies = awake;
    session.adapter.log.clear();
    session.send_command(&[0x21, 0x01]).unwrap();
    session.send_command(&[0x21, 0x01]).unwrap();
    assert_eq!(session.adapter.log, ["1003", "2101", "2101"]);
}

#[test]
fn leaves_a_refused_session_unknown_without_repeating_it_on_reads() {
    let mut session = opened();
    session
        .adapter
        .replies
        .insert(("745".into(), "10C0".into()), "7F1012".into());
    session.set_session(&[0x10, 0xc0]).unwrap();
    assert!(matches!(
        session.open_ecu().unwrap().state,
        SessionState::Unconfirmed(_)
    ));
    session.send_command(&[0x21, 1]).unwrap();
    assert_eq!(&session.adapter.log[2..], ["10C0", "2101"]);
}

#[test]
fn a_lost_bus_stops_keep_alives_and_retires_the_open_vehicle() {
    let mut session = opened();
    let generation = session.generation();
    session.send_command(&[0x21, 1]).unwrap();
    assert!(!session.connection.reads.is_empty());
    session.adapter.bus_error = true;
    for _ in 0..2 {
        assert!(matches!(session.tester_present(), Err(Error::Adapter(_))));
    }
    session.adapter.bus_error = false;
    session.tester_present().unwrap();
    session.adapter.bus_error = true;
    for _ in 0..2 {
        assert!(matches!(session.tester_present(), Err(Error::Adapter(_))));
    }
    assert!(matches!(
        session.tester_present(),
        Err(Error::CommunicationLost)
    ));
    let requests = session.adapter.log.len();
    assert!(matches!(session.tester_present(), Err(Error::NoEcuOpen)));
    assert_eq!(session.adapter.log.len(), requests);
    assert!(session.discovered().is_empty());
    assert!(session.connection.reads.is_empty());
    assert_ne!(session.generation(), generation);
}

#[test]
fn a_silent_tester_present_only_signals_loss_after_it_has_answered() {
    let mut session = opened();
    let awake = std::mem::take(&mut session.adapter.replies);
    for _ in 0..4 {
        assert!(matches!(session.tester_present(), Err(Error::Adapter(_))));
    }
    session.adapter.replies = awake;
    session.tester_present().unwrap();
    session.adapter.replies.clear();
    for _ in 0..2 {
        assert!(matches!(session.tester_present(), Err(Error::Adapter(_))));
    }
    assert!(matches!(
        session.tester_present(),
        Err(Error::CommunicationLost)
    ));
}

#[test]
fn keeps_the_session_alive() {
    let mut session = opened();
    session.tester_present().unwrap();
    assert_eq!(session.adapter.log.last().unwrap(), "3E00");
}

#[test]
fn falls_back_to_the_standard_tester_present() {
    // The definition sends 3E 01, which this UDS ECM refuses.
    let ecm = Fake::default().answers(
        "745",
        &[("1003", "5003"), ("3E01", "7F3E12"), ("3E00", "7E00")],
    );
    let mut session = Session::new(ecm);
    let file = UCH.replace(r#""sentbytes": "3E00""#, r#""sentbytes": "3E01""#);
    session
        .open(EcuFile::from_json(file.as_bytes()).unwrap())
        .unwrap();
    session.tester_present().unwrap();
    session.tester_present().unwrap();
    assert_eq!(session.adapter.log[2..], ["3E01", "3E00", "3E00"]);
}

#[test]
fn iso9141_ecus_have_no_session() {
    let iso = UCH.replace(r#""protocol": "CAN""#, r#""protocol": "ISO8""#);
    let mut session = Session::new(Fake::default());
    session
        .open(EcuFile::from_json(iso.as_bytes()).unwrap())
        .unwrap();
    assert_eq!(session.adapter.log, ["kline 26 Iso9141"]);
}

#[test]
fn found_ecus_read_back_as_saved() {
    let found = Found {
        can_route: None,
        address: "7A".into(),
        bus: Protocol::Kwp2000,
        ident: AutoIdent {
            supplier_code: "SGM".into(),
            ..AutoIdent::default()
        },
        definition: Some((
            "INJ.json".into(),
            Match::Tested {
                answered: 9,
                reads: 10,
            },
        )),
    };
    let saved = serde_json::to_string(&found).unwrap();
    assert_eq!(serde_json::from_str::<Found>(&saved).unwrap(), found);
}

#[test]
fn needs_an_open_ecu() {
    let mut session = Session::new(Fake::default());
    assert!(matches!(session.read_faults(), Err(Error::NoEcuOpen)));
}
