//! Checks diagally against a real ECU database, which is not in the repository:
//!
//!     python -I tools/crosscheck_ddt4all.py <ddt4all> path/to/ecu.zip target/crosscheck.jsonl
//!     DIAGALLY_ECU_ZIP=path/to/ecu.zip DIAGALLY_CROSSCHECK=target/crosscheck.jsonl \
//!         cargo test --release -- --ignored
//!
//! and against DDT2000's XML data archive:
//!
//!     python -I tools/xml_crosscheck.py <ddt4all> path/to/DDT2000data.zip target/xml.jsonl
//!     DIAGALLY_DDT2000_ZIP=path/to/DDT2000data.zip DIAGALLY_XML_CROSSCHECK=target/xml.jsonl \
//!         cargo test --release -- --ignored ddt2000

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

use std::io::Read;
use std::time::Instant;

use diag::db::{Database, EcuFile, Match, xml};
use diag::hex;
use diag::session::{Session, Stage};
use diag::sim::Simulator;
use serde::Deserialize;
use serde_json::Value;

fn database() -> Database {
    let path = std::env::var("DIAGALLY_ECU_ZIP").expect("set DIAGALLY_ECU_ZIP to an ecu.zip");
    Database::open(path).expect("database opens")
}

fn ddt2000() -> Database {
    let path = std::env::var("DIAGALLY_DDT2000_ZIP").expect("set DIAGALLY_DDT2000_ZIP");
    Database::open(path).expect("DDT2000 archive opens")
}

#[test]
#[ignore = "needs DIAGALLY_DDT2000_ZIP"]
fn ddt2000_loads_every_definition_and_layout() {
    let started = Instant::now();
    let mut db = ddt2000();
    println!(
        "indexed {} ECU files in {:?}",
        db.ecus.len(),
        started.elapsed()
    );
    assert!(db.ecus.len() > 1000, "the archive's ECU files are indexed");
    let hrefs: Vec<String> = db.ecus.keys().cloned().collect();
    let (mut failures, mut screens) = (Vec::new(), 0);
    for href in &hrefs {
        match db
            .ecu_file(href)
            .and_then(|file| Ok((file, db.layout(href)?)))
        {
            Ok((file, layout)) => {
                screens += layout.map_or(0, |l| l.screens.len());
                if let Some(read) = file.fault_read_request() {
                    let _ = file.build_request(read, &[]);
                }
            }
            Err(e) => failures.push(format!("{href}: {e}")),
        }
    }
    println!(
        "{} definitions, {screens} screens, in {:?}",
        hrefs.len(),
        started.elapsed()
    );
    assert_none_failed("DDT2000 files", hrefs.len(), &failures);
}

/// The first place two JSON values differ, as a path.
fn difference(path: &str, ours: &Value, theirs: &Value) -> Option<String> {
    match (ours, theirs) {
        (Value::Object(a), Value::Object(b)) => {
            a.keys()
                .chain(b.keys())
                .find_map(|key| match (a.get(key), b.get(key)) {
                    (Some(x), Some(y)) => difference(&format!("{path}.{key}"), x, y),
                    (x, y) => Some(format!("{path}.{key}: {x:?} vs ddt4all {y:?}")),
                })
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => a
            .iter()
            .zip(b)
            .enumerate()
            .find_map(|(i, (x, y))| difference(&format!("{path}[{i}]"), x, y)),
        _ => (ours != theirs).then(|| format!("{path}: {ours} vs ddt4all {theirs}")),
    }
}

#[test]
#[ignore = "needs DIAGALLY_DDT2000_ZIP and DIAGALLY_XML_CROSSCHECK"]
fn ddt2000_converts_like_ddt4all() {
    let archive = std::env::var("DIAGALLY_DDT2000_ZIP").expect("set DIAGALLY_DDT2000_ZIP");
    let cases = std::env::var("DIAGALLY_XML_CROSSCHECK").expect("set DIAGALLY_XML_CROSSCHECK");
    let mut zip = zip::ZipArchive::new(std::fs::File::open(archive).unwrap()).unwrap();
    let db = ddt2000();
    let (mut compared, mut failures) = (0, Vec::new());
    for line in std::fs::read_to_string(cases).unwrap().lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let file = case["file"].as_str().unwrap();
        if case.get("error").is_some() {
            continue;
        }
        let mut bytes = Vec::new();
        zip.by_name(&format!("ecus/{file}"))
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        let text = xml::decode(&bytes);
        let ecu = xml::ecu(&text).unwrap();
        let layout = xml::layout(&text).unwrap().unwrap_or(Value::Null);
        let entry = xml::entry(&xml::header(&bytes).expect("a header")).unwrap();
        let checks = [
            ("ecu", &ecu, &case["ecu"]),
            ("layout", &layout, &case["layout"]),
            ("index", &entry, &case["idents"]),
        ];
        for (what, ours, theirs) in checks {
            if let Some(difference) = difference(what, ours, theirs) {
                failures.push(format!("{file}: {difference}"));
            }
        }
        if !db.ecus.contains_key(file) {
            failures.push(format!("{file}: not indexed"));
        }
        compared += 1;
    }
    println!("compared {compared} files with ddt4all's conversion");
    assert!(compared > 0, "the cross-check file has cases");
    assert_none_failed("conversions", compared, &failures);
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

fn has_screens(db: &mut Database, href: &str) -> bool {
    let layout = db.layout(href).expect("layout loads");
    layout.is_some_and(|layout| layout.has_screens())
}

/// Every vehicle, scanned in demo mode: each ECU found is identified as a
/// definition at its own address, and opens with screens unless none of the
/// definitions there that the scan identifies as themselves has any.
#[test]
#[ignore = "needs DIAGALLY_ECU_ZIP"]
fn simulated_ecus_open_with_screens() {
    let mut db = database();
    let projects: BTreeSet<String> = db
        .ecus
        .values()
        .flat_map(|ecu| ecu.projects.iter().map(|project| project.to_uppercase()))
        .collect();
    let mut session = Session::new(Simulator::new(database()));
    let (mut total, mut screenless, mut failures) = (0, 0, Vec::new());
    for project in &projects {
        let found = session
            .scan(&db, Some(project), |_, _, _| {})
            .expect("scans");
        for ecu in found {
            total += 1;
            let at = format!("{project} {:?} {}", ecu.bus, ecu.address);
            let Some((href, _)) = ecu.definition else {
                failures.push(format!("{at}: unidentified"));
                continue;
            };
            if !db.ecus[&href].address.eq_ignore_ascii_case(&ecu.address) {
                failures.push(format!("{at}: identified as {href}, at another address"));
                continue;
            }
            if has_screens(&mut db, &href) {
                continue;
            }
            screenless += 1;
            let here: Vec<String> = db
                .ecus
                .iter()
                .filter(|(href, entry)| {
                    entry.address == ecu.address
                        && entry.protocol == ecu.bus
                        && entry.autoidents.first().is_some_and(|ident| {
                            db.identify(ecu.bus, &ecu.address, ident)
                                .is_some_and(|(found, _)| found == href.as_str())
                        })
                })
                .map(|(href, _)| href.clone())
                .collect();
            if let Some(better) = here.iter().find(|other| has_screens(&mut db, other)) {
                failures.push(format!("{at}: {href} has no screens, {better} has"));
            }
        }
    }
    eprintln!(
        "{total} ECUs found in {} vehicles, {screenless} without screens",
        projects.len()
    );
    assert_none_failed("simulated ECUs", total, &failures);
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
