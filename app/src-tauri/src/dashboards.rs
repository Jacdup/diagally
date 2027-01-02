//! The Dashboards screen: the OBD values the car supports, read over and over
//! for gauges and for the trip recorder.

use std::collections::BTreeMap;

use diag::obd;
use serde::Serialize;
use serde_json::json;
use tauri::AppHandle;

use crate::{Job, Result, SIMULATOR, history, logged_session, on_session, session, work};

fn supply_voltage(reply: &str) -> Option<f64> {
    let value: f64 = reply.trim().strip_suffix('V')?.trim().parse().ok()?;
    (value.is_finite() && value >= 0.0).then_some(value)
}

/// A fixed adapter status query. Opening Overview must not start vehicle discovery.
#[tauri::command]
pub async fn battery_voltage(app: AppHandle) -> Result<Option<f64>> {
    work(app, |state, app| {
        if state.adapter == SIMULATOR {
            return Ok(None);
        }
        on_session(state, app, Job::ReadOnly, |s| {
            s.run_on_adapter(|adapter| match adapter.command("ATRV") {
                Ok(reply) => Ok(supply_voltage(&reply)),
                Err(error) if error.requires_reconnect() => Err(error.into()),
                Err(_) => Ok(None),
            })
        })
    })
    .await
}

#[test]
fn supply_voltage_requires_one_finite_voltage_reading() {
    assert_eq!(supply_voltage(" 12.6 V\r"), Some(12.6));
    assert_eq!(supply_voltage("0.0V"), Some(0.0));
    for reply in ["?", "NO DATA", "12.3", "NaNV", "-1V", "11V\n12V"] {
        assert_eq!(supply_voltage(reply), None);
    }
}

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
        let pids = logged_session(
            state,
            app,
            Job::ReadOnly,
            "dashboard_support",
            |s| {
                let supported = match &selection {
                    Some(choice) => {
                        s.select_dashboard_manufacturer(choice.generation, choice.manufacturer)
                    }
                    None => s.obd_pids(),
                }?;
                s.obd_signals(&supported)
            },
            |pids| json!({"signals": pids.map(Vec::len)}),
        )?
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
        let (values, _) = logged_session(
            state,
            app,
            Job::ReadOnly,
            "sample",
            |s| s.obd_read(&wanted),
            |reading| {
                json!({
                    "requested": wanted,
                    "returned": reading.map(|(values, _)| values.keys().collect::<Vec<_>>()),
                })
            },
        )?;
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
