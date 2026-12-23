//! The Logs screen's history: what each day's driving added up to, from the
//! recorded readings. A day belongs to one VIN, or one unidentified connection.

mod series;

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{Result, text};

/// Vehicle counters. Keep the odometer in integer tenths of a kilometre
/// so intermediate checkpoints cannot change a trip through rounding.
#[derive(Debug, Clone, Copy, Default)]
struct Counters {
    odometer: Option<u64>,
    since_clear: Option<u64>,
    runtime: Option<u64>,
}

impl Counters {
    fn read(values: &BTreeMap<u16, f64>) -> Self {
        let word = |id| values.get(&id).filter(|&&v| v < 65535.).map(|&v| v as u64);
        Self {
            odometer: values
                .get(&0xA6)
                .filter(|&&v| v < 429496729.5)
                .map(|v| (v * 10.).round() as u64),
            since_clear: word(0x31),
            runtime: word(0x1F),
        }
    }

    fn change(self, end: Self) -> Day {
        let distance = match self.odometer {
            Some(start) => end.odometer.and_then(|v| v.checked_sub(start)),
            None => self
                .since_clear
                .zip(end.since_clear)
                .and_then(|(start, v)| v.checked_sub(start))
                .map(|km| km * 10),
        };
        Day {
            readings: BTreeMap::new(),
            sample_bytes: 0,
            samples: vec![],
            distance_tenths_km: distance,
            engine_s: self
                .runtime
                .zip(end.runtime)
                .and_then(|(start, v)| v.checked_sub(start)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Range {
    unit: String,
    min: f64,
    max: f64,
    last: f64,
}

impl Range {
    fn sample(id: u16, value: f64) -> Self {
        Self {
            unit: diag::obd::unit(id).to_owned(),
            min: value,
            max: value,
            last: value,
        }
    }

    fn extend(&mut self, next: &Self) {
        self.min = self.min.min(next.min);
        self.max = self.max.max(next.max);
        self.last = next.last;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Day {
    #[serde(default)]
    sample_bytes: u64,
    #[serde(skip)]
    samples: Vec<series::Sample>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    readings: BTreeMap<u16, Range>,
    distance_tenths_km: Option<u64>,
    engine_s: Option<u64>,
}

impl Day {
    /// Return only the small fields needed by the table and CSV.
    fn summary(&self) -> Self {
        Self {
            distance_tenths_km: self.distance_tenths_km,
            engine_s: self.engine_s,
            readings: self.readings.clone(),
            samples: vec![],
            sample_bytes: self.sample_bytes,
        }
    }
}

pub fn path(app: &AppHandle) -> Result<PathBuf> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(text)?
        .join("vehicle-trips.json"))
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
type WriteFailures = BTreeMap<String, String>;

/// A failed append is temporary state, never part of the saved totals.
#[derive(Serialize)]
pub struct HistoryRow {
    #[serde(flatten)]
    day: Day,
    unsaved: bool,
}

// Missing or reset counters invalidate that total for the day. Never divide
// distance by runtime covering only part of the same day.
fn merge(days: &mut Days, key: String, mut delta: Day) {
    days.entry(key)
        .and_modify(|day| {
            day.samples.append(&mut delta.samples);
            day.distance_tenths_km = day
                .distance_tenths_km
                .zip(delta.distance_tenths_km)
                .map(|(a, b)| a + b);
            for (&id, range) in &delta.readings {
                day.readings
                    .entry(id)
                    .and_modify(|r| r.extend(range))
                    .or_insert_with(|| range.clone());
            }
            day.engine_s = day.engine_s.zip(delta.engine_s).map(|(a, b)| a + b);
        })
        .or_insert(delta);
}

#[derive(Clone, Copy)]
enum DistanceSource {
    Odometer,
    SinceClear,
}

struct Baseline {
    generation: u64,
    key: String,
    source: DistanceSource,
    sampling: bool,
    counters: Counters,
}

#[derive(Default)]
struct Buffer {
    previous: Option<Baseline>,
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
    fn add(&self, trip: &Trip, demo: bool, day: &str, values: &BTreeMap<u16, f64>) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.add_at(trip, demo, day, values, now)
    }

    fn add_at(
        &self,
        trip: &Trip,
        demo: bool,
        day: &str,
        values: &BTreeMap<u16, f64>,
        now: u64,
    ) -> bool {
        let mut buffer = self.buffer.lock().unwrap();
        let source = if demo {
            "demo".to_owned()
        } else if let Some(vin) = &trip.vin {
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
        let mut counters = Counters::read(values);
        // A new recording, connection or deletion establishes a fresh baseline.
        // The interval that crosses midnight belongs to the day it ends on.
        let previous = buffer.previous.take().filter(|last| {
            !trip.start
                && last.generation == trip.generation
                && last.key.split_once('|').is_some_and(|(_, id)| id == source)
        });
        let distance = match &previous {
            Some(last) => last.source,
            None if counters.odometer.is_some() => DistanceSource::Odometer,
            None => DistanceSource::SinceClear,
        };
        match distance {
            DistanceSource::Odometer => counters.since_clear = None,
            DistanceSource::SinceClear => counters.odometer = None,
        }
        buffer.previous = Some(Baseline {
            generation: trip.generation,
            key: key.clone(),
            source: distance,
            sampling: !trip.pids.is_empty(),
            counters,
        });
        let selected: BTreeMap<_, _> = trip
            .pids
            .iter()
            .filter_map(|&id| Some((id, *values.get(&id)?)))
            .collect();
        if previous.is_none() && selected.is_empty() {
            return false;
        }
        let mut change = previous
            .as_ref()
            .map_or(counters, |last| last.counters)
            .change(counters);
        if !trip.pids.is_empty() {
            for (&id, &value) in &selected {
                change.readings.insert(id, Range::sample(id, value));
            }
            let start = previous.is_none_or(|last| last.key != key || !last.sampling);
            change.samples.push(series::Sample(now, start, selected));
        }
        if demo {
            merge(&mut buffer.demo, key, change);
            return false;
        }
        merge(&mut buffer.pending, key, change);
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
            let _lock = update(path, |days| days.remove(key).is_some())?;
            buffer.pending.remove(key);
            if let Err(error) = fs::remove_file(series::path(path, key))
                && error.kind() != ErrorKind::NotFound
            {
                return Err(text(error));
            }
        }
        if buffer
            .previous
            .as_ref()
            .is_some_and(|previous| previous.key == key)
        {
            buffer.previous = None;
        }
        Ok(())
    }

    fn flush(&self, path: &Path) -> Result<()> {
        let mut failures = self.flush_pending(path)?;
        // Only a failure on the current recording should stop the sampler.
        if let Some(current) = &self.buffer.lock().map_err(text)?.previous
            && let Some(error) = failures.remove(&current.key)
        {
            return Err(error);
        }
        Ok(())
    }

    fn flush_pending(&self, path: &Path) -> Result<WriteFailures> {
        let _writer = self.writer.lock().map_err(text)?;
        let mut delta = std::mem::take(&mut self.buffer.lock().unwrap().pending);
        if delta.is_empty() {
            return Ok(WriteFailures::new());
        }
        let result = append(path, &delta);
        let mut buffer = self.buffer.lock().unwrap();
        // If the summary itself failed, no new offsets were committed.
        if let Ok(failures) = &result {
            delta.retain(|key, _| failures.contains_key(key));
            // A table or graph refresh can flush before the sampler. Let its
            // next read report a failure on the active day immediately.
            buffer.last = buffer
                .previous
                .as_ref()
                .is_none_or(|current| !failures.contains_key(&current.key))
                .then(Instant::now);
        }
        if !delta.is_empty() {
            // Samples received during the failed write are newer.
            let newer = std::mem::replace(&mut buffer.pending, delta);
            for (key, d) in newer {
                merge(&mut buffer.pending, key, d);
            }
        }
        result
    }

    fn history(&self, path: &Path) -> Result<BTreeMap<String, HistoryRow>> {
        let failures = self.flush_pending(path)?;
        let mut days = load(path)?;
        for (key, day) in &self.buffer.lock().map_err(text)?.demo {
            days.insert(key.clone(), day.summary());
        }
        Ok(days
            .into_iter()
            .map(|(key, day)| {
                let unsaved = failures.contains_key(&key);
                (key, HistoryRow { day, unsaved })
            })
            .collect())
    }
}

#[derive(Deserialize)]
pub struct Trip {
    #[serde(default)]
    pub pids: Vec<u16>,
    pub generation: u64,
    #[serde(default)]
    start: bool,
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

pub fn record(
    app: &AppHandle,
    trip: &Trip,
    demo: bool,
    day: &str,
    values: &BTreeMap<u16, f64>,
) -> bool {
    app.state::<Store>().add(trip, demo, day, values)
}

pub fn flush(app: &AppHandle) -> Result<()> {
    app.state::<Store>().flush(&path(app)?)
}

fn append(path: &Path, delta: &Days) -> Result<WriteFailures> {
    let mut failures = WriteFailures::new();
    update(path, |days| {
        for (key, d) in delta {
            let bytes = days.get(key).map_or(0, |day| day.sample_bytes);
            let end = match series::append(path, key, bytes, &d.samples) {
                Ok(end) => end,
                Err(error) => {
                    failures.insert(key.clone(), error);
                    continue;
                }
            };
            merge(days, key.clone(), d.summary());
            days.get_mut(key).unwrap().sample_bytes = end;
        }
        failures.len() < delta.len()
    })?;
    Ok(failures)
}

// Only publish a new summary if the callback changed it. The caller can
// keep the lock until associated sample files are removed.
fn update(path: &Path, change: impl FnOnce(&mut Days) -> bool) -> Result<fs::File> {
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
    if !change(&mut days) {
        return Ok(lock);
    }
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
    result.map(|()| lock)
}

#[tauri::command]
pub async fn flush_trips(app: AppHandle) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || flush(&app))
        .await
        .map_err(text)?
}

#[tauri::command]
pub fn history(app: AppHandle) -> Result<BTreeMap<String, HistoryRow>> {
    app.state::<Store>().history(&path(&app)?)
}

#[tauri::command]
pub async fn trip_samples(app: AppHandle, key: String, id: u16) -> Result<Vec<series::Point>> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Store>().points(&path(&app)?, &key, id)
    })
    .await
    .map_err(text)?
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

    fn values(pairs: &[(u16, f64)]) -> BTreeMap<u16, f64> {
        pairs.iter().copied().collect()
    }

    #[test]
    fn starts_a_new_line_when_a_value_is_added_back_and_keeps_days_separate() {
        let folder = Folder::new("changed-columns");
        let path = folder.0.join("history.json");
        let store = Store::default();
        let mut trip = Trip {
            generation: 1,
            vin: None,
            start: false,
            pids: vec![],
        };
        for (time, day, selected) in [
            (1000, "first", false),
            (2000, "first", true),
            (3000, "first", false),
            (4000, "first", true),
            (5000, "next", true),
        ] {
            trip.pids = if selected { vec![94] } else { vec![] };
            store.add_at(
                &trip,
                true,
                day,
                &values(&[(94, 2.), (0x1f, time as f64 / 1000.)]),
                time,
            );
        }
        assert_eq!(
            store.points(&path, "first|demo", 94).unwrap(),
            vec![(2000, 2., true), (4000, 2., true)]
        );
        assert_eq!(
            store.points(&path, "next|demo", 94).unwrap(),
            vec![(5000, 2., true)]
        );
        assert_eq!(
            store.buffer.lock().unwrap().demo["first|demo"].engine_s,
            Some(3)
        );
    }

    #[test]
    fn saves_samples_separately_and_retries_from_the_last_committed_offset() {
        let folder = Folder::new("sample-retry");
        let path = folder.0.join("history.json");
        let store = Store::default();
        let mut trip = Trip {
            generation: 4,
            vin: Some("ZZZTEST0000000001".into()),
            start: true,
            pids: vec![94],
        };
        let key = "day|vin:ZZZTEST0000000001";
        store.add_at(&trip, false, "day", &values(&[(94, 6.), (13, 50.)]), 1000);
        store.flush(&path).unwrap();
        let file = series::path(&path, key);
        fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap()
            .write_all(b"incomplete")
            .unwrap();
        trip.start = false;
        for (time, row) in [
            (2000, values(&[(94, 8.)])),
            (3000, values(&[(13, 22.)])),
            (4000, values(&[(94, 7.)])),
        ] {
            store.add_at(&trip, false, "day", &row, time);
        }
        store.flush(&path).unwrap();
        let reopened = Store::default();
        assert_eq!(
            reopened.points(&path, key, 94).unwrap(),
            vec![(1000, 6., true), (2000, 8., false), (4000, 7., true)]
        );
        assert!(reopened.points(&path, key, 13).unwrap().is_empty());
        assert!(reopened.points(&path, "day|demo", 94).unwrap().is_empty());
        reopened.delete(&path, key).unwrap();
        assert!(!file.exists());
        assert!(reopened.points(&path, key, 94).unwrap().is_empty());
    }

    #[test]
    fn isolates_missing_and_truncated_recordings_and_retries_only_the_failed_day() {
        for missing in [true, false] {
            let folder = Folder::new("damaged-recording");
            let path = folder.0.join("history.json");
            let store = Store::default();
            let trip = Trip {
                generation: 1,
                vin: Some("ZZZTEST0000000001".into()),
                start: true,
                pids: vec![94],
            };
            let add = |day, time, value| {
                store.add_at(&trip, false, day, &values(&[(94, value)]), time);
            };
            let damaged = "first|vin:ZZZTEST0000000001";
            let healthy = "second|vin:ZZZTEST0000000001";
            add("first", 1000, 1.);
            store.flush(&path).unwrap();
            let file = series::path(&path, damaged);
            let original = fs::read(&file).unwrap();
            if missing {
                fs::remove_file(&file).unwrap();
            } else {
                fs::write(&file, &original[..3]).unwrap();
            }
            add("first", 2000, 2.);
            assert!(store.flush(&path).is_err());
            let rows = store.history(&path).unwrap();
            assert!(rows[damaged].unsaved);
            assert_eq!(rows[damaged].day.readings[&94].last, 1.);
            add("second", 3000, 3.);
            store.flush(&path).unwrap();
            let rows = store.history(&path).unwrap();
            assert!(rows[damaged].unsaved);
            assert!(!rows[healthy].unsaved);
            let days = load(&path).unwrap();
            assert_eq!(days[damaged].readings[&94].last, 1.);
            assert_eq!(days[healthy].readings[&94].last, 3.);
            assert!(store.points(&path, damaged, 94).is_err());
            assert_eq!(
                store.points(&path, healthy, 94).unwrap(),
                [(3000, 3., true)]
            );

            if missing {
                fs::write(&file, original).unwrap();
                store.flush(&path).unwrap();
                assert_eq!(
                    store.points(&path, damaged, 94).unwrap(),
                    [(1000, 1., true), (2000, 2., true)]
                );
            } else {
                store.delete(&path, damaged).unwrap();
                add("first", 4000, 4.);
                store.flush(&path).unwrap();
                assert_eq!(
                    store.points(&path, damaged, 94).unwrap(),
                    [(4000, 4., true)]
                );
            }
            assert!(!store.history(&path).unwrap()[damaged].unsaved);
            assert_eq!(
                store.points(&path, healthy, 94).unwrap(),
                [(3000, 3., true)]
            );
        }
    }

    #[test]
    fn keeps_demo_samples_in_memory_and_splits_recordings() {
        let store = Store::default();
        let trip = Trip {
            generation: 4,
            vin: None,
            start: true,
            pids: vec![94],
        };
        let path = Folder::new("demo-trace").0.join("history.json");
        for time in [1000, 2000] {
            store.add_at(&trip, true, "day", &values(&[(94, 4.)]), time);
        }
        store.flush(&path).unwrap();
        assert!(!path.exists());
        assert_eq!(
            store.points(&path, "day|demo", 94).unwrap(),
            vec![(1000, 4., true), (2000, 4., true)]
        );
        store.delete(&path, "day|demo").unwrap();
        assert!(store.points(&path, "day|demo", 94).unwrap().is_empty());
    }

    #[test]
    fn records_only_selected_fields_across_flushes_and_reads_old_days() {
        let folder = Folder::new("readings");
        let path = folder.0.join("history.json");
        let store = Store::default();
        let trip = Trip {
            generation: 9,
            vin: None,
            start: false,
            pids: vec![0x167, 0x51],
        };
        for temp in [105., 85., 95.] {
            store.add(
                &trip,
                false,
                "day",
                &values(&[(0x167, temp), (0x51, 1.), (13, 100.)]),
            );
            store.flush(&path).unwrap();
        }
        let days = load(&path).unwrap();
        let day = days.values().next().unwrap();
        assert_eq!(
            day.readings[&0x167],
            Range {
                unit: "\u{b0}C".into(),
                min: 85.,
                max: 105.,
                last: 95.
            }
        );
        assert_eq!(day.readings.len(), 2);
        assert_eq!(day.engine_s, None);
        let old: Day = serde_json::from_str(r#"{"distance_tenths_km":10,"engine_s":4}"#).unwrap();
        assert!(old.readings.is_empty());
    }

    #[test]
    fn uses_only_vehicle_counters_regardless_of_poll_frequency_or_speed() {
        let counters = |km, seconds, speed| {
            Counters::read(&values(&[(0xa6, km), (0x1f, seconds), (13, speed)]))
        };
        let a = counters(1000.1, 10., 90.);
        let b = counters(1001.5, 100., 0.);
        let c = counters(1010.2, 610., 150.);
        let mut days = Days::new();
        merge(&mut days, "day".into(), a.change(b));
        merge(&mut days, "day".into(), b.change(c));
        assert_eq!(days["day"], a.change(c));
        assert_eq!(days["day"].distance_tenths_km, Some(101));
        assert_eq!(days["day"].engine_s, Some(600));
    }

    #[test]
    fn never_infers_missing_or_reset_counters_from_speed_or_fuel_rate() {
        let a = Counters::read(&values(&[(0x31, 30.), (0x1f, 500.)]));
        let b = Counters::read(&values(&[(0x31, 35.), (0x1f, 2.)]));
        assert_eq!(
            a.change(b),
            Day {
                readings: BTreeMap::new(),
                sample_bytes: 0,
                samples: vec![],
                distance_tenths_km: Some(50),
                engine_s: None
            }
        );
        assert_eq!(b.change(a).distance_tenths_km, None);
        let rates = Counters::read(&values(&[(13, 100.), (94, 8.)]));
        assert_eq!(
            a.change(rates),
            Day {
                readings: BTreeMap::new(),
                sample_bytes: 0,
                samples: vec![],
                distance_tenths_km: None,
                engine_s: None
            }
        );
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
    fn keeps_one_distance_source_across_midnight_and_excludes_stopped_time() {
        let store = Store::default();
        let add = |day, start, values: &[(u16, f64)]| {
            let trip = Trip {
                pids: vec![],
                generation: 1,
                vin: None,
                start,
            };
            store.add(&trip, true, day, &values.iter().copied().collect());
        };
        add("2026-01-01", true, &[(0x31, 20.), (0x1f, 50.)]);
        add(
            "2026-01-02",
            false,
            &[(0x31, 21.), (0xa6, 500.5), (0x1f, 60.)],
        );
        add(
            "2026-01-02",
            false,
            &[(0x31, 21.), (0xa6, 500.9), (0x1f, 70.)],
        );
        add("2026-01-02", true, &[(0xa6, 506.), (0x1f, 500.)]);
        add("2026-01-02", false, &[(0xa6, 506.5), (0x1f, 550.)]);
        let buffer = store.buffer.lock().unwrap();
        assert_eq!(buffer.demo.len(), 1);
        assert_eq!(
            buffer.demo["2026-01-02|demo"],
            Day {
                readings: BTreeMap::new(),
                sample_bytes: 0,
                samples: vec![],
                distance_tenths_km: Some(15),
                engine_s: Some(70)
            }
        );
    }

    #[test]
    fn recovers_the_same_odometer_after_a_gap_even_when_the_other_counter_keeps_reporting() {
        let store = Store::default();
        let trip = Trip {
            pids: vec![],
            generation: 1,
            vin: None,
            start: false,
        };
        let add = |day, pairs: &[(u16, f64)]| {
            store.add(&trip, true, day, &values(pairs));
        };
        add("day1", &[(0xa6, 500.), (0x31, 1.)]);
        add("day1", &[(0x31, 2.)]);
        add("day1", &[(0xa6, 502.), (0x31, 3.)]);
        add("day2", &[(0xa6, 502.5), (0x31, 4.)]);
        let buffer = store.buffer.lock().unwrap();
        assert_eq!(buffer.demo["day1|demo"].distance_tenths_km, None);
        assert_eq!(buffer.demo["day2|demo"].distance_tenths_km, Some(5));
    }

    #[test]
    fn separates_demo_and_connections_and_retains_failed_flushes() {
        let folder = Folder::new("sources");
        let path = folder.0.join("history.json");
        let store = Store::default();
        for (generation, demo) in [(1, false), (2, true), (3, false)] {
            let trip = Trip {
                pids: vec![],
                generation,
                vin: None,
                start: false,
            };
            store.add(&trip, demo, "2026-01-01", &values(&[(0x31, 10.)]));
            store.add(&trip, demo, "2026-01-01", &values(&[(0x31, 11.)]));
        }
        fs::create_dir_all(&folder.0).unwrap();
        fs::write(&path, "bad").unwrap();
        assert!(store.flush(&path).is_err());
        fs::write(&path, "{}").unwrap();
        store.flush(&path).unwrap();
        let days = load(&path).unwrap();
        assert_eq!(days.len(), 2);
        assert!(days.values().all(|day| day.distance_tenths_km == Some(10)));
        assert_eq!(store.buffer.lock().unwrap().demo.len(), 1);
    }
    #[test]
    fn merges_connections_by_vin_and_deletes_saved_and_buffered_samples_for_only_one_car() {
        let folder = Folder::new("by-vin");
        let path = folder.0.join("history.json");
        let store = Store::default();
        let add = |generation, vin: &str| {
            let trip = Trip {
                pids: vec![],
                generation,
                vin: Some(vin.into()),
                start: true,
            };
            assert!(trip.matches(generation));
            assert!(!trip.matches(generation + 1));
            store.add(&trip, false, "2026-01-01", &values(&[(0x31, 0.)]));
            store.add(
                &Trip {
                    start: false,
                    ..trip
                },
                false,
                "2026-01-01",
                &values(&[(0x31, 1.)]),
            );
        };
        add(1, "ZZZTEST0000000001");
        add(2, "ZZZTEST0000000002");
        store.flush(&path).unwrap();
        add(3, "ZZZTEST0000000001");
        store.flush(&path).unwrap();
        let key = "2026-01-01|vin:ZZZTEST0000000001";
        assert_eq!(load(&path).unwrap()[key].distance_tenths_km, Some(20));
        add(3, "ZZZTEST0000000001");
        store.delete(&path, key).unwrap();
        store.flush(&path).unwrap();
        let days = load(&path).unwrap();
        assert_eq!(days.len(), 1);
        assert_eq!(
            days["2026-01-01|vin:ZZZTEST0000000002"].distance_tenths_km,
            Some(10)
        );
    }

    #[test]
    fn serializes_concurrent_writers() {
        let folder = Folder::new("concurrent");
        let path = folder.0.join("history.json");
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| record(&path, "day", 1).unwrap());
            }
        });
        assert_eq!(load(&path).unwrap()["day"].engine_s, Some(4));
    }
    fn record(path: &Path, day: &str, seconds: u64) -> Result<()> {
        let d = Day {
            readings: BTreeMap::new(),
            sample_bytes: 0,
            samples: vec![],
            distance_tenths_km: None,
            engine_s: Some(seconds),
        };
        append(path, &Days::from([(day.into(), d)])).map(drop)
    }

    #[test]
    fn never_overwrites_a_history_it_cannot_read() {
        let folder = Folder::new("history-unreadable");
        let path = folder.0.join("history.json");
        fs::create_dir_all(&folder.0).unwrap();
        fs::write(&path, "{ not json").unwrap();
        assert!(record(&path, "2026-12-13", 1).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ not json");
    }
}
