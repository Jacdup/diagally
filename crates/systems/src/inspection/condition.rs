use diag::db::EcuData;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    EngineOverheats,
    PeakRpm,
    Misfires,
    OilDegradation,
    Soot,
    Ash,
    RegenDistance,
    RegenInterval,
    FailedRegens,
    InjectorCorrection,
    ClutchWear,
    GearboxOverheats,
    Adaptation,
    BatteryHealth,
    StarterHealth,
    ChargingVoltage,
    LowVoltageEvents,
    TractionHealth,
    ChargeCycles,
    FastCharges,
    CellSpread,
    Occurrences,
    FirstMileage,
    LastMileage,
    Rpm,
    Speed,
    Coolant,
    Load,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measurement {
    kind: Kind,
    pub(super) cylinder: Option<u8>,
    pub(super) value: f64,
    unit: String,
}

impl Kind {
    /// Interpret only the fields returned in this fault's own record.
    pub(super) fn fault(name: &str) -> Option<Self> {
        use Kind::*;
        Some(match crate::squeeze(name).as_str() {
            "occurrences"
            | "occurrencecount"
            | "occurrencecounter"
            | "numberofoccurrences"
            | "dtcoccurrencecounter"
            | "faultfrequency" => Occurrences,
            "firstoccurrencemileage"
            | "mileageatfirstoccurrence"
            | "odometeratfirstoccurrence"
            | "firstfaultmileage" => FirstMileage,
            "lastoccurrencemileage"
            | "mileageatlastoccurrence"
            | "odometeratlastoccurrence"
            | "lastfaultmileage" => LastMileage,
            "enginespeed" | "enginerpm" | "enginespeedatfault" => Rpm,
            "vehiclespeed" | "vehiclespeedatfault" => Speed,
            "coolanttemperature" | "enginecoolanttemperature" => Coolant,
            "engineload" | "calculatedengineload" => Load,
            _ => return None,
        })
    }

    pub(super) fn identify(name: &str) -> Option<(Self, Option<u8>)> {
        use Kind::*;
        let kind = match name {
            "engineoverheatingcount"
            | "engineoverheatcount"
            | "numberofengineoverheats"
            | "engineoverheatingevents" => EngineOverheats,
            "maximumrecordedenginespeed"
            | "maximumrecordedrpm"
            | "peakenginerpm"
            | "highestenginespeedrecorded" => PeakRpm,
            "misfirecount" | "misfirecounter" | "totalmisfires" | "totalmisfirecount" => Misfires,
            "oildegradation" | "engineoildegradation" | "oildegradationlevel" => OilDegradation,
            "dpfsootload"
            | "dpfsootmass"
            | "dpfsootlevel"
            | "particulatefiltersootmass"
            | "sootmass" => Soot,
            "dpfashload"
            | "dpfashmass"
            | "dpfashlevel"
            | "particulatefilterashmass"
            | "ashmass" => Ash,
            "averagedistancebetweenregenerations" | "averagedistancebetweendpfregenerations" => {
                RegenDistance
            }
            "averagetimebetweenregenerations" | "averagetimebetweendpfregenerations" => {
                RegenInterval
            }
            "failedregenerations" | "faileddpfregenerations" | "numberoffailedregenerations" => {
                FailedRegens
            }
            "clutchwear" | "clutchwearindex" | "clutchwearlevel" => ClutchWear,
            "transmissionoverheatcount"
            | "transmissionoverheatingevents"
            | "gearboxoverheatingcount"
            | "gearboxoverheatcount" => GearboxOverheats,
            "clutchadaptation"
            | "clutchadaptationvalue"
            | "transmissionadaptationvalue"
            | "gearboxadaptationvalue" => Adaptation,
            "batteryhealth" | "batterystateofhealth" | "batterysoh" => BatteryHealth,
            "12vbatterystateofhealth"
            | "starterbatterystateofhealth"
            | "12vbatterysoh"
            | "starterbatteryhealth" => StarterHealth,
            "chargingvoltage" | "alternatorvoltage" | "batterychargingvoltage" => ChargingVoltage,
            "undervoltagecount"
            | "undervoltagecounter"
            | "undervoltageevents"
            | "batteryundervoltageevents" => LowVoltageEvents,
            "tractionbatterystateofhealth"
            | "tractionbatteryhealth"
            | "hvbatterystateofhealth"
            | "hvbatterysoh"
            | "tractionbatterysoh" => TractionHealth,
            "batterychargecycles"
            | "chargecyclecount"
            | "chargingcycles"
            | "chargecycles"
            | "numberofchargecycles" => ChargeCycles,
            "fastchargecount"
            | "numberoffastcharges"
            | "dcfastcharges"
            | "fastchargingcycles"
            | "fastcharges" => FastCharges,
            "cellvoltageimbalance" | "cellvoltagedifference" | "cellvoltagespread" => CellSpread,
            _ => {
                let start = name.find(|c: char| c.is_ascii_digit())?;
                let end = name[start..]
                    .find(|c: char| !c.is_ascii_digit())
                    .map_or(name.len(), |n| n + start);
                let cylinder = name[start..end].parse().ok()?;
                if !(1..=16).contains(&cylinder) {
                    return None;
                }
                let kind = match (&name[..start], &name[end..]) {
                    ("cylinder", "misfires" | "misfirecount" | "misfirecounter")
                    | ("misfirecountcylinder", "") => Misfires,
                    ("injector", "correction" | "correctionfactor")
                    | ("injectorcorrection" | "injectorcorrectioncylinder", "")
                    | ("cylinder", "injectorcorrection") => InjectorCorrection,
                    _ => return None,
                };
                return Some((kind, Some(cylinder)));
            }
        };
        Some((kind, None))
    }

    pub(super) fn read(
        self,
        cylinder: Option<u8>,
        data: &EcuData,
        text: &str,
    ) -> Option<Measurement> {
        use Kind::*;
        let unit = crate::squeeze(&data.unit);
        let n = super::numeric(data, text)?;
        if n < 0.0 && !matches!(self, InjectorCorrection | Adaptation | Coolant) {
            return None;
        }
        let (value, unit) = match self {
            EngineOverheats | Misfires | FailedRegens | GearboxOverheats | LowVoltageEvents
            | ChargeCycles | FastCharges | Occurrences => (super::count(data, text)?, ""),
            RegenDistance | FirstMileage | LastMileage => (super::distance(data, text)?, "km"),
            RegenInterval => (super::hours(data, text)? * 60.0, "min"),
            PeakRpm | Rpm if matches!(unit.as_str(), "rpm" | "tr/min" | "r/min") => (n, "rpm"),
            Speed if matches!(unit.as_str(), "km/h" | "kph") => (n, "km/h"),
            Coolant if matches!(unit.as_str(), "°c" | "c") => (n, "°C"),
            CellSpread if unit == "v" => (n * 1000.0, "mV"),
            CellSpread if unit == "mv" => (n, "mV"),
            ChargingVoltage if unit == "v" => (n, "V"),
            ChargingVoltage if unit == "mv" => (n / 1000.0, "V"),
            TractionHealth | BatteryHealth | StarterHealth | OilDegradation | Ash | Soot
            | ClutchWear | Adaptation | Load
                if unit == "%" && n <= 100.0 =>
            {
                (n, "%")
            }
            Ash | Soot if matches!(unit.as_str(), "g" | "mg" | "ml" | "l") => (n, unit.as_str()),
            ClutchWear | Adaptation
                if matches!(unit.as_str(), "mm" | "ms" | "bar" | "kpa" | "nm") =>
            {
                (n, data.unit.trim())
            }
            InjectorCorrection
                if matches!(
                    unit.as_str(),
                    "mg/stroke"
                        | "mg/cycle"
                        | "mg/str"
                        | "mm³/stroke"
                        | "mm3/stroke"
                        | "mg"
                        | "ms"
                        | "%"
                ) =>
            {
                (n, data.unit.trim())
            }
            _ => return None,
        };
        value.is_finite().then(|| Measurement {
            kind: self,
            cylinder,
            value,
            unit: unit.into(),
        })
    }
}
