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
    id: u16,
    unit: &'static str,
    /// The gauge's range.
    min: f64,
    max: f64,
}

/// A reading: values by PID, and why it couldn't be added to the history, if so.
#[derive(Debug, Serialize)]
pub struct Reading {
    values: BTreeMap<u16, f64>,
    problem: Option<String>,
    demo: bool,
    missing: Vec<u16>,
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
        let pids = on_session(state, app, Job::ReadOnly, |s| {
            let supported = match &selection {
                Some(choice) => {
                    s.select_dashboard_manufacturer(choice.generation, choice.manufacturer)
                }
                None => s.obd_pids(),
            }?;
            s.obd_signals(&supported)
        })?
        .into_iter()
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

/// Read vehicle counters with the gauges only while a trip is active.
#[tauri::command]
pub async fn obd_read(
    app: AppHandle,
    pids: Vec<u16>,
    day: String,
    trip: Option<history::Trip>,
) -> Result<Reading> {
    let (mut reading, due) = work(app.clone(), move |state, app| {
        let mut wanted = pids.clone();
        if let Some(trip) = &trip {
            wanted.extend(&trip.pids);
            wanted.extend(obd::TRIP_COUNTERS);
        }
        let (values, _) = on_session(state, app, Job::ReadOnly, |s| s.obd_read(&wanted))?;
        let generation = session(state)?.generation();
        let demo = state.adapter == SIMULATOR;
        let missing = pids
            .into_iter()
            .filter(|id| !values.contains_key(id))
            .collect();
        // A reconnect during the read must never put another car's data in this trip.
        let due = trip
            .filter(|trip| trip.matches(generation))
            .is_some_and(|trip| history::record(app, &trip, demo, &day, &values));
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
