//! The Dashboards screen: the OBD values the car supports, read over and over
//! for gauges and for the trip recorder.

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
    manufacturers: &'static [obd::Manufacturer],
}

#[derive(serde::Deserialize)]
pub struct ManufacturerSelection {
    generation: u64,
    manufacturer: obd::Manufacturer,
}

/// The values the car supports.
#[tauri::command]
pub async fn obd_pids(
    app: AppHandle,
    selection: Option<ManufacturerSelection>,
) -> Result<Supported> {
    work(app, move |state, app| {
        let supported = on_session(state, app, Job::ReadOnly, |s| match &selection {
            Some(choice) => s.select_dashboard_manufacturer(choice.generation, choice.manufacturer),
            None => s.obd_pids(),
        })?;
        let pids = obd::dashboard_pids()
            .filter(|pid| pid.id != obd::FUEL_TYPE && supported.contains(&pid.id))
            .map(|pid| ObdPid {
                id: pid.id,
                unit: pid.unit,
                min: pid.min,
                max: pid.max,
            })
            .collect();
        let session = session(state)?;
        Ok(Supported {
            manufacturers: session.dashboard_manufacturers(),
            generation: session.generation(),
            pids,
        })
    })
    .await
}

/// Reads `pids`, and what the history needs, adding the reading to `day`, the
/// UI's local date, if the last one came less than `GAP` before.
#[tauri::command]
pub async fn obd_read(
    app: AppHandle,
    pids: Vec<u8>,
    day: String,
    trip: Option<history::Trip>,
) -> Result<Reading> {
    let (mut reading, due) = work(app.clone(), move |state, app| {
        let mut wanted = pids.clone();
        if trip.is_some() {
            wanted.extend(history::NEEDS);
        }
        let (values, elapsed) = on_session(state, app, Job::ReadOnly, |s| s.obd_read(&wanted))?;
        let generation = session(state)?.generation();
        let demo = state.adapter == SIMULATOR;
        let missing = pids
            .into_iter()
            .filter(|id| !values.contains_key(id))
            .collect();
        // A reconnect during the read must never put another car's data in this trip.
        let due = trip
            .filter(|trip| trip.matches(generation))
            .zip(elapsed)
            .is_some_and(|(trip, elapsed)| {
                history::sample(app, &trip, demo, &day, elapsed.as_secs_f64(), &values)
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
