//! Turning readings into checkpoints, findings and one verdict. Port of ddt4all's
//! `chain.evaluate_chain`, `vin_findings`, `dtc_findings` and `build_verdict`.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use diag::db::Fault;
use serde::Serialize;

use crate::read::{checked, resolve};
use crate::{Check, Reading, System, values};

/// Fault flags named in one finding before the rest are counted.
const FLAGS_SHOWN: usize = 6;

/// How a checkpoint came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Ok,
    Fail,
    /// None of its values is in the car's ECU definitions, or none answered.
    Unavailable,
    /// A test condition isn't met yet, so this can't be told.
    Waiting,
    /// An earlier checkpoint failed.
    NotReached,
}

/// One checkpoint's result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outcome {
    pub state: State,
    /// The values tested, e.g. "OH_ACCompRequest = Requested".
    pub values: Vec<String>,
    /// The ECUs they came from.
    pub ecus: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// An independent checkpoint failed.
    Check,
    /// An ECU carries another car's VIN.
    Vin,
    /// A fault about communication between ECUs.
    Network,
    /// A fault about an ECU's configuration.
    Config,
    Fault,
    /// An ECU's own fault flag is set.
    Indicator,
    /// An ECU's definition doesn't fit it.
    Database,
}

/// A problem found besides the checkpoints.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    /// 3 for a problem that can stop the system, down to 1 for a side note.
    pub severity: u8,
    pub ecu: String,
    pub text: String,
    /// What to do about it; may be empty.
    pub action: String,
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Fault,
    Ok,
    Waiting,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Verdict {
    pub level: Level,
    pub headline: String,
    pub explanation: String,
    /// What to do; may be empty.
    pub action: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    /// One per check of the system, in its order.
    pub checks: Vec<Outcome>,
    pub verdict: Verdict,
    /// Most severe first.
    pub findings: Vec<Finding>,
    /// What the check had to do without: roles no ECU took, what ECUs didn't answer.
    pub notes: Vec<String>,
}

/// Evaluates `system`'s checks on what was read from the car's ECUs.
pub fn evaluate(system: &System, readings: &[Reading]) -> Report {
    let of_role = |role: &str| readings.iter().find(|r| r.role.as_deref() == Some(role));
    let (checks, ready) = outcomes(system, of_role);
    let mut findings = findings(system, readings);
    let verdict = verdict(system, &checks, ready, &mut findings, of_role);
    let missing = system
        .ecus
        .iter()
        .filter(|role| of_role(&role.role).is_none())
        .map(|role| format!("{} not found: its checkpoints are skipped.", role.name));
    let problems = readings.iter().flat_map(|r| {
        r.problems
            .iter()
            .map(move |problem| format!("{}: {problem}.", r.ecu))
    });
    Report {
        checks,
        verdict,
        findings,
        notes: missing.chain(problems).collect(),
    }
}

/// Each check's outcome, and whether the test conditions hold. A failure stops
/// the checks after it, except independent ones; until the test conditions hold,
/// failures only wait.
fn outcomes<'a>(
    system: &System,
    of_role: impl Fn(&str) -> Option<&'a Reading>,
) -> (Vec<Outcome>, bool) {
    let (mut outcomes, mut ready, mut failed) = (Vec::new(), true, false);
    for check in &system.checks {
        let mut outcome = outcome(check, &of_role);
        if check.precondition {
            if outcome.state == State::Fail {
                outcome.state = State::Waiting;
                ready = false;
            }
        } else if failed && !check.independent && outcome.state != State::Unavailable {
            outcome.state = State::NotReached;
        } else if outcome.state == State::Fail && !check.independent {
            failed = true;
        }
        outcomes.push(outcome);
    }
    if !ready {
        for (check, outcome) in system.checks.iter().zip(&mut outcomes) {
            let follows = !check.precondition && !check.independent;
            if follows && matches!(outcome.state, State::Fail | State::NotReached) {
                outcome.state = State::Waiting;
            }
        }
    }
    (outcomes, ready)
}

fn outcome<'a>(check: &Check, of_role: impl Fn(&str) -> Option<&'a Reading>) -> Outcome {
    let (mut values, mut ecus, mut verdicts) = (Vec::new(), Vec::new(), Vec::new());
    for expect in &check.expect {
        let found = expect.read.iter().find_map(|signal| {
            let reading = of_role(&signal.ecu)?;
            let name = resolve(&signal.names, reading.values.keys().map(String::as_str))?;
            Some((reading, name, reading.values[name].as_deref()))
        });
        let Some((reading, name, value)) = found else {
            continue;
        };
        if !ecus.contains(&reading.ecu) {
            ecus.push(reading.ecu.clone());
        }
        values.push(format!("{name} = {}", value.unwrap_or("no answer")));
        verdicts.extend(value.map(|value| expect.holds(value)));
    }
    let known: Vec<bool> = verdicts.into_iter().flatten().collect();
    let state = match () {
        _ if known.is_empty() => State::Unavailable,
        _ if known.iter().all(|&holds| holds) => State::Ok,
        _ => State::Fail,
    };
    Outcome {
        state,
        values,
        ecus,
    }
}

fn findings(system: &System, readings: &[Reading]) -> Vec<Finding> {
    let mut found = vin_findings(system, readings);
    for reading in readings {
        let role = system
            .ecus
            .iter()
            .find(|r| Some(&r.role) == reading.role.as_ref());
        let owner = role.is_some_and(|role| role.owner);
        for fault in reading.faults.iter().flatten() {
            found.extend(fault_finding(system, reading, fault, owner));
        }
        if let Some(role) = role.filter(|role| role.owner) {
            found.extend(flags_finding(system, reading, &role.role));
        }
        if role.is_some() {
            found.extend(database_findings(reading));
        }
    }
    found
}

/// ECUs whose VIN isn't the car's: the one of the role holding the car's VIN,
/// else the one most ECUs carry.
fn vin_findings(system: &System, readings: &[Reading]) -> Vec<Finding> {
    let vins: Vec<(&str, &str)> = readings
        .iter()
        .filter_map(|r| Some((r.ecu.as_str(), r.vin.as_deref()?)))
        .collect();
    if vins.len() < 2 {
        return Vec::new();
    }
    let held = system.ecus.iter().filter(|role| role.vin).find_map(|role| {
        readings
            .iter()
            .find(|r| r.role.as_ref() == Some(&role.role))?
            .vin
            .as_deref()
    });
    let car = match held {
        Some(vin) => vin,
        None => {
            let mut counts = BTreeMap::new();
            for (_, vin) in &vins {
                *counts.entry(*vin).or_insert(0) += 1;
            }
            match counts.into_iter().max_by_key(|&(_, count)| count) {
                Some((vin, count)) if count >= 2 => vin,
                _ => {
                    let all: Vec<String> = vins
                        .iter()
                        .map(|(ecu, vin)| format!("{ecu} {vin}"))
                        .collect();
                    return vec![Finding {
                        severity: 3,
                        ecu: vins
                            .iter()
                            .map(|(ecu, _)| *ecu)
                            .collect::<Vec<_>>()
                            .join(", "),
                        text: format!(
                            "the ECUs carry different VINs ({}): some come from other cars.",
                            all.join(", ")
                        ),
                        action: "Check which VIN is the car's, on its papers or windscreen.".into(),
                        kind: Kind::Vin,
                    }];
                }
            }
        }
    };
    vins.iter()
        .filter(|(_, vin)| *vin != car)
        .map(|(ecu, vin)| Finding {
            severity: 3,
            ecu: (*ecu).into(),
            text: format!("carries VIN {vin}, but the car is {car}: this ECU comes from another car."),
            action: "A used ECU usually needs this car's software and configuration, reprogrammed by VIN, \
                     not only the same hardware."
                .into(),
            kind: Kind::Vin,
        })
        .collect()
}

/// A stored fault, if it matters to the system. Faults neither failing now nor
/// confirmed are left out; those of ECUs without a role count only if they name
/// the system.
fn fault_finding(
    system: &System,
    reading: &Reading,
    fault: &Fault,
    owner: bool,
) -> Option<Finding> {
    let (description, active, confirmed) = describe(fault);
    if !(active || confirmed) {
        return None;
    }
    let taking_part = reading.role.is_some();
    let related = owner || system.related.covers(&description);
    let line = format!("{description}{}", if active { " (active)" } else { "" });
    let (severity, text, action, kind) = if values::about_network(&description) && taking_part {
        (
            if active { 3 } else { 2 },
            format!("communication fault: {line}"),
            "This ECU misses or rejects messages from another one: wiring, a missing ECU, or \
             software expecting other equipment.",
            Kind::Network,
        )
    } else if values::about_configuration(&description) && (taking_part || related) {
        (
            3,
            format!("configuration fault: {line}"),
            "The ECU's configuration doesn't match the car. Compare it with the right one for this VIN.",
            Kind::Config,
        )
    } else if related {
        (
            if active { 3 } else { 2 },
            format!("fault: {line}"),
            "Check the part the fault names.",
            Kind::Fault,
        )
    } else if active && taking_part {
        (1, format!("other active fault: {line}"), "", Kind::Fault)
    } else {
        return None;
    };
    Some(Finding {
        severity,
        ecu: reading.ecu.clone(),
        text,
        action: action.into(),
        kind,
    })
}

/// A fault's description, and whether it is failing now and confirmed. A fault
/// without status fields is taken as confirmed: the ECU kept it.
fn describe(fault: &Fault) -> (String, bool, bool) {
    let (mut parts, mut flags, mut has_status) = (Vec::<&str>::new(), Vec::new(), false);
    for (field, value) in fault {
        let field = field.to_lowercase();
        if matches!(
            field.as_str(),
            "ndtc" | "dtcstatusavailabilitymask" | "statusofdtc"
        ) {
            continue;
        }
        if field.starts_with("dtcstatus.") || field.starts_with("status") {
            has_status = true;
            if values::on(value) == Some(true) {
                flags.push(field.rsplit('.').next().unwrap_or_default().to_owned());
            }
        } else if !parts.contains(&value.as_str()) {
            parts.push(value);
        }
    }
    let flagged = |flag: &str| flags.iter().any(|f| f == flag);
    let active = flagged("testfailed") || flagged("testfailedthismonitoringcycle");
    let confirmed = !has_status || flagged("confirmeddtc");
    (parts.join(" / "), active, confirmed)
}

/// The owning ECU's own fault flags that are set, other than those the checks test.
fn flags_finding(system: &System, reading: &Reading, role: &str) -> Option<Finding> {
    let tested = checked(system, role, reading.values.keys().map(String::as_str));
    let set: Vec<String> = reading
        .values
        .iter()
        .filter(|(name, _)| !tested.contains(name.as_str()) && values::indicator(name))
        .filter_map(|(name, value)| {
            let value = value.as_deref()?;
            values::indicator_set(name, value).then(|| format!("{name} = {value}"))
        })
        .collect();
    if set.is_empty() {
        return None;
    }
    let more = set.len().saturating_sub(FLAGS_SHOWN);
    let shown = set[..set.len().min(FLAGS_SHOWN)].join("; ");
    Some(Finding {
        severity: 2,
        ecu: reading.ecu.clone(),
        text: match more {
            0 => format!("fault flags set: {shown}"),
            _ => format!("fault flags set: {shown} (and {more} more)"),
        },
        action: "These are the ECU's own fault flags: check the parts they name.".into(),
        kind: Kind::Indicator,
    })
}

/// Signs that an ECU's definition doesn't fit it.
fn database_findings(reading: &Reading) -> Vec<Finding> {
    let mut found = Vec::new();
    if reading.asked >= 3 && reading.answered * 2 < reading.asked {
        found.push(Finding {
            severity: 2,
            ecu: reading.ecu.clone(),
            text: format!(
                "answered only {} of {} requests: its definition may not fit its software.",
                reading.answered, reading.asked
            ),
            action:
                "Scan the car again, or find its closest match, so the right definition is used."
                    .into(),
            kind: Kind::Database,
        });
    }
    if reading.approximate {
        found.push(Finding {
            severity: 1,
            ecu: reading.ecu.clone(),
            text: "its software only approximately matches its definition.".into(),
            action: "Some values may be decoded wrongly.".into(),
            kind: Kind::Database,
        });
    }
    found
}

/// One verdict: the first failing checkpoint locates the fault. Independent
/// failures join the findings, which end up most severe first.
fn verdict<'a>(
    system: &System,
    checks: &[Outcome],
    ready: bool,
    findings: &mut Vec<Finding>,
    of_role: impl Fn(&str) -> Option<&'a Reading>,
) -> Verdict {
    findings.sort_by_key(|f| Reverse(f.severity));
    let results = || system.checks.iter().zip(checks);
    let independent = results()
        .filter(|(check, outcome)| check.independent && outcome.state == State::Fail)
        .map(|(check, outcome)| Finding {
            severity: 3,
            ecu: outcome.ecus.join(", "),
            text: check.fail.clone(),
            action: check.action.clone(),
            kind: Kind::Check,
        });
    findings.splice(0..0, independent.collect::<Vec<_>>());
    if !ready {
        let waiting: Vec<&str> = results()
            .filter(|(_, outcome)| outcome.state == State::Waiting)
            .map(|(check, _)| check.title.as_str())
            .collect();
        return Verdict {
            level: Level::Waiting,
            headline: "Waiting for the test conditions".into(),
            explanation: format!(
                "Not met yet: {}. {}",
                waiting.join(", "),
                system.instructions
            ),
            action: String::new(),
        };
    }
    let Some((check, _)) = results().find(|(c, o)| o.state == State::Fail && !c.independent) else {
        let any_passed = results().any(|(c, o)| !c.precondition && o.state == State::Ok);
        return match (any_passed, findings.first()) {
            (false, _) => Verdict {
                level: Level::Unknown,
                headline: "Not enough data".into(),
                explanation: "None of the checkpoints could be read from the car's ECUs.".into(),
                action: "Check that the scan found the ECUs taking part.".into(),
            },
            (true, Some(first)) => Verdict {
                level: Level::Fault,
                headline: "Checkpoints pass, other problems found".into(),
                explanation: "Every checkpoint that could be read passes. See the problems below."
                    .into(),
                action: first.action.clone(),
            },
            (true, None) => Verdict {
                level: Level::Ok,
                headline: "No fault found".into(),
                explanation: "Every checkpoint that could be read passes, and no fault is stored."
                    .into(),
                action: String::new(),
            },
        };
    };
    let (mut explanation, mut action) = (check.fail.clone(), check.action.clone());
    if let Some(receiver) = check.receiver.as_deref().and_then(&of_role) {
        let ecu = &receiver.ecu;
        let phrases: Vec<&str> = [
            (Kind::Vin, "carries another car's VIN"),
            (Kind::Network, "reports communication faults"),
            (Kind::Config, "reports configuration faults"),
        ]
        .into_iter()
        .filter(|(kind, _)| findings.iter().any(|f| &f.ecu == ecu && f.kind == *kind))
        .map(|(_, phrase)| phrase)
        .collect();
        if !phrases.is_empty() {
            explanation += &format!(
                " {ecu} also {}. Likely cause: its software or configuration doesn't match this car.",
                phrases.join(" and ")
            );
            action = format!(
                "Have {ecu} reprogrammed with the software for this car's VIN, then check again."
            );
        }
    }
    Verdict {
        level: Level::Fault,
        headline: format!("{}: failed", check.title),
        explanation,
        action,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks: a test condition, then a → b → c, and x on its own.
    const SYSTEM: &str = r#"{
        "name": "T", "instructions": "Start the engine.",
        "ecus": [
            {"role": "hvac", "name": "Climate unit", "owner": true},
            {"role": "engine", "name": "Engine ECU"},
            {"role": "body", "name": "Body ECU", "vin": true}],
        "related": {"words": ["blower"]},
        "checks": [
            {"title": "Engine running", "precondition": true, "fail": "", "action": "",
                "expect": [{"read": [{"ecu": "engine", "names": ["Engine speed"]}], "min": 400}]},
            {"title": "A", "fail": "A failed", "action": "",
                "expect": [{"read": [{"ecu": "hvac", "names": ["A"]}], "is": "on"}]},
            {"title": "B", "fail": "B failed", "action": "Look at B", "receiver": "engine",
                "expect": [{"read": [{"ecu": "engine", "names": ["B", "B2"]}], "is": "on"}]},
            {"title": "C", "fail": "C failed", "action": "",
                "expect": [{"read": [{"ecu": "engine", "names": ["C"]}], "is": "on"}]},
            {"title": "X", "independent": true, "fail": "X failed", "action": "Fix X",
                "expect": [{"read": [{"ecu": "hvac", "names": ["X"]}], "min": 2, "max": 30}]}]
    }"#;

    fn reading(ecu: &str, role: &str, values: &[(&str, &str)]) -> Reading {
        Reading {
            ecu: ecu.into(),
            role: Some(role.into()),
            values: values
                .iter()
                .map(|(k, v)| ((*k).into(), Some((*v).into())))
                .collect(),
            faults: Some(Vec::new()),
            ..Reading::default()
        }
    }

    fn car(hvac: &[(&str, &str)], engine: &[(&str, &str)]) -> Vec<Reading> {
        vec![
            reading("HVAC", "hvac", hvac),
            reading("ECM", "engine", engine),
            reading("BCM", "body", &[]),
        ]
    }

    fn states(report: &Report) -> Vec<State> {
        report.checks.iter().map(|o| o.state).collect()
    }

    #[test]
    fn the_first_failure_locates_the_fault() {
        let system = System::parse(SYSTEM).unwrap();
        let readings = car(
            &[("A", "Requested"), ("X", "0")],
            &[("Engine speed", "800"), ("B2", "No"), ("C", "Yes")],
        );
        let report = evaluate(&system, &readings);
        use State::*;
        assert_eq!(states(&report), [Ok, Ok, Fail, NotReached, Fail]);
        assert_eq!(report.checks[2].values, ["B2 = No"]);
        assert_eq!(report.verdict.level, Level::Fault);
        assert_eq!(report.verdict.headline, "B: failed");
        // The independent failure leads the findings.
        assert_eq!(report.findings[0].text, "X failed");
    }

    #[test]
    fn values_missing_from_the_car_are_not_failures() {
        let system = System::parse(SYSTEM).unwrap();
        let readings = car(&[("A", "on")], &[("Engine speed", "800")]);
        let report = evaluate(&system, &readings);
        use State::*;
        assert_eq!(
            states(&report),
            [Ok, Ok, Unavailable, Unavailable, Unavailable]
        );
        assert_eq!(report.verdict.level, Level::Ok);
        let silent = car(&[], &[]);
        assert_eq!(evaluate(&system, &silent).verdict.level, Level::Unknown);
    }

    #[test]
    fn waits_for_the_test_conditions() {
        let system = System::parse(SYSTEM).unwrap();
        let report = evaluate(&system, &car(&[("A", "off")], &[("Engine speed", "0")]));
        assert_eq!(report.checks[0].state, State::Waiting);
        assert_eq!(report.checks[1].state, State::Waiting);
        assert_eq!(report.verdict.level, Level::Waiting);
        assert!(report.verdict.explanation.contains("Engine running"));
    }

    #[test]
    fn the_receivers_problems_explain_its_failure() {
        let system = System::parse(SYSTEM).unwrap();
        let mut readings = car(&[("A", "on")], &[("Engine speed", "800"), ("B", "off")]);
        readings[0].vin = Some("VF1HJD40364862159".into());
        readings[1].vin = Some("VF1AAAAA111111111".into());
        readings[2].vin = Some("VF1HJD40364862159".into());
        let lost = Fault::from([
            (
                "DTCDeviceIdentifier".to_owned(),
                "Lost communication with HVAC".to_owned(),
            ),
            ("DTCStatus.testFailed".to_owned(), "Yes".to_owned()),
        ]);
        readings[1].faults = Some(vec![lost]);
        let report = evaluate(&system, &readings);
        let verdict = &report.verdict;
        assert!(
            verdict.explanation.contains("another car's VIN"),
            "{verdict:?}"
        );
        assert!(verdict.explanation.contains("communication faults"));
        assert!(verdict.action.contains("reprogrammed"));
        let kinds: Vec<Kind> = report.findings.iter().map(|f| f.kind).collect();
        assert_eq!(kinds, [Kind::Vin, Kind::Network]);
    }

    #[test]
    fn a_passing_chain_still_reports_other_problems() {
        let system = System::parse(SYSTEM).unwrap();
        let mut readings = car(
            &[
                ("A", "on"),
                ("VL_BlowerControlDiag_OCFM", "1"),
                ("A_Fault", "No fault"),
            ],
            &[("Engine speed", "800")],
        );
        readings[0].approximate = true;
        let report = evaluate(&system, &readings);
        assert_eq!(
            report.verdict.headline,
            "Checkpoints pass, other problems found"
        );
        let texts: Vec<&str> = report.findings.iter().map(|f| f.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "fault flags set: VL_BlowerControlDiag_OCFM = 1",
                "its software only approximately matches its definition."
            ]
        );
    }

    #[test]
    fn compares_vins_with_the_body_ecus() {
        let system = System::parse(SYSTEM).unwrap();
        let mut readings = car(&[], &[]);
        let vins = [
            "VF1AAAAA111111111",
            "VF1AAAAA111111111",
            "VF1HJD40364862159",
        ];
        for (reading, vin) in readings.iter_mut().zip(vins) {
            reading.vin = Some(vin.into());
        }
        let ecus: Vec<String> = vin_findings(&system, &readings)
            .into_iter()
            .map(|f| f.ecu)
            .collect();
        assert_eq!(ecus, ["HVAC", "ECM"]);
        // No body ECU VIN and no majority: it says they differ, not which is right.
        readings[2].vin = None;
        readings[1].vin = Some("VF1HJD40364862159".into());
        let findings = vin_findings(&system, &readings);
        assert!(findings.len() == 1 && findings[0].text.contains("different VINs"));
    }

    #[test]
    fn keeps_the_faults_that_matter() {
        let system = System::parse(SYSTEM).unwrap();
        let fault = |name: &str, status: &[(&str, &str)]| {
            let mut fault = Fault::from([("DTCDeviceIdentifier".to_owned(), name.to_owned())]);
            fault.extend(
                status
                    .iter()
                    .map(|(k, v)| (format!("DTCStatus.{k}"), (*v).to_owned())),
            );
            fault
        };
        let mut engine = reading("ECM", "engine", &[]);
        engine.faults = Some(vec![
            fault(
                "Lost communication with HVAC",
                &[("testFailed", "Yes"), ("confirmedDTC", "Yes")],
            ),
            fault(
                "External antenna short",
                &[("testNotCompletedSinceLastClear", "Yes")],
            ),
            fault("Blower relay open circuit", &[("confirmedDTC", "Yes")]),
            fault("Throttle", &[("testFailed", "Yes")]),
        ]);
        let mut abs = reading("ABS", "abs", &[]);
        abs.role = None;
        abs.faults = Some(vec![fault(
            "Lost communication with ECM",
            &[("testFailed", "Yes")],
        )]);
        let findings = findings(&system, &[engine, abs]);
        let found: Vec<(u8, Kind)> = findings.iter().map(|f| (f.severity, f.kind)).collect();
        // Old faults and other ECUs' unrelated ones are left out.
        assert_eq!(
            found,
            [(3, Kind::Network), (2, Kind::Fault), (1, Kind::Fault)]
        );
    }
}
