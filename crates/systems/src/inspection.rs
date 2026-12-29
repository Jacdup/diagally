//! Optional readings from scanned units. Match whole names so that reset,
//! calibration, circuit and last-fault values cannot stand in for history.

use std::collections::BTreeMap;

use diag::db::{EcuData, EcuFile};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct Inspection {
    /// A CAN responder can supply the same VIN through both identification
    /// and a scanned definition under a different diagnostic address.
    pub can_id: Option<String>,
    pub average_km: Option<f64>,
    pub odometer_km: Option<f64>,
    pub starts: Option<u64>,
    pub deployed: Option<bool>,
}

enum Metric {
    Average,
    Odometer,
    Starts,
    DeploymentCount,
    Deployed,
}

fn metric(name: &str) -> Option<Metric> {
    let name = crate::squeeze(name);
    Some(match name.as_str() {
        "averagetriplength"
        | "avgtriplength"
        | "meantriplength"
        | "averagetripdistance"
        | "avgtripdistance"
        | "meantripdistance"
        | "averagedistancepertrip"
        | "averagedistancetravelledpertrip"
        | "averagejourneylength"
        | "averagejourneydistance"
        | "distancemoyennepartrajet" => Metric::Average,
        "odometer"
        | "vehicleodometer"
        | "totalmileage"
        | "mileage"
        | "totaldistance"
        | "totaldistancetravelled"
        | "totaldistancetraveled"
        | "kilométragetotal"
        | "kilometragetotal" => Metric::Odometer,
        "enginestarts"
        | "numberofenginestarts"
        | "numberofstarts"
        | "enginestartcounter"
        | "enginestartcount"
        | "totalenginestarts"
        | "totalnumberofenginestarts"
        | "nombrededémarragesmoteur"
        | "nombrededemarragesmoteur" => Metric::Starts,
        "airbagdeploymentcount"
        | "airbagdeploymentcounter"
        | "numberofairbagdeployments"
        | "airbagdeployments"
        | "totalairbagdeployments" => Metric::DeploymentCount,
        _ if deployment_flag(&name) => Metric::Deployed,
        _ => return None,
    })
}

/// Individual bags and numbered event records can have separate flags.
/// Allow only location and event qualifiers. A deployment time, firing
/// circuit, configuration or request is not evidence that a bag deployed.
fn deployment_flag(name: &str) -> bool {
    if !name.contains("airbag") || !name.contains("deploy") {
        return false;
    }
    let mut field = name.replace(['(', ')', '.', ':'], "");
    for qualifier in [
        "frontal",
        "front",
        "rear",
        "left",
        "right",
        "driver",
        "passenger",
        "side",
        "curtain",
        "knee",
        "firstevent",
        "secondevent",
        "event",
        "stage",
    ] {
        field = field.replace(qualifier, "");
    }
    field.retain(|c| !c.is_ascii_digit());
    matches!(
        field.as_str(),
        "airbagdeployed"
            | "airbagsdeployed"
            | "airbagdeployment"
            | "airbagdeploymentrecorded"
            | "airbagdeploymentstatus"
            | "airbaghasdeployed"
            | "deploymentofairbag"
    )
}

pub fn wanted(name: &str) -> bool {
    metric(name).is_some()
}

/// Unscaled values without a list are displayed as hex, even when all their
/// digits look decimal. An unknown list label is never a numeric reading.
fn number(data: &EcuData, text: &str) -> Option<f64> {
    let value = if data.scaled || data.bytes_ascii {
        text.trim().parse::<f64>().ok()?
    } else if data.lists.is_empty() && !text.chars().all(|c| c == 'f') {
        u32::from_str_radix(text, 16).ok()? as f64
    } else {
        return None;
    };
    (value.is_finite() && value >= 0.0).then_some(value)
}

fn distance(data: &EcuData, text: &str) -> Option<f64> {
    let value = number(data, text)?;
    match crate::squeeze(&data.unit).as_str() {
        "km" | "kms" | "kilometers" | "kilometres" => Some(value),
        "mi" | "miles" => Some(value * 1.609344),
        "m" => Some(value / 1000.0),
        _ => None,
    }
}

fn deployment(data: &EcuData, text: &str, count: bool) -> Option<bool> {
    if let Some(value) = number(data, text) {
        return (value.fract() == 0.0 && (count || value <= 1.0)).then_some(value > 0.0);
    }
    match crate::squeeze(text).as_str() {
        "deployed" | "deploymentrecorded" | "yes" | "true" | "oui" => Some(true),
        "notdeployed" | "nodeployment" | "no" | "false" | "non" => Some(false),
        _ => None,
    }
}

impl Inspection {
    pub fn from_values(file: &EcuFile, values: &BTreeMap<String, Option<String>>) -> Self {
        let mut result = Self {
            can_id: (file.obd.protocol == diag::db::Protocol::Can && !file.obd.send_id.is_empty())
                .then(|| file.obd.send_id.to_ascii_uppercase()),
            ..Default::default()
        };
        for (name, value) in values {
            let (Some(data), Some(text), Some(kind)) = (file.data.get(name), value, metric(name))
            else {
                continue;
            };
            match kind {
                Metric::Average => {
                    result.average_km = result.average_km.or_else(|| distance(data, text))
                }
                Metric::Odometer => {
                    result.odometer_km = result.odometer_km.or_else(|| distance(data, text))
                }
                Metric::Starts => {
                    result.starts = result.starts.or_else(|| {
                        let n = number(data, text)?;
                        (n.fract() == 0.0 && n > 0.0 && n < u32::MAX as f64).then_some(n as u64)
                    });
                }
                Metric::DeploymentCount | Metric::Deployed => {
                    result.deployed = result.deployed.max(deployment(
                        data,
                        text,
                        matches!(kind, Metric::DeploymentCount),
                    ));
                }
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interprets_units_and_unscaled_hex_without_guessing() {
        let mut data = EcuData {
            unit: "km".into(),
            ..Default::default()
        };
        assert_eq!(distance(&data, "10"), Some(16.0));
        assert_eq!(distance(&data, "ffff"), None);
        data.scaled = true;
        data.unit = "mi".into();
        assert_eq!(distance(&data, "10"), Some(16.09344));
        data.unit = "km/h".into();
        assert_eq!(distance(&data, "10"), None);
        assert!(!wanted("Average trip distance since reset"));
        assert!(!wanted("Engine starts since fault"));
    }

    #[test]
    fn distinguishes_explicit_history_from_other_airbag_values() {
        let data = EcuData::default();
        assert_eq!(deployment(&data, "00", true), Some(false));
        assert_eq!(deployment(&data, "02", true), Some(true));
        assert_eq!(deployment(&data, "02", false), None);
        assert_eq!(deployment(&data, "Not deployed", false), Some(false));
        assert_eq!(deployment(&data, "Unknown", false), None);
        assert!(wanted("Event 2: front passenger airbag deployed"));
        assert!(wanted("Driver side airbag deployment status"));
        assert!(!wanted("Airbag deployment circuit fault"));
        assert!(!wanted("Driver airbag deployment time"));
        assert!(!wanted("Passenger airbag deployment enabled"));
        assert!(!wanted("Airbag not deployed"));
        assert!(!wanted("Crash counter"));
    }
}
