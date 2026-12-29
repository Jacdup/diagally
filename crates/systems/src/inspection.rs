//! Optional readings from scanned units. Match whole names so that reset,
//! calibration, circuit and last-fault values cannot stand in for history.

use std::collections::BTreeMap;

mod condition;

use condition::{Kind, Measurement};
use diag::db::{EcuData, EcuFile, Protocol};
use diag::session::{Adapter, Error, Session};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct Inspection {
    /// A CAN responder can supply the same VIN through both identification
    /// and a scanned definition under a different diagnostic address.
    pub can_id: Option<String>,
    pub average_km: Option<f64>,
    pub odometer_km: Option<f64>,
    pub starts: Option<u64>,
    #[serde(default)]
    pub total_starts: bool,
    #[serde(default)]
    pub total_hours: bool,
    #[serde(default)]
    pub negative_events: BTreeMap<String, Vec<String>>,
    pub deployed: Option<bool>,
    pub crash: Option<bool>,
    pub pretensioner: Option<bool>,
    pub engine_hours: Option<f64>,
    pub distance_since_clear_km: Option<f64>,
    pub warmups: Option<f64>,
    pub manufactured: Option<String>,
    pub programmed: Option<String>,
    pub condition: Vec<Measurement>,
    /// Per-fault decoded fields, retaining their names to avoid duplicate rows.
    pub fault_history: Vec<BTreeMap<String, Measurement>>,
}

enum Metric {
    Average,
    Odometer,
    Starts,
    DeploymentCount,
    Deployed,
    Crash(bool),
    Pretensioner(bool),
    Hours,
    DistanceSinceClear,
    Warmups,
    Manufactured,
    Programmed,
    Condition(Kind, Option<u8>),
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
        "crashcount" | "crashcounter" | "numberofcrashes" | "numberofrecordedcrashes" => {
            Metric::Crash(true)
        }
        "crashrecorded" | "crashdetected" | "crashdatastored" | "collisionrecorded" => {
            Metric::Crash(false)
        }
        "pretensioneractivationcount"
        | "pretensionerdeploymentcount"
        | "numberofpretensioneractivations" => Metric::Pretensioner(true),
        "pretensioneractivated"
        | "pretensionerdeployed"
        | "pretensionerfired"
        | "seatbeltpretensioneractivated"
        | "driverpretensioneractivated"
        | "passengerpretensioneractivated" => Metric::Pretensioner(false),
        "enginehours"
        | "totalenginehours"
        | "totalengineruntime"
        | "totalenginerunningtime"
        | "engineoperatinghours"
        | "totalengineoperatingtime" => Metric::Hours,
        "distancesincefaultscleared"
        | "distancesincedtcscleared"
        | "distancesincefaultmemorycleared" => Metric::DistanceSinceClear,
        "warmupssincedtcscleared"
        | "warmupcyclessincefaultscleared"
        | "warmupcyclessincedtcscleared" => Metric::Warmups,
        "ecumanufacturingdate" | "ecumanufacturedate" | "ecuproductiondate" => Metric::Manufactured,
        "programmingdate" | "ecuprogrammingdate" | "lastprogrammingdate" => Metric::Programmed,
        _ => {
            let (kind, cylinder) = Kind::identify(&name)?;
            Metric::Condition(kind, cylinder)
        }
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
fn numeric(data: &EcuData, text: &str) -> Option<f64> {
    let value = if data.scaled || data.bytes_ascii {
        text.trim().parse::<f64>().ok()?
    } else if data.lists.is_empty() && !data.signed && !text.chars().all(|c| c == 'f') {
        u32::from_str_radix(text, 16).ok()? as f64
    } else {
        return None;
    };
    value.is_finite().then_some(value)
}

fn number(data: &EcuData, text: &str) -> Option<f64> {
    numeric(data, text).filter(|n| *n >= 0.0)
}

fn count(data: &EcuData, text: &str) -> Option<f64> {
    number(data, text).filter(|n| n.fract() == 0.0 && *n < u32::MAX as f64)
}

fn hours(data: &EcuData, text: &str) -> Option<f64> {
    let n = number(data, text)?;
    match crate::squeeze(&data.unit).as_str() {
        "h" | "hr" | "hrs" | "hours" => Some(n),
        "min" | "minutes" => Some(n / 60.0),
        "s" | "sec" | "seconds" => Some(n / 3600.0),
        _ => None,
    }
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
        "deployed" | "deploymentrecorded" | "activated" | "recorded" | "fired" | "yes" | "true"
        | "oui" => Some(true),
        "notdeployed" | "nodeployment" | "notactivated" | "notrecorded" | "no" | "false"
        | "non" => Some(false),
        _ => None,
    }
}

impl Inspection {
    pub(super) fn fault_details(&mut self, file: &EcuFile, faults: &[diag::db::Fault]) {
        self.fault_history = faults
            .iter()
            .map(|fault| {
                fault
                    .iter()
                    .filter_map(|(name, text)| {
                        let value = Kind::fault(name)?.read(None, file.data.get(name)?, text)?;
                        Some((name.clone(), value))
                    })
                    .collect()
            })
            .collect();
    }

    pub fn from_values(file: &EcuFile, values: &BTreeMap<String, Option<String>>) -> Self {
        let mut result = Self {
            can_id: (file.obd.protocol == diag::db::Protocol::Can && !file.obd.send_id.is_empty())
                .then(|| file.obd.send_id.to_ascii_uppercase()),
            ..Default::default()
        };
        for (name, value) in values {
            if let (Some(data), Some(text)) = (file.data.get(name), value) {
                result.add(name, data, text);
            }
        }
        result
    }

    fn event(&mut self, key: &str, name: &str, value: Option<bool>) {
        if value == Some(false) {
            self.negative_events
                .entry(key.into())
                .or_default()
                .push(name.into());
        }
        let flag = match key {
            "deployed" => &mut self.deployed,
            "crash" => &mut self.crash,
            _ => &mut self.pretensioner,
        };
        *flag = (*flag).max(value);
    }

    fn add(&mut self, name: &str, data: &EcuData, text: &str) {
        let Some(kind) = metric(name) else { return };
        match kind {
            Metric::Average => self.average_km = self.average_km.or_else(|| distance(data, text)),
            Metric::Odometer => {
                self.odometer_km = self.odometer_km.or_else(|| distance(data, text))
            }
            Metric::Starts => {
                let total = crate::squeeze(name).starts_with("total");
                if (self.starts.is_none() || total)
                    && let Some(n) = count(data, text).filter(|n| *n > 0.0)
                {
                    self.starts = Some(n as u64);
                    self.total_starts = total;
                }
            }
            Metric::DeploymentCount => self.event("deployed", name, deployment(data, text, true)),
            Metric::Deployed => self.event("deployed", name, deployment(data, text, false)),
            Metric::Crash(counter) => self.event("crash", name, deployment(data, text, counter)),
            Metric::Pretensioner(counter) => {
                self.event("pretensioner", name, deployment(data, text, counter))
            }
            Metric::Hours => {
                let total = crate::squeeze(name).starts_with("total");
                let value = {
                    if data.unit.trim().is_empty() && crate::squeeze(name).ends_with("hours") {
                        number(data, text)
                    } else {
                        hours(data, text)
                    }
                };
                if value.is_some() && (self.engine_hours.is_none() || total) {
                    self.engine_hours = value;
                    self.total_hours = total;
                }
            }
            Metric::DistanceSinceClear => {
                self.distance_since_clear_km = self
                    .distance_since_clear_km
                    .or_else(|| distance(data, text))
            }
            Metric::Warmups => self.warmups = self.warmups.or_else(|| count(data, text)),
            Metric::Manufactured => self.manufactured = date(text.as_bytes()),
            Metric::Programmed => self.programmed = date(text.as_bytes()),
            Metric::Condition(kind, cylinder) => {
                if let Some(value) = kind.read(cylinder, data, text) {
                    self.condition.push(value);
                }
            }
        }
    }

    /// Supplement the named dates only on units already using read-by-identifier.
    pub(super) fn read_dates(&mut self, session: &mut Session<impl Adapter>) -> Result<(), Error> {
        if !session.ecu().is_some_and(|file| {
            matches!(file.obd.protocol, Protocol::Can | Protocol::Doip)
                && file.requests.iter().any(|r| r.sent_bytes.starts_with("22"))
        }) {
            return Ok(());
        }
        for (id, slot) in [(0x8b, &mut self.manufactured), (0x99, &mut self.programmed)] {
            if slot.is_some() {
                continue;
            }
            match session.send_command(&[0x22, 0xf1, id]) {
                Ok(reply) => *slot = reply.strip_prefix(&[0x62, 0xf1, id]).and_then(date),
                Err(Error::Adapter(e)) if e.requires_reconnect() => return Err(Error::Adapter(e)),
                Err(_) => {}
            }
        }
        Ok(())
    }
}

/// Accept year-first ASCII or packed decimal, rejecting placeholders and
/// impossible dates. Two-digit years use the 1980–2079 vehicle date window.
fn date(bytes: &[u8]) -> Option<String> {
    let digits = match bytes.len() {
        3 | 4 => diag::hex::upper(bytes),
        6 | 8 | 10 => std::str::from_utf8(bytes).ok()?.replace(['-', '/'], ""),
        _ => return None,
    };
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (year, rest) = digits.split_at(digits.len() - 4);
    let mut y: u16 = year.parse().ok()?;
    if year.len() == 2 {
        y += if y < 80 { 2000 } else { 1900 };
    }
    let m: u8 = rest[..2].parse().ok()?;
    let d: u8 = rest[2..].parse().ok()?;
    let days = match m {
        2 if y.is_multiple_of(4) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    ((1980..=2079).contains(&y) && (1..=days).contains(&d)).then(|| format!("{y:04}-{m:02}-{d:02}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_event_types_separate_and_rejects_unrelated_values() {
        let mut result = Inspection::default();
        let data = EcuData {
            scaled: true,
            ..Default::default()
        };
        result.add("Crash count", &data, "2");
        result.add("Pretensioner activated", &data, "0");
        result.add("Airbag deployment circuit fault", &data, "1");
        assert_eq!(result.crash, Some(true));
        assert_eq!(result.pretensioner, Some(false));
        assert_eq!(result.deployed, None);
        result.add("Driver airbag deployed", &data, "0");
        result.add("Passenger airbag deployed", &data, "Unknown");
        assert_eq!(
            result.negative_events["deployed"],
            ["Driver airbag deployed"]
        );
        result.add("Engine starts", &data, "99");
        assert!(!result.total_starts);
        result.add("Total engine starts", &data, "1200");
        assert!(result.total_starts);
        assert_eq!(result.starts, Some(1200));
        assert!(!wanted("Pretensioner activation resistance"));
        assert!(!wanted("Engine run time since start"));
        assert!(!wanted("Requested maximum engine RPM"));
    }

    #[test]
    fn normalizes_history_and_preserves_cylinder_numbers_and_signed_corrections() {
        let mut result = Inspection::default();
        let mut data = EcuData {
            scaled: true,
            unit: "min".into(),
            ..Default::default()
        };
        result.add("Total engine run time", &data, "1230");
        assert_eq!(result.engine_hours, Some(20.5));
        data.unit = "mg/stroke".into();
        result.add("Injector 3 correction", &data, "-1.4");
        assert_eq!(result.condition[0].cylinder, Some(3));
        assert_eq!(result.condition[0].value, -1.4);
        data.unit = "%".into();
        result.add("Clutch wear", &data, "122");
        assert_eq!(result.condition.len(), 1);
        data.unit = "V".into();
        result.add("Cell voltage imbalance", &data, "0.03");
        assert_eq!(result.condition[1].value, 30.0);
    }

    #[test]
    fn extracts_occurrences_and_mileage_only_from_their_own_fault() {
        let file = EcuFile::from_json(
            br#"{"requests":[],"devices":[],"data":{
            "Occurrences":{}, "Mileage at first occurrence":{"scaled":true,"unit":"m"}
        }}"#,
        )
        .unwrap();
        let mut history = Inspection::default();
        history.fault_details(
            &file,
            &[
                BTreeMap::from([("Occurrences".into(), "10".into())]),
                BTreeMap::from([("Mileage at first occurrence".into(), "50100".into())]),
            ],
        );
        assert_eq!(history.fault_history[0]["Occurrences"].value, 16.0);
        assert_eq!(
            history.fault_history[1]["Mileage at first occurrence"].value,
            50.1
        );
        assert!(!history.fault_history[1].contains_key("Occurrences"));
    }

    #[test]
    fn recognizes_named_hours_and_keeps_generic_battery_health_distinct_from_traction_health() {
        let mut result = Inspection::default();
        let mut data = EcuData {
            scaled: true,
            ..Default::default()
        };
        result.add("Total engine run time", &data, "86400");
        assert_eq!(result.engine_hours, None);
        result.add("Total engine hours", &data, "1050");
        assert_eq!(result.engine_hours, Some(1050.0));
        data.unit = "%".into();
        result.add("Battery health", &data, "80");
        result.add("Traction battery health", &data, "90");
        let values = serde_json::to_value(result.condition).unwrap();
        assert_eq!(values[0]["kind"], "batteryHealth");
        assert_eq!(values[1]["kind"], "tractionHealth");
    }

    #[test]
    fn dates_are_valid_calendar_dates() {
        assert_eq!(date(&[0x24, 0x02, 0x29]).as_deref(), Some("2024-02-29"));
        assert_eq!(date(b"2018-03-19").as_deref(), Some("2018-03-19"));
        assert_eq!(date(b"20230229"), None);
        assert_eq!(date(&[0xff; 3]), None);
    }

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
        assert!(!wanted("Crash sensor fault"));
    }
}
