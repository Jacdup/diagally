//! Reading meaning into the display values ECUs give: on or off, numbers, fault
//! wording. Ports ddt4all's heuristics (`chain.as_bool`, `engine.looks_abnormal`),
//! with word lists in place of its regular expressions.

/// First words that make a value off: "No request", "Without A/C".
const OFF_FIRST: [&str; 8] = [
    "no",
    "non",
    "none",
    "false",
    "off",
    "absent",
    "without",
    "unavailable",
];
/// Words that make a value off anywhere: "ACComp not authorized".
const OFF_WORDS: [&str; 4] = ["not", "no", "pas", "off"];
const OFF_PARTS: [&str; 5] = ["deactiv", "désactiv", "desactiv", "inactiv", "absent"];
/// First words that make a value on: "Yes", "With A/C".
const ON_FIRST: [&str; 5] = ["yes", "oui", "true", "on", "with"];
const ON_PARTS: [&str; 11] = [
    "request", "activ", "authoris", "authoriz", "present", "engaged", "running", "enabled",
    "forbid", "inhib", "interdi",
];

/// Wording of a fault: "Short circuit to ground", "Out of range".
const FAULT_PARTS: [&str; 21] = [
    "not ok",
    "fault",
    "failure",
    "défaut",
    "defaut",
    "panne",
    "error",
    "erreur",
    "short",
    "court-circuit",
    "court circuit",
    "open circuit",
    "open-circuit",
    "circuit ouvert",
    "inhib",
    "invalid",
    "blocked",
    "bloqu",
    "out of range",
    "hors plage",
    "incoh",
];
/// First words that deny a fault: "No failure", "OK".
const DENYING_FIRST: [&str; 12] = [
    "no", "non", "none", "aucun", "aucune", "pas", "sans", "without", "false", "inactive",
    "inactif", "ok",
];
/// Names of values that flag a fault when set: "AC compressor inhibitions = yes".
const FAULTY_NAME_PARTS: [&str; 6] = ["inhib", "fault", "failure", "défaut", "defaut", "panne"];
const YES: [&str; 8] = [
    "yes",
    "oui",
    "1",
    "true",
    "active",
    "actif",
    "activated",
    "activé",
];
/// Whole values that mean nothing is wrong.
const NEUTRAL: [&str; 13] = [
    "no",
    "non",
    "none",
    "aucun",
    "aucune",
    "false",
    "inactive",
    "inactif",
    "ok",
    "not active",
    "off",
    "absent",
    "pas",
];

/// Names of an ECU's own fault flags: "VL_BlowerControlDiag_OCFM", "IH_ACCompClutchDefault".
const INDICATOR_PARTS: [&str; 15] = [
    "diag_oc",
    "diag_sc",
    "diag_ov",
    "diag_uv",
    "diagoc",
    "diagsc",
    "diagov",
    "diaguv",
    "default_",
    "defect",
    "fault",
    "failure",
    "défaut",
    "inhib",
    "notavailable",
];
const INDICATOR_ENDS: [&str; 2] = ["default", "_na"];
/// Configuration, thresholds and requests to other ECUs, which aren't faults.
const NOT_INDICATOR_PARTS: [&str; 10] = [
    "config",
    "threshold",
    "seuil",
    "enable",
    "gade",
    "counter",
    "compteur",
    "memor",
    "stored",
    "eeprom",
];
const NOT_INDICATOR_ENDS: [&str; 4] = ["_cf", "req", "request", "need"];
/// Indicator names whose value says on or off directly.
const SWITCH_INDICATOR_PARTS: [&str; 9] = [
    "absent",
    "notavailable",
    "inhib",
    "default",
    "defect",
    "fault",
    "failure",
    "défaut",
    "diag",
];

/// Words of fault descriptions that point at communication between ECUs.
const NETWORK_PARTS: [&str; 10] = [
    "lost communication",
    "missing message",
    "bus off",
    "bus-off",
    "busoff",
    "frame",
    "trame",
    "invalid serial data",
    "bus signal",
    "message failure",
];
/// Words of fault descriptions that point at an ECU's configuration.
const CONFIG_PARTS: [&str; 8] = [
    "not configured",
    "config",
    "programm",
    "calibration",
    "coding",
    "codage",
    "not learn",
    "apprent",
];

/// A value as a number: "12.5", "12,5".
pub fn number(value: &str) -> Option<f64> {
    value
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

/// A value as on or off: "Air Conditioning Requested" and "14" are on, "ACComp
/// not authorized" and "0" off. `None` when it says neither: "Engine fan stopped".
pub fn on(value: &str) -> Option<bool> {
    let text = without_code(value).trim();
    if is_decimal(text) {
        return number(text).map(|n| n != 0.0);
    }
    let lower = text.to_lowercase();
    let words = words(&lower);
    let first = words.first().copied()?;
    if OFF_FIRST.contains(&first)
        || first.chars().all(|c| c == '0')
        || words.iter().any(|w| OFF_WORDS.contains(w))
        || OFF_PARTS.iter().any(|p| lower.contains(p))
    {
        return Some(false);
    }
    let on = ON_FIRST.contains(&first)
        || words.contains(&"on")
        || ON_PARTS.iter().any(|p| lower.contains(p));
    on.then_some(true)
}

/// Whether a value deserves attention: it reads like a fault ("Short circuit"),
/// or it is a set fault flag ("AC compressor inhibitions = 1").
pub fn abnormal(name: &str, value: &str) -> bool {
    let text = without_code(value).trim();
    if text.is_empty() {
        return false;
    }
    let lower = text.to_lowercase();
    let faulty_name = contains_any(&name.to_lowercase(), &FAULTY_NAME_PARTS);
    if faulty_name && YES.contains(&lower.as_str()) {
        return true;
    }
    if has_letters(text) {
        let words = words(&lower);
        let denied = words.first().is_some_and(|w| DENYING_FIRST.contains(w))
            || words.iter().any(|w| matches!(*w, "no" | "pas"))
            || lower.contains("absence");
        let fault = contains_any(&lower, &FAULT_PARTS) || words.contains(&"nok");
        return fault && !denied;
    }
    faulty_name && !neutral(value)
}

/// Whether a value's name makes it one of its ECU's own fault flags.
pub fn indicator(name: &str) -> bool {
    let lower = name.to_lowercase();
    let flags = contains_any(&lower, &INDICATOR_PARTS) || ends_any(&lower, &INDICATOR_ENDS);
    let other = lower.starts_with("ch_")
        || lower.starts_with("cl_")
        || contains_any(&lower, &NOT_INDICATOR_PARTS)
        || ends_any(&lower, &NOT_INDICATOR_ENDS);
    flags && !other
}

/// Whether fault flag `name` is set.
pub fn indicator_set(name: &str, value: &str) -> bool {
    let lower = name.to_lowercase();
    if contains_any(&lower, &SWITCH_INDICATOR_PARTS) || lower.ends_with("_na") {
        return on(value).unwrap_or_else(|| abnormal(name, value));
    }
    abnormal(name, value)
}

/// Whether a fault's description points at communication between ECUs.
pub fn about_network(description: &str) -> bool {
    let lower = description.to_lowercase();
    contains_any(&lower, &NETWORK_PARTS) || words(&lower).contains(&"can")
}

/// Whether a fault's description points at the ECU's configuration.
pub fn about_configuration(description: &str) -> bool {
    contains_any(&description.to_lowercase(), &CONFIG_PARTS)
}

/// A VIN as ECUs give it, if it is one: 17 letters and digits other than I, O
/// and Q, and not all 0 or all F (an ECU that was never given one).
pub fn vin(value: &str) -> Option<String> {
    let vin: String = value.split_whitespace().collect::<String>().to_uppercase();
    let valid = vin.len() == 17
        && vin.chars().all(|c| {
            c.is_ascii_digit() || (c.is_ascii_uppercase() && !matches!(c, 'I' | 'O' | 'Q'))
        })
        && !vin.chars().all(|c| c == '0')
        && !vin.chars().all(|c| c == 'F');
    valid.then_some(vin)
}

/// The value without a leading raw code, as list labels have: "0d - Not configured".
fn without_code(value: &str) -> &str {
    let text = value.trim_start();
    let digits = text.chars().take_while(char::is_ascii_hexdigit).count();
    if (1..=4).contains(&digits)
        && let Some(rest) = text[digits..].trim_start().strip_prefix([':', '=', '-'])
        && rest
            .trim_start()
            .chars()
            .next()
            .is_some_and(|c| !c.is_ascii_digit())
    {
        return rest.trim_start();
    }
    value
}

/// A plain decimal number: "14", "-3", "0.0".
fn is_decimal(text: &str) -> bool {
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, "0"));
    let digits = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
    digits(whole) && digits(fraction)
}

/// Words of lowercase text: runs of letters and digits.
fn words(lower: &str) -> Vec<&str> {
    lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Three letters in a row: the value is wording, not a number or code.
fn has_letters(text: &str) -> bool {
    let mut run = 0;
    text.chars().any(|c| {
        run = if c.is_alphabetic() { run + 1 } else { 0 };
        run >= 3
    })
}

fn neutral(value: &str) -> bool {
    let lower = value.trim().to_lowercase();
    number(&lower).is_some_and(|n| n == 0.0)
        || NEUTRAL.contains(&lower.as_str())
        || lower.starts_with("pas d")
        || lower.starts_with("no ")
}

fn contains_any(lower: &str, parts: &[&str]) -> bool {
    parts.iter().any(|p| lower.contains(p))
}

fn ends_any(lower: &str, ends: &[&str]) -> bool {
    ends.iter().any(|e| lower.ends_with(e))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ddt4all's cases (tests/unit/plugins/test_system_diag_chain.py).
    #[test]
    fn reads_values_as_on_or_off() {
        let cases = [
            ("Air Conditioning Requested", Some(true)),
            ("No Air Conditioning Requested", Some(false)),
            ("ACComp authorized", Some(true)),
            ("ACComp not authorized", Some(false)),
            ("Clutch ON", Some(true)),
            ("Clutch OFF", Some(false)),
            ("yes", Some(true)),
            ("no", Some(false)),
            ("true", Some(true)),
            ("false", Some(false)),
            (" activated", Some(true)),
            ("Deactivated", Some(false)),
            ("Not activated", Some(false)),
            ("FRAME_STATUS_PRESENT", Some(true)),
            ("ABSENT_AND_EXPECTED", Some(false)),
            ("AC compressor activation forbidden", Some(true)),
            ("AC compressor activation not forbidden", Some(false)),
            ("0", Some(false)),
            ("1", Some(true)),
            ("14", Some(true)),
            ("0.0", Some(false)),
            ("with", Some(true)),
            ("without", Some(false)),
            ("0d - Not configured", Some(false)),
            ("Engine fan stopped", None),
            ("", None),
        ];
        for (value, expected) in cases {
            assert_eq!(on(value), expected, "{value:?}");
        }
    }

    #[test]
    fn spots_set_fault_flags() {
        let cases = [
            ("VL_BlowerControlDiag_OCFM", "1", true),
            ("VL_BlowerControlDiag_OCFM", "0", false),
            ("IH_ACCompClutchDefault", "No clutch failure", false),
            ("IH_ACCompClutchDefault", "Clutch failure", true),
            ("IH_HVPTCElectronicDefect", "No defect", false),
            ("CAN_CLIM_ABSENT", "true", true),
            ("IH_ACREQUESTNA", "false", false),
        ];
        for (name, value, set) in cases {
            assert_eq!(indicator_set(name, value), set, "{name} = {value}");
        }
    }

    #[test]
    fn tells_fault_flags_from_requests_and_configuration() {
        let flags: Vec<&str> = [
            "VL_BlowerControlDiag_OCFM",
            "OH_AC_StopAutoForbidden",
            "E_B_ESMINHIBIT_CF",
            "VH_FrontDeMistingRecyInhibReq",
            "IH_ACCompClutchDefault",
        ]
        .into_iter()
        .filter(|name| indicator(name))
        .collect();
        assert_eq!(
            flags,
            ["VL_BlowerControlDiag_OCFM", "IH_ACCompClutchDefault"]
        );
    }

    #[test]
    fn classifies_fault_descriptions() {
        assert!(about_network(
            "Lost Communication with Transmission Control Module"
        ));
        assert!(about_network("Climate CAN message"));
        assert!(!about_network("Blower / no operation"));
        assert!(about_configuration("Not configured"));
    }

    #[test]
    fn keeps_only_real_vins() {
        assert_eq!(
            vin(" VF1HJD40364862159 ").as_deref(),
            Some("VF1HJD40364862159")
        );
        assert_eq!(vin("00000000000000000"), None);
        assert_eq!(vin("FFFFFFFFFFFFFFFFF"), None);
        assert_eq!(vin("VF1HJD4036486215I"), None);
        assert_eq!(vin("short"), None);
    }
}
