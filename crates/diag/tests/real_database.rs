//! Checks diagally against a real ECU database, which is not in the repository:
//!
//!     DIAGALLY_ECU_ZIP=path/to/ecu.zip cargo test --release -- --ignored

use diag::db::Database;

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
fn loads_every_definition_and_layout() {
    let mut db = database();
    let hrefs: Vec<String> = db.ecus.keys().cloned().collect();
    let mut failures = Vec::new();
    for href in &hrefs {
        if let Err(e) = db.ecu_file(href) {
            failures.push(e.to_string());
        }
        if let Err(e) = db.layout(href) {
            failures.push(e.to_string());
        }
    }
    assert_none_failed("ECU files", hrefs.len(), &failures);
}
