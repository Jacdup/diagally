//! The Logs screen's history: what each day's driving added up to, from the
//! OBD values Dashboards read while open. One small JSON file, a day an entry.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use diag::obd;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{Result, text};

/// The PIDs the history adds up, read with whatever Dashboards shows.
pub const NEEDS: [u8; 5] = [0x0C, 0x0D, 0x10, obd::FUEL_TYPE, 0x5E];

/// Petrol's fuel type code (ISO 15031-5), mass of air burnt per mass of fuel,
/// and density in g/L: they turn air flow into fuel used where the engine
/// doesn't report its fuel rate. A diesel's air-fuel ratio varies, so it can't.
const PETROL: f64 = 1.0;
const PETROL_AIR_FUEL_RATIO: f64 = 14.7;
const PETROL_DENSITY: f64 = 745.0;

/// A day's driving, in metric units. Days written before a field was added
/// read it as zero.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    pub distance_km: f64,
    /// `None` while fuel use couldn't be told, as on diesels that don't report
    /// their fuel rate.
    pub fuel_l: Option<f64>,
    /// Time moving.
    pub driving_s: f64,
    /// Time with the engine running.
    pub engine_s: f64,
    pub max_speed_kmh: f64,
}

impl Day {
    /// Adds `seconds` spent at `values`, by PID.
    pub fn add(&mut self, seconds: f64, values: &BTreeMap<u8, f64>) {
        let speed = values.get(&0x0D).copied().unwrap_or(0.0);
        self.distance_km += speed * seconds / 3600.0;
        if speed > 0.0 {
            self.driving_s += seconds;
        }
        if values.get(&0x0C).is_some_and(|&rpm| rpm > 0.0) {
            self.engine_s += seconds;
        }
        self.max_speed_kmh = self.max_speed_kmh.max(speed);
        if let Some(rate) = fuel_rate(values) {
            *self.fuel_l.get_or_insert(0.0) += rate * seconds / 3600.0;
        }
    }
}

/// Fuel used, in L/h: as the engine reports it, else from its air flow (g/s)
/// if it runs on petrol.
fn fuel_rate(values: &BTreeMap<u8, f64>) -> Option<f64> {
    values.get(&0x5E).copied().or_else(|| {
        let air = values.get(&0x10)?;
        let petrol = values.get(&obd::FUEL_TYPE) == Some(&PETROL);
        petrol.then(|| air / PETROL_AIR_FUEL_RATIO / PETROL_DENSITY * 3600.0)
    })
}

pub fn path(app: &AppHandle) -> Result<PathBuf> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(text)?
        .join("history.json"))
}

/// The days recorded, by local date (YYYY-MM-DD). Nothing recorded yet is no error.
fn load(path: &Path) -> Result<BTreeMap<String, Day>> {
    match fs::read(path) {
        Ok(json) => serde_json::from_slice(&json)
            .map_err(|e| format!("The history in {} can't be read: {e}", path.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(text(e)),
    }
}

/// Adds `seconds` spent at `values` to `day`. A history that can't be read is
/// left as it is, for the user to recover.
pub fn record(path: &Path, day: &str, seconds: f64, values: &BTreeMap<u8, f64>) -> Result<()> {
    let mut days = load(path)?;
    days.entry(day.to_owned()).or_default().add(seconds, values);
    let json = serde_json::to_vec_pretty(&days).map_err(text)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(text)?;
    }
    // Written whole beside it, then put in its place: a crash mid-write can't
    // lose the days recorded before.
    let partial = path.with_extension("json.partial");
    fs::write(&partial, json).map_err(text)?;
    fs::rename(partial, path).map_err(text)
}

#[tauri::command]
pub fn history(app: AppHandle) -> Result<BTreeMap<String, Day>> {
    load(&path(&app)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: &[(u8, f64)]) -> BTreeMap<u8, f64> {
        pairs.iter().copied().collect()
    }

    #[test]
    fn adds_up_an_hour_at_steady_speed() {
        let mut day = Day::default();
        day.add(
            3600.0,
            &values(&[(0x0D, 60.0), (0x0C, 2000.0), (0x5E, 6.0)]),
        );
        assert_eq!(
            day,
            Day {
                distance_km: 60.0,
                fuel_l: Some(6.0),
                driving_s: 3600.0,
                engine_s: 3600.0,
                max_speed_kmh: 60.0,
            }
        );
    }

    #[test]
    fn counts_idling_as_engine_time_only() {
        let mut day = Day::default();
        day.add(60.0, &values(&[(0x0D, 0.0), (0x0C, 800.0)]));
        assert_eq!(
            (day.driving_s, day.engine_s, day.distance_km),
            (0.0, 60.0, 0.0)
        );
    }

    #[test]
    fn estimates_petrol_from_air_flow() {
        let mut day = Day::default();
        let litre_an_hour = PETROL_AIR_FUEL_RATIO * PETROL_DENSITY / 3600.0;
        day.add(
            3600.0,
            &values(&[(0x10, litre_an_hour), (obd::FUEL_TYPE, PETROL)]),
        );
        assert!((day.fuel_l.unwrap() - 1.0).abs() < 1e-9, "{day:?}");
    }

    #[test]
    fn leaves_fuel_unknown_without_a_rate_or_petrol() {
        let mut day = Day::default();
        let diesel = 4.0;
        day.add(
            60.0,
            &values(&[(0x0D, 50.0), (0x10, 20.0), (obd::FUEL_TYPE, diesel)]),
        );
        day.add(60.0, &values(&[(0x0D, 50.0), (0x10, 20.0)]));
        assert_eq!(day.fuel_l, None);
    }

    #[test]
    fn keeps_the_top_speed() {
        let mut day = Day::default();
        for speed in [60.0, 90.0, 30.0] {
            day.add(1.0, &values(&[(0x0D, speed)]));
        }
        assert_eq!(day.max_speed_kmh, 90.0);
    }

    /// A folder of its own for each test, gone afterwards.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("diagally-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn records_each_day_apart() {
        let folder = Folder::new("history-days");
        let path = folder.0.join("history.json");
        let driving = values(&[(0x0D, 36.0)]);
        record(&path, "2026-12-13", 100.0, &driving).unwrap();
        record(&path, "2026-12-13", 100.0, &driving).unwrap();
        record(&path, "2026-12-14", 50.0, &driving).unwrap();
        let days = load(&path).unwrap();
        assert_eq!(days["2026-12-13"].distance_km, 2.0);
        assert_eq!(days["2026-12-14"].distance_km, 0.5);
        assert!(!path.with_extension("json.partial").exists());
    }

    #[test]
    fn never_overwrites_a_history_it_cannot_read() {
        let folder = Folder::new("history-unreadable");
        let path = folder.0.join("history.json");
        fs::create_dir_all(&folder.0).unwrap();
        fs::write(&path, "{ not json").unwrap();
        assert!(record(&path, "2026-12-13", 1.0, &values(&[(0x0D, 50.0)])).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ not json");
    }

    #[test]
    fn reads_days_written_before_a_field_was_added() {
        let days: BTreeMap<String, Day> =
            serde_json::from_str(r#"{"2026-12-13": {"distance_km": 12.5}}"#).unwrap();
        assert_eq!(days["2026-12-13"].distance_km, 12.5);
        assert_eq!(days["2026-12-13"].fuel_l, None);
    }
}
