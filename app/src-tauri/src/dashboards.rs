//! The Dashboards screen: the OBD values the car supports, read over and over
//! while it is open, each reading added to the day's history (`history`).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use diag::obd;
use diag::session::Error;
use serde::Serialize;
use tauri::AppHandle;

use crate::{Job, Result, history, on_session, work};

/// Longest gap between readings still counted as driving: a longer one, as
/// when Dashboards was closed or the adapter lost, adds nothing to the history.
const GAP: Duration = Duration::from_secs(5);

/// A value a gauge can show.
#[derive(Debug, Serialize)]
pub struct ObdPid {
    id: u8,
    unit: &'static str,
    /// The gauge's range.
    min: f64,
    max: f64,
}

/// A reading: values by PID, and why it couldn't be added to the history, if so.
#[derive(Debug, Serialize)]
pub struct Reading {
    values: BTreeMap<u8, f64>,
    problem: Option<String>,
}

/// The values the car supports, finding the bus its engine answers OBD on the
/// first time.
#[tauri::command]
pub async fn obd_pids(app: AppHandle) -> Result<Vec<ObdPid>> {
    work(app, |state, app| {
        // A new dashboard: the time before it wasn't driving it saw.
        state.obd_read_at = None;
        let link = match state.obd.clone() {
            Some(link) => link,
            None => on_session(state, app, Job::ReadOnly, |session| {
                session.run_on_adapter(|adapter| obd::connect(adapter).map_err(Error::from))
            })?,
        };
        let pids = obd::PIDS
            .iter()
            .filter(|pid| pid.id != obd::FUEL_TYPE && link.supported.contains(&pid.id))
            .map(|pid| ObdPid {
                id: pid.id,
                unit: pid.unit,
                min: pid.min,
                max: pid.max,
            })
            .collect();
        state.obd = Some(link);
        Ok(pids)
    })
    .await
}

/// Reads `pids`, and what the history needs, adding the reading to `day`, the
/// UI's local date, if the last one came less than `GAP` before.
#[tauri::command]
pub async fn obd_read(app: AppHandle, pids: Vec<u8>, day: String) -> Result<Reading> {
    work(app, move |state, app| {
        let link = state.obd.clone().ok_or("Open Dashboards again")?;
        let wanted: Vec<u8> = pids.iter().chain(&history::NEEDS).copied().collect();
        let values = on_session(state, app, Job::ReadOnly, |session| {
            session
                .run_on_adapter(|adapter| obd::read(adapter, &link, &wanted).map_err(Error::from))
        })?;
        let now = Instant::now();
        let since = state
            .obd_read_at
            .replace(now)
            .map(|at| now - at)
            .filter(|since| *since < GAP);
        let problem = since.and_then(|since| {
            history::path(app)
                .and_then(|path| history::record(&path, &day, since.as_secs_f64(), &values))
                .err()
        });
        Ok(Reading { values, problem })
    })
    .await
}
