//! The Dashboards screen: the OBD values the car supports, read over and over
//! while it is open, each reading added to the day's history (`history`).

use std::collections::BTreeMap;

use diag::obd;
use serde::Serialize;
use tauri::AppHandle;

use crate::{Job, Result, SIMULATOR, history, on_session, session, work};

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
    demo: bool,
    missing: Vec<u8>,
    generation: u64,
}

#[derive(Serialize)]
pub struct Supported {
    generation: u64,
    pids: Vec<ObdPid>,
    can_try_swift: bool,
}

/// The values the car supports.
#[tauri::command]
pub async fn obd_pids(app: AppHandle, swift_generation: Option<u64>) -> Result<Supported> {
    work(app, move |state, app| {
        let supported = on_session(state, app, Job::ReadOnly, |s| {
            if let Some(generation) = swift_generation {
                s.enable_swift(generation)?;
            }
            s.obd_pids()
        })?;
        let pids = obd::PIDS
            .iter()
            .filter(|pid| pid.id != obd::FUEL_TYPE && supported.contains(&pid.id))
            .map(|pid| ObdPid {
                id: pid.id,
                unit: pid.unit,
                min: pid.min,
                max: pid.max,
            })
            .collect();
        Ok(Supported {
            can_try_swift: session(state)?.can_try_swift(),
            generation: session(state)?.generation(),
            pids,
        })
    })
    .await
}

/// Reads `pids`, and what the history needs, adding the reading to `day`, the
/// UI's local date, if the last one came less than `GAP` before.
#[tauri::command]
pub async fn obd_read(app: AppHandle, pids: Vec<u8>, day: String) -> Result<Reading> {
    let (mut reading, due) = work(app.clone(), move |state, app| {
        let wanted: Vec<_> = pids.iter().chain(&history::NEEDS).copied().collect();
        let (values, elapsed) = on_session(state, app, Job::ReadOnly, |s| s.obd_read(&wanted))?;
        let generation = session(state)?.generation();
        let demo = state.adapter == SIMULATOR;
        let missing = pids
            .into_iter()
            .filter(|id| !values.contains_key(id))
            .collect();
        let due = elapsed.is_some_and(|elapsed| {
            history::sample(app, generation, demo, &day, elapsed.as_secs_f64(), &values)
        });
        Ok((
            Reading {
                values,
                problem: None,
                missing,
                demo,
                generation,
            },
            due,
        ))
    })
    .await?;
    if due {
        reading.problem = tauri::async_runtime::spawn_blocking(move || history::flush(&app))
            .await
            .map_err(crate::text)?
            .err();
    }
    Ok(reading)
}
