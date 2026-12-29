//! Runs the built-in systems on a simulated car from a real ECU database, which
//! is not in the repository:
//!
//!     DIAGALLY_ECU_ZIP=path/to/ecu.zip cargo test -p systems --release -- --ignored --nocapture

use diag::db::{Database, Match};
use diag::session::{self, Adapter, Found, Session};
use diag::sim::Simulator;
use systems::{Part, Reading, Report, State, System, evaluate, participants, read};

fn database() -> Database {
    let path = std::env::var("DIAGALLY_ECU_ZIP").expect("set DIAGALLY_ECU_ZIP to an ecu.zip");
    Database::open(path).expect("database opens")
}

/// Run live checks twice, or make a single inspection pass.
fn check<A: Adapter>(
    session: &mut Session<A>,
    db: &mut Database,
    system: &System,
    found: &[Found],
) -> (Report, Vec<Reading>) {
    let taking: Vec<_> = participants(system, &db.ecus, found)
        .into_iter()
        .map(|p| (p.href.to_owned(), p.role, p.approximate))
        .collect();
    let mut readings = vec![None; taking.len()];
    let passes = if system.inspection { 1 } else { 2 };
    for _ in 0..passes {
        for ((href, role, approximate), reading) in taking.iter().zip(&mut readings) {
            let part = Part {
                ecu: db.ecus[href].name.clone(),
                role: *role,
                approximate: *approximate,
            };
            let file = db.ecu_file(href).expect("definition reads");
            *reading = Some(read(session, file, system, part, reading.take()).expect("reads"));
        }
    }
    let readings: Vec<Reading> = readings.into_iter().flatten().collect();
    (evaluate(system, &readings), readings)
}

fn show(system: &System, report: &Report, readings: &[Reading]) {
    eprintln!("{}: {:?}", system.name, report.verdict);
    for (check, outcome) in system.checks.iter().zip(&report.checks) {
        eprintln!("  {:?} {} {:?}", outcome.state, check.title, outcome.values);
    }
    for reading in readings.iter().filter(|r| r.role.is_some()) {
        eprintln!(
            "  {:?}: {}, {} values, {} of {} answered",
            reading.role,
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
}

#[test]
#[ignore = "needs DIAGALLY_ECU_ZIP"]
fn checks_a_simulated_car() {
    let mut db = database();
    let mut session = Session::new(Simulator::new(database()));
    let found = session.scan(&db, Some("X84"), |_, _, _| {}).expect("scans");
    for system in System::built_in() {
        let (report, readings) = check(&mut session, &mut db, &system, &found);
        if system.inspection {
            assert!(
                readings
                    .iter()
                    .any(|r| r.inspection.is_some() && (r.faults.is_some() || r.answered > 0))
            );
            continue;
        }
        show(&system, &report, &readings);
        assert!(
            report.checks.iter().any(|o| o.state != State::Unavailable),
            "some checkpoint reads on a real car's definitions"
        );
    }
}

/// An ECU the scan didn't identify, its definition picked by hand from the
/// likeliest the chooser lists for it, takes its part like an identified one.
#[test]
#[ignore = "needs DIAGALLY_ECU_ZIP"]
fn checks_ecus_picked_by_hand() {
    let mut db = database();
    let mut session = Session::new(Simulator::new(database()));
    let mut found = session.scan(&db, Some("X84"), |_, _, _| {}).expect("scans");
    let system = System::built_in()
        .into_iter()
        .find(|s| !s.inspection)
        .unwrap();
    let owner = system
        .ecus
        .iter()
        .find(|role| role.owner)
        .expect("a role owns it");
    let at = found
        .iter()
        .position(|ecu| owner.addresses.contains(&ecu.address))
        .expect("the scan finds the owning ECU");
    // Unidentified: no definition, and nothing the chooser can rank by identity.
    found[at].definition = None;
    found[at].ident = Default::default();
    let picked = session::candidates(&db, &found[at], Some("X84"))
        .into_iter()
        .next()
        .expect("the chooser lists definitions for it");
    found[at].definition = Some((picked.clone(), Match::Chosen));

    let (report, readings) = check(&mut session, &mut db, &system, &found);
    eprintln!("picked by hand: {picked}");
    show(&system, &report, &readings);
    let reading = readings
        .iter()
        .find(|r| r.role.as_ref() == Some(&owner.role))
        .expect("the ECU picked by hand takes its role");
    assert_eq!(reading.ecu, db.ecus[&picked].name);
    assert!(
        reading.answered > 0 && !reading.values.is_empty(),
        "{reading:?}"
    );
    assert!(report.checks.iter().any(|o| o.state != State::Unavailable));
}
