//! System diagnostics: checks that follow one function of the car, such as air
//! conditioning, across the ECUs taking part in it. Port of the SystemDiagnostic
//! branch of ddt4all (github.com/Jacdup/ddt4all, `plugins/system_diag_lib`).
//!
//! A system is data, not code: a JSON file naming its ECUs by role, the words
//! that make other ECUs' values part of it, and its checks, in order. Those in
//! `data/` come built in; docs/systems.md describes the format.
//!
//! A check is two steps, repeated until the user stops it: [`read`] each ECU
//! taking part (everything needed once, then only the checks' values), then
//! [`evaluate`] the readings into checkpoints, findings and one verdict. Only
//! reads and fault reads are sent: nothing here changes the car.

mod inspection;
mod read;
mod report;
mod values;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub use inspection::Inspection;
pub use read::{Part, Participant, Reading, participants, read, session_participants};
pub use report::{Finding, Kind, Level, Outcome, Report, State, Verdict, evaluate};

/// The systems in data/, one JSON file each.
const BUILT_IN: &[&str] = &include!(concat!(env!("OUT_DIR"), "/built_in.rs"));

/// A function of the car spread over several ECUs, and how to check it.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct System {
    /// Shown in the list of systems, e.g. "Air conditioning".
    pub name: String,
    /// What the user does before and during the check.
    #[serde(default)]
    pub instructions: String,
    /// Collect vehicle history once across all units instead of testing a control chain.
    #[serde(default)]
    pub inspection: bool,
    /// The ECUs taking part, by role.
    pub ecus: Vec<Role>,
    /// Which values of the ECUs that don't own the system belong to it.
    #[serde(default)]
    pub related: Related,
    /// In order along the system: the first that fails locates the fault.
    pub checks: Vec<Check>,
}

/// An ECU's part in a system.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Role {
    /// The key checks name it by, e.g. "hvac".
    pub role: String,
    /// Shown to the user, e.g. "Climate unit".
    pub name: String,
    /// Diagnostic addresses (hex) it is found at.
    #[serde(default)]
    pub addresses: Vec<String>,
    /// Failing that, parts of its definition's name or group, in any case.
    #[serde(default)]
    pub names: Vec<String>,
    /// The system is this ECU's: all its values belong to it.
    #[serde(default)]
    pub owner: bool,
    /// Its VIN is the car's, which the other ECUs' are compared with.
    #[serde(default)]
    pub vin: bool,
}

/// Which value names belong to a system.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Related {
    /// Parts of names, in any case, ignoring spaces, "_" and "-": "aircond"
    /// finds "Air conditioning request".
    pub words: Vec<String>,
    /// Whole words, in this case: "AC" finds "IH_AC_Request", not "ACCEL".
    pub tokens: Vec<String>,
    /// Parts of names that never belong, compared like `words`.
    pub except: Vec<String>,
}

/// A checkpoint: a statement about the car that holds when the system works.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// What holds, e.g. "Engine ECU receives the request".
    pub title: String,
    /// All must hold. One whose value no ECU has is left out.
    pub expect: Vec<Expect>,
    /// Said when it fails.
    pub fail: String,
    /// What to do then.
    pub action: String,
    /// A test condition, such as the engine running: until it holds, the check
    /// waits instead of failing.
    #[serde(default)]
    pub precondition: bool,
    /// Checked whatever fails before it, and reported on its own.
    #[serde(default)]
    pub independent: bool,
    /// The role that should have received something, when this fails: its own
    /// problems (another car's VIN, communication faults) explain the failure.
    #[serde(default)]
    pub receiver: Option<String>,
}

/// One value, and what it must be.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    /// Where to read it: the first of these the car's ECUs have.
    pub read: Vec<Signal>,
    /// On or off: "Requested", "Clutch ON", "1" are on.
    #[serde(default)]
    pub is: Option<Switch>,
    /// As a number, at least this.
    #[serde(default)]
    pub min: Option<f64>,
    /// As a number, at most this.
    #[serde(default)]
    pub max: Option<f64>,
    /// Text it must not contain, in any case.
    #[serde(default)]
    pub excludes: Option<String>,
}

/// A value of one role's ECU, by data name.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Signal {
    pub ecu: String,
    /// Names in any case, the first the ECU has winning. `*` at either end
    /// stands for any text: "*relay*", "Engine speed*".
    pub names: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Switch {
    On,
    Off,
}

impl System {
    /// A system from its JSON file, checked for roles it names but doesn't have
    /// and values it can't test.
    pub fn parse(json: &str) -> Result<Self, String> {
        let system: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if system.inspection && (!system.ecus.is_empty() || !system.checks.is_empty()) {
            return Err("A used car inspection has no roles or checkpoints.".into());
        }
        let roles: BTreeSet<&str> = system.ecus.iter().map(|r| r.role.as_str()).collect();
        for check in &system.checks {
            let named = check.expect.iter().flat_map(|e| &e.read).map(|s| &s.ecu);
            if let Some(role) = named
                .chain(&check.receiver)
                .find(|r| !roles.contains(r.as_str()))
            {
                return Err(format!(
                    "{:?} names role {role:?}, which isn't in \"ecus\"",
                    check.title
                ));
            }
            if let Some(expect) = check.expect.iter().find(|e| !e.tests()) {
                return Err(format!(
                    "{:?} expects nothing of {:?}: give \"is\", \"min\", \"max\" or \"excludes\"",
                    check.title, expect.read
                ));
            }
        }
        Ok(system)
    }

    /// The systems that come with diagally.
    pub fn built_in() -> Vec<Self> {
        BUILT_IN
            .iter()
            .map(|json| Self::parse(json).expect("built-in systems are valid"))
            .collect()
    }
}

impl Expect {
    fn tests(&self) -> bool {
        self.is.is_some() || self.min.is_some() || self.max.is_some() || self.excludes.is_some()
    }

    /// Whether `value` is as expected; `None` when it can't be told, as for "Engine
    /// fan stopped" expected on or off.
    fn holds(&self, value: &str) -> Option<bool> {
        let mut holds = true;
        if let Some(is) = self.is {
            holds &= values::on(value)? == (is == Switch::On);
        }
        if self.min.is_some() || self.max.is_some() {
            let number = values::number(value)?;
            holds &= self.min.is_none_or(|min| number >= min)
                && self.max.is_none_or(|max| number <= max);
        }
        if let Some(text) = &self.excludes {
            holds &= !value.to_lowercase().contains(&text.to_lowercase());
        }
        Some(holds)
    }
}

impl Related {
    /// Whether value name `name` belongs to the system.
    pub fn covers(&self, name: &str) -> bool {
        let squeezed = squeeze(name);
        let has = |part: &String| squeezed.contains(&squeeze(part));
        !self.except.iter().any(has)
            && (self.words.iter().any(has) || self.tokens.iter().any(|t| has_word(name, t)))
    }
}

/// Whether `name` fits `pattern`, in any case: exactly, or with `*` at either end
/// of the pattern standing for any text.
fn fits(pattern: &str, name: &str) -> bool {
    let (pattern, name) = (pattern.to_lowercase(), name.to_lowercase());
    let (open_start, rest) = match pattern.strip_prefix('*') {
        Some(rest) => (true, rest),
        None => (false, pattern.as_str()),
    };
    let (open_end, core) = match rest.strip_suffix('*') {
        Some(core) => (true, core),
        None => (false, rest),
    };
    match (open_start, open_end) {
        (false, false) => name == core,
        (false, true) => name.starts_with(core),
        (true, false) => name.ends_with(core),
        (true, true) => name.contains(core),
    }
}

/// Lowercase, without spaces, "_" and "-", so "Air_Cond" and "air cond" compare equal.
fn squeeze(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether `word` is in `text`, in this case, with no letter or digit either side.
fn has_word(text: &str, word: &str) -> bool {
    !word.is_empty()
        && text.match_indices(word).any(|(at, _)| {
            let before = text[..at].chars().next_back();
            let after = text[at + word.len()..].chars().next();
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_systems_are_valid() {
        let systems = System::built_in();
        assert!(systems.iter().any(|s| s.name == "Air conditioning"));
    }

    #[test]
    fn refuses_systems_naming_missing_roles() {
        let json = r#"{"name": "X", "ecus": [{"role": "a", "name": "A"}], "checks": [
            {"title": "T", "fail": "", "action": "", "expect": [
                {"read": [{"ecu": "b", "names": ["V"]}], "is": "on"}]}]}"#;
        assert!(System::parse(json).unwrap_err().contains("\"b\""));
        let untested = json
            .replace(r#""ecu": "b""#, r#""ecu": "a""#)
            .replace(r#", "is": "on""#, "");
        assert!(
            System::parse(&untested)
                .unwrap_err()
                .contains("expects nothing")
        );
    }

    #[test]
    fn fits_names_with_wildcards_at_either_end() {
        assert!(fits("IH_EngineRPM", "ih_enginerpm"));
        assert!(!fits("IH_EngineRPM", "IH_EngineRPM2"));
        assert!(fits("*_A/C request", "Engine_A/C request"));
        assert!(fits("Engine speed*", "Engine speed (rpm)"));
        assert!(fits("*compressor relay*", "A/C compressor relay state"));
        assert!(fits("Régime moteur", "RÉGIME MOTEUR"));
    }

    #[test]
    fn relates_names_by_words_and_tokens() {
        let related = Related {
            words: vec!["aircond".into(), "fan speed".into()],
            tokens: vec!["AC".into(), "A/C".into()],
            except: vec!["turbo".into()],
        };
        assert!(related.covers("Air_Conditioning request"));
        assert!(related.covers("FAN-SPEED"));
        assert!(related.covers("IH_AC_Request"));
        assert!(related.covers("A/C relay"));
        assert!(!related.covers("ACCEL_Pedal"));
        assert!(!related.covers("Turbo air conditioning"));
    }

    #[test]
    fn tests_values_against_expectations() {
        let expect = |json: &str| -> Expect {
            serde_json::from_str(&format!(r#"{{"read": [], {json}}}"#)).unwrap()
        };
        assert_eq!(expect(r#""min": 400"#).holds("900.75"), Some(true));
        assert_eq!(expect(r#""min": 400"#).holds("0"), Some(false));
        assert_eq!(expect(r#""min": 2, "max": 30"#).holds("abc"), None);
        assert_eq!(expect(r#""is": "off""#).holds("no"), Some(true));
        assert_eq!(expect(r#""is": "off""#).holds("yes"), Some(false));
        let gas = expect(r#""excludes": "incorrect""#);
        assert_eq!(
            gas.holds("conditions satisfied and correct gas load"),
            Some(true)
        );
        assert_eq!(
            gas.holds("conditions satisfied and INCORRECT gas load"),
            Some(false)
        );
    }
}
