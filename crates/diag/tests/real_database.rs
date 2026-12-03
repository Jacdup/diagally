//! Checks diagally against a real ECU database, which is not in the repository:
//!
//!     python -I tools/crosscheck_ddt4all.py <ddt4all> path/to/ecu.zip target/crosscheck.jsonl
//!     DIAGALLY_ECU_ZIP=path/to/ecu.zip DIAGALLY_CROSSCHECK=target/crosscheck.jsonl \
//!         cargo test --release -- --ignored

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use diag::db::{Database, EcuFile, Match};
use diag::hex;
use diag::session::{Session, Stage};
use diag::sim::Simulator;
use serde::Deserialize;
use serde_json::Value;

fn database() -> Database {
    let path = std::env::var("DIAGALLY_ECU_ZIP").expect("set DIAGALLY_ECU_ZIP to an ecu.zip");
    Database::open(path).expect("database opens")
}

fn assert_none_failed(what: &str, total: usize, failures: &[String]) {
    let shown = &failures[..failures.len().min(50)];
    assert!(
        failures.is_empty(),
        "{} of {total} {what} failed, first {}:\n{}",
        failures.len(),
        shown.len(),
        shown.join("\n")
    );
}

#[test]
#[ignore = "needs DIAGALLY_ECU_ZIP"]
fn simulator_identifies_a_vehicle() {
    let mut session = Session::new(Simulator::new(database()));
    let found = session
        .scan(&database(), Some("X84"), |_, _, _| {})
        .expect("scans");
    let identified = found.iter().filter(|ecu| ecu.definition.is_some()).count();
    eprintln!(
        "simulated X84: {} ECUs answered, {identified} identified",
        found.len()
    );
    for ecu in found.iter().filter(|ecu| ecu.definition.is_none()) {
        eprintln!(
            "unidentified: {} {:?} {:?}",
            ecu.address, ecu.bus, ecu.ident
        );
    }
    assert!(!found.is_empty());
    assert_eq!(
        identified,
        found.len(),
        "every simulated ECU matches a definition"
    );
}

#[test]
#[ignore = "needs DIAGALLY_ECU_ZIP"]
fn simulator_finds_closest_definitions() {
    let mut db = database();
    let mut session = Session::new(Simulator::new(database()));
    let mut found = session.scan(&db, Some("X84"), |_, _, _| {}).expect("scans");
    // As if nothing were identified: candidates are tried in database order.
    for ecu in &mut found {
        ecu.definition = None;
        ecu.ident = Default::default();
    }
    let start = std::time::Instant::now();
    let (mut definitions, mut commands) = (0, 0);
    let cancel = AtomicBool::new(false);
    session
        .find_closest(
            &mut db,
            &mut found,
            Some("X84"),
            &cancel,
            |stage, _, total| match stage {
                Stage::Reading => definitions = total,
                Stage::Testing => commands = total,
            },
        )
        .expect("searches");
    eprintln!(
        "{} ECUs: {definitions} definitions, {commands} distinct commands, in {:?}",
        found.len(),
        start.elapsed()
    );
    for ecu in &found {
        eprintln!("{} {:?}: {:?}", ecu.address, ecu.bus, ecu.definition);
        assert!(
            matches!(ecu.definition, Some((_, Match::Tested { .. }))),
            "every simulated ECU answers some definition"
        );
    }
}

/// One line of tools/crosscheck_ddt4all.py output.
#[derive(Deserialize)]
struct Decoded {
    href: String,
    requests: BTreeMap<String, DecodedRequest>,
}

#[derive(Deserialize)]
struct DecodedRequest {
    reply: String,
    /// A display value, null, or {"error": ...} where ddt4all crashed.
    values: BTreeMap<String, Value>,
}

#[test]
#[ignore = "needs DIAGALLY_ECU_ZIP and DIAGALLY_CROSSCHECK"]
fn decodes_sample_replies_like_ddt4all() {
    let path = std::env::var("DIAGALLY_CROSSCHECK").expect("set DIAGALLY_CROSSCHECK");
    let lines = std::fs::read_to_string(path).expect("crosscheck file reads");
    let mut db = database();
    let (mut compared, mut ddt4all_crashed) = (0, 0);
    let mut failures = Vec::new();
    let mut loaded: Option<(String, EcuFile)> = None;
    for line in lines.lines() {
        let decoded: Decoded = serde_json::from_str(line).expect("crosscheck line parses");
        // Lines for the same ECU come together.
        if loaded
            .as_ref()
            .is_none_or(|(href, _)| *href != decoded.href)
        {
            let ecu = db.ecu_file(&decoded.href).expect("ECU file loads");
            loaded = Some((decoded.href.clone(), ecu));
        }
        let (_, ecu) = loaded.as_ref().expect("just loaded");
        for (name, expected) in &decoded.requests {
            let Some(request) = ecu.request(name) else {
                failures.push(format!("{}: no request {name:?}", decoded.href));
                continue;
            };
            let reply = hex::parse(&expected.reply).unwrap_or_default();
            let got = ecu.decode_response(request, &reply);
            for (item, want) in &expected.values {
                if want.is_object() {
                    ddt4all_crashed += 1;
                    continue;
                }
                compared += 1;
                let got = got.get(item).cloned().flatten();
                if got.as_deref() != want.as_str() {
                    failures.push(format!(
                        "{} / {name} / {item}: reply {}, got {got:?}, ddt4all {want}",
                        decoded.href, expected.reply
                    ));
                }
            }
        }
    }
    eprintln!("compared {compared} values; skipped {ddt4all_crashed} that crash ddt4all");
    assert_none_failed("values", compared, &failures);
}

#[test]
#[ignore = "needs DIAGALLY_ECU_ZIP"]
fn loads_every_definition_and_layout() {
    let mut db = database();
    let hrefs: Vec<String> = db.ecus.keys().cloned().collect();
    let mut failures = Vec::new();
    for href in &hrefs {
        match db.ecu_file(href) {
            Ok(ecu) => {
                if let Err(e) = ecu.fault_clear_request() {
                    failures.push(format!("{href}: {e}"));
                }
                if let Some(read) = ecu.fault_read_request() {
                    let reply = hex::parse(&read.reply_bytes).unwrap_or_default();
                    ecu.decode_faults(read, &reply);
                }
            }
            Err(e) => failures.push(e.to_string()),
        }
        if let Err(e) = db.layout(href) {
            failures.push(e.to_string());
        }
    }
    assert_none_failed("ECU files", hrefs.len(), &failures);
}
