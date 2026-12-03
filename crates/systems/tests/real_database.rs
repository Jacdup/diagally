//! Runs the built-in systems on a simulated car from a real ECU database, which
//! is not in the repository:
//!
//!     DIAGALLY_ECU_ZIP=path/to/ecu.zip cargo test -p systems --release -- --ignored --nocapture

use diag::db::Database;
use diag::session::Session;
use diag::sim::Simulator;
use systems::{Part, State, System, evaluate, read, roles};

#[test]
#[ignore = "needs DIAGALLY_ECU_ZIP"]
fn checks_a_simulated_car() {
    let path = std::env::var("DIAGALLY_ECU_ZIP").expect("set DIAGALLY_ECU_ZIP to an ecu.zip");
    let mut db = Database::open(&path).expect("database opens");
    let mut session = Session::new(Simulator::new(
        Database::open(&path).expect("database opens"),
    ));
    let found = session.scan(&db, Some("X84"), |_, _, _| {}).expect("scans");
    let defined: Vec<_> = found
        .iter()
        .filter_map(|ecu| {
            let href = ecu.definition.as_ref()?.0.clone();
            let entry = &db.ecus[&href];
            Some((
                ecu.address.clone(),
                format!("{} {}", entry.group, entry.name),
                href,
            ))
        })
        .collect();
    let named: Vec<(&str, &str)> = defined
        .iter()
        .map(|(a, n, _)| (a.as_str(), n.as_str()))
        .collect();
    for system in System::built_in() {
        let taken = roles(&system, &named);
        let mut readings = vec![None; defined.len()];
        // The first pass reads everything; the second only what the checks test.
        for _ in 0..2 {
            for ((_, name, href), (role, reading)) in
                defined.iter().zip(taken.iter().zip(&mut readings))
            {
                let part = Part {
                    ecu: name.clone(),
                    role: *role,
                    approximate: false,
                };
                let file = db.ecu_file(href).expect("definition reads");
                *reading =
                    Some(read(&mut session, file, &system, part, reading.take()).expect("reads"));
            }
        }
        let readings: Vec<_> = readings.into_iter().flatten().collect();
        let report = evaluate(&system, &readings);
        eprintln!("{}: {:?}", system.name, report.verdict);
        for (check, outcome) in system.checks.iter().zip(&report.checks) {
            eprintln!("  {:?} {} {:?}", outcome.state, check.title, outcome.values);
        }
        for reading in readings.iter().filter(|r| r.role.is_some()) {
            eprintln!(
                "  {}: {} values, {} of {} answered",
                reading.ecu,
                reading.values.len(),
                reading.answered,
                reading.asked
            );
        }
        eprintln!(
            "  findings: {:#?}\n  notes: {:?}",
            report.findings, report.notes
        );
        assert!(
            report.checks.iter().any(|o| o.state != State::Unavailable),
            "some checkpoint reads on a real car's definitions"
        );
    }
}
