//! The Logs screen's history: what each day's driving added up to, from the
//! recorded readings. A day belongs to one VIN, or one unidentified connection.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use diag::obd;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{Result, text};

/// The PIDs needed during a recording.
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
    pub sampled_s: f64,
    pub speed_s: f64,
    pub fuel_s: f64,
    pub fuel_distance_km: f64,
    pub estimated_s: f64,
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
        self.sampled_s += seconds;
        if let Some(&speed) = values.get(&0x0D) {
            self.speed_s += seconds;
            self.distance_km += speed * seconds / 3600.0;
            if speed > 0.0 {
                self.driving_s += seconds;
            }
            self.max_speed_kmh = self.max_speed_kmh.max(speed);
        }
        if values.get(&0x0C).is_some_and(|&rpm| rpm > 0.0) {
            self.engine_s += seconds;
        }

        if let Some(rate) = fuel_rate(values) {
            self.fuel_s += seconds;
            if let Some(speed) = values.get(&13) {
                self.fuel_distance_km += speed * seconds / 3600.0;
            }
            if !values.contains_key(&0x5e) {
                self.estimated_s += seconds;
            }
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

type Days = BTreeMap<String, Day>;

impl Day {
    fn merge(&mut self, d: &Self) {
        self.distance_km += d.distance_km;
        self.driving_s += d.driving_s;
        self.engine_s += d.engine_s;
        self.max_speed_kmh = self.max_speed_kmh.max(d.max_speed_kmh);
        if let Some(fuel) = d.fuel_l {
            *self.fuel_l.get_or_insert(0.) += fuel;
        }
        self.sampled_s += d.sampled_s;
        self.speed_s += d.speed_s;
        self.fuel_s += d.fuel_s;
        self.fuel_distance_km += d.fuel_distance_km;
        self.estimated_s += d.estimated_s;
    }
}

#[derive(Default)]
struct Buffer {
    pending: Days,
    demo: Days,
    last: Option<Instant>,
}

#[derive(Default)]
pub struct Store {
    buffer: Mutex<Buffer>,
    writer: Mutex<()>,
    epoch: std::sync::OnceLock<u128>,
}

impl Store {
    fn add(
        &self,
        trip: &Trip,
        demo: bool,
        day: &str,
        seconds: f64,
        values: &BTreeMap<u8, f64>,
    ) -> bool {
        let mut buffer = self.buffer.lock().unwrap();
        if demo {
            buffer
                .demo
                .entry(format!("{day}|demo"))
                .or_default()
                .add(seconds, values);
            return false;
        }
        let source = if let Some(vin) = &trip.vin {
            format!("vin:{vin}")
        } else {
            let epoch = self.epoch.get_or_init(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            });
            format!("{epoch:x}-{}-{}", std::process::id(), trip.generation)
        };
        let key = format!("{day}|{source}");
        buffer.pending.entry(key).or_default().add(seconds, values);
        buffer
            .last
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(5))
    }
    fn delete(&self, path: &Path, key: &str) -> Result<()> {
        let _writer = self.writer.lock().map_err(text)?;
        let mut buffer = self.buffer.lock().map_err(text)?;
        if key.ends_with("|demo") {
            buffer.demo.remove(key);
        } else {
            update(path, |days| {
                days.remove(key);
            })?;
            buffer.pending.remove(key);
        }
        Ok(())
    }

    fn flush(&self, path: &Path) -> Result<()> {
        let _writer = self.writer.lock().map_err(text)?;
        let delta = std::mem::take(&mut self.buffer.lock().unwrap().pending);
        if delta.is_empty() {
            return Ok(());
        }
        let result = append(path, &delta);
        let mut buffer = self.buffer.lock().unwrap();
        if result.is_err() {
            for (key, d) in delta {
                buffer.pending.entry(key).or_default().merge(&d)
            }
        } else {
            buffer.last = Some(Instant::now())
        }
        result
    }
}

#[derive(Deserialize)]
pub struct Trip {
    pub generation: u64,
    pub vin: Option<String>,
}

impl Trip {
    pub fn matches(&self, generation: u64) -> bool {
        self.generation == generation
            && self.vin.as_ref().is_none_or(|vin| {
                vin.len() == 17
                    && vin
                        .bytes()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            })
    }
}

pub fn sample(
    app: &AppHandle,
    trip: &Trip,
    demo: bool,
    day: &str,
    seconds: f64,
    values: &BTreeMap<u8, f64>,
) -> bool {
    app.state::<Store>().add(trip, demo, day, seconds, values)
}

pub fn flush(app: &AppHandle) -> Result<()> {
    app.state::<Store>().flush(&path(app)?)
}

fn append(path: &Path, delta: &Days) -> Result<()> {
    update(path, |days| {
        for (key, d) in delta {
            days.entry(key.clone()).or_default().merge(d)
        }
    })
}

fn update(path: &Path, change: impl FnOnce(&mut Days)) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(text)?;
    }
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path.with_extension("lock"))
        .map_err(text)?;
    lock.lock().map_err(text)?;
    let mut days = load(path)?;
    change(&mut days);
    let partial = path.with_extension(format!(
        "{}.{}.partial",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let mut out = fs::File::create_new(&partial).map_err(text)?;
    let result = (|| {
        out.write_all(&serde_json::to_vec(&days).map_err(text)?)
            .map_err(text)?;
        out.sync_all().map_err(text)?;
        drop(out);
        fs::rename(&partial, path).map_err(text)
    })();
    if result.is_err() {
        let _ = fs::remove_file(partial);
    }
    result
}

#[tauri::command]
pub fn history(app: AppHandle) -> Result<Days> {
    flush(&app)?;
    let mut days = load(&path(&app)?)?;
    days.extend(app.state::<Store>().buffer.lock().unwrap().demo.clone());
    Ok(days)
}

#[tauri::command]
pub fn delete_day(app: AppHandle, key: String) -> Result<()> {
    app.state::<Store>().delete(&path(&app)?, &key)
}

#[tauri::command]
pub async fn save_trips(app: AppHandle, csv: String) -> Result<bool> {
    use tauri_plugin_dialog::DialogExt;
    let Some(file) = app
        .dialog()
        .file()
        .add_filter("CSV", &["csv"])
        .set_file_name("trips.csv")
        .blocking_save_file()
    else {
        return Ok(false);
    };
    fs::write(file.into_path().map_err(text)?, csv).map_err(text)?;
    Ok(true)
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
                sampled_s: 3600.,
                speed_s: 3600.,
                fuel_s: 3600.,
                fuel_distance_km: 60.,
                estimated_s: 0.,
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
    fn separates_demo_and_connections_and_retains_failed_flushes() {
        let folder = Folder::new("sources");
        let path = folder.0.join("history.json");
        let store = Store::default();
        for (id, demo) in [(1, false), (2, true), (3, false)] {
            store.add(
                &Trip {
                    generation: id,
                    vin: None,
                },
                demo,
                "2026-01-01",
                60.,
                &values(&[(13, 60.)]),
            );
        }
        fs::create_dir_all(&folder.0).unwrap();
        fs::write(&path, "bad").unwrap();
        assert!(store.flush(&path).is_err());
        fs::write(&path, "{}").unwrap();
        store.flush(&path).unwrap();
        let days = load(&path).unwrap();
        assert_eq!(days.len(), 2);
        assert!(days.values().all(|day| day.distance_km == 1.));
        assert_eq!(store.buffer.lock().unwrap().demo.len(), 1);
    }
    #[test]
    fn merges_connections_by_vin_and_deletes_saved_and_buffered_samples_for_only_one_car() {
        let folder = Folder::new("by-vin");
        let path = folder.0.join("history.json");
        let store = Store::default();
        let add = |generation, vin: &str| {
            let trip = Trip {
                generation,
                vin: Some(vin.into()),
            };
            assert!(trip.matches(generation));
            assert!(!trip.matches(generation + 1));
            store.add(&trip, false, "2026-01-01", 60., &values(&[(13, 60.)]));
        };
        add(1, "ZZZTEST0000000001");
        add(2, "ZZZTEST0000000002");
        store.flush(&path).unwrap();
        add(3, "ZZZTEST0000000001");
        store.flush(&path).unwrap();
        let key = "2026-01-01|vin:ZZZTEST0000000001";
        assert_eq!(load(&path).unwrap()[key].distance_km, 2.);
        add(3, "ZZZTEST0000000001");
        store.delete(&path, key).unwrap();
        store.flush(&path).unwrap();
        let days = load(&path).unwrap();
        assert_eq!(days.len(), 1);
        assert_eq!(days["2026-01-01|vin:ZZZTEST0000000002"].distance_km, 1.);
    }

    #[test]
    fn tracks_partial_coverage() {
        let mut d = Day::default();
        d.add(60., &values(&[(13, 60.), (94, 5.)]));
        d.add(60., &values(&[(13, 60.)]));
        d.add(60., &values(&[(94, 5.)]));
        assert_eq!(
            (d.sampled_s, d.speed_s, d.fuel_s, d.fuel_distance_km),
            (180., 120., 120., 1.)
        );
    }
    #[test]
    fn serializes_concurrent_writers() {
        let folder = Folder::new("concurrent");
        let path = folder.0.join("history.json");
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| record(&path, "day", 1., &values(&[(13, 20.)])).unwrap());
            }
        });
        assert_eq!(load(&path).unwrap()["day"].speed_s, 4.);
    }
    fn record(path: &Path, day: &str, seconds: f64, values: &BTreeMap<u8, f64>) -> Result<()> {
        let mut d = Day::default();
        d.add(seconds, values);
        append(path, &Days::from([(day.into(), d)]))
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
