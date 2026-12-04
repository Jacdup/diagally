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
