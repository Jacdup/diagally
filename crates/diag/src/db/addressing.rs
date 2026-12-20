//! Built-in address tables: what sits at each diagnostic address and which CAN IDs
//! reach it, plus vehicle names. Generated from ddt4all's `projects.json` by
//! `tools/gen_addressing.py`.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Addressing {
    /// Vehicle project code -> vehicle name, e.g. "X84" -> "Renault Megane II".
    pub projects: BTreeMap<String, String>,
    /// Diagnostic address -> (short name, long name), e.g. "26" -> ("UCH", "Body Control Module").
    pub names: BTreeMap<String, (String, String)>,
    profiles: Vec<BTreeMap<String, Option<(String, String)>>>,
    vehicles: BTreeMap<String, usize>,
    dnat: BTreeMap<String, String>,
    snat: BTreeMap<String, String>,
    dnat_ext: BTreeMap<String, String>,
    snat_ext: BTreeMap<String, String>,
}

impl Addressing {
    pub fn builtin() -> &'static Self {
        static TABLES: OnceLock<Addressing> = OnceLock::new();
        TABLES.get_or_init(|| {
            serde_json::from_str(include_str!("../../data/addressing.json"))
                .expect("built-in addressing.json is valid")
        })
    }

    /// Scan with the ID width selected for this vehicle by projects.json.
    pub fn scan_ids(&self, project: Option<&str>, address: &str) -> Option<(&str, &str)> {
        if let Some(profile) = project.and_then(|p| self.vehicles.get(&p.to_ascii_uppercase()))
            && let Some(pair) = self.profiles[*profile].get(&address.to_ascii_uppercase())
        {
            return pair.as_ref().map(|(tx, rx)| (tx.as_str(), rx.as_str()));
        }
        self.can_ids(address, false)
            .or_else(|| self.can_ids(address, true))
    }

    /// CAN (request, response) IDs for a diagnostic address: 11-bit, or 29-bit
    /// when `extended`.
    pub fn can_ids(&self, address: &str, extended: bool) -> Option<(&str, &str)> {
        let (requests, responses) = if extended {
            (&self.dnat_ext, &self.snat_ext)
        } else {
            (&self.dnat, &self.snat)
        };
        let address = address.to_ascii_uppercase();
        Some((requests.get(&address)?, responses.get(&address)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_addresses_to_can_ids() {
        let tables = Addressing::builtin();
        assert_eq!(tables.can_ids("01", false), Some(("740", "760")));
        assert_eq!(tables.can_ids("01", true), Some(("18DA2DF1", "18DAF12D")));
        assert_eq!(tables.can_ids("zz", false), None);
        assert_eq!(tables.scan_ids(Some("X84"), "2D"), Some(("740", "760")));
        assert_eq!(
            tables.scan_ids(Some("PZ1A"), "2D"),
            Some(("18DA2DF1", "18DAF12D"))
        );
        assert_eq!(
            tables.scan_ids(Some("PZ1A"), "D5"),
            Some(("18DAE5F1", "18DAF1E5"))
        );
        assert_eq!(tables.scan_ids(Some("X84"), "D5"), None);
        assert_eq!(tables.scan_ids(None, "D2"), Some(("18DAD2F1", "18DAF1D2")));
    }

    #[test]
    fn lookups_ignore_case() {
        let tables = Addressing::builtin();
        let address = tables
            .dnat
            .keys()
            .find(|a| a.chars().any(|c| c.is_ascii_alphabetic()));
        let address = address.expect("some address has hex letters");
        assert_eq!(
            tables.can_ids(&address.to_lowercase(), false),
            tables.can_ids(address, false)
        );
    }

    #[test]
    fn has_names_and_vehicles() {
        let tables = Addressing::builtin();
        assert_eq!(tables.names["00"].0, "CAN");
        assert_eq!(tables.projects["ALMERA"], "Nissan Almera");
        assert!(tables.projects.len() > 100);
    }
}
