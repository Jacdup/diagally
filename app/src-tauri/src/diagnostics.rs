//! The Diagnostics menu: the emissions ECUs' OBD fault codes, which need no
//! database; the faults of every ECU the scan found; and checks of a whole
//! system, such as air conditioning, on those ECUs (crate `systems`). Systems
//! come built in, and from JSON files in the user's systems folder; one there
//! replaces the built-in system of the same name. An ECU open in ECU Edit stays
//! open throughout.
//!
//! Nothing is kept here between commands: the UI holds each ECU's reading and
//! hands it back, so a check is plain repetition until the user stops it.

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use diag::db::{Fault, Protocol};
use diag::identification::{READ_BUDGET, VehicleInformation};
use diag::obd;
use diag::session::{Error, Session};
use serde::Serialize;
use systems::{Part, Reading, Report, System};
use tauri::{AppHandle, Manager};

use crate::{Job, NO_DATABASE, Result, card, on_session, recover, session, text, work};

/// The systems to choose from, and where more can be added.
#[derive(Debug, Serialize)]
pub struct Systems {
    systems: Vec<System>,
    /// The user's systems folder, one JSON file per system.
    folder: String,
    /// Files there that couldn't be used, and why.
    problems: Vec<String>,
}

/// One of the car's ECUs taking part in a system.
#[derive(Debug, Serialize)]
pub struct Taking {
    generation: u64,
    address: String,
    bus: Protocol,
    name: String,
    /// The name of its role, e.g. "Climate unit"; without one, it is read only
    /// for its VIN and faults.
    role: Option<String>,
}

fn folder(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("systems"))
}

#[tauri::command]
pub async fn vehicle_information(app: AppHandle) -> Result<VehicleInformation> {
    let deadline = Instant::now() + READ_BUDGET;
    work(app, move |state, app| {
        on_session(state, app, Job::ReadOnly, |session| {
            session.vehicle_information(deadline)
        })
    })
    .await
}

#[tauri::command]
pub async fn obd_faults(app: AppHandle) -> Result<obd::Faults> {
    work(app, |state, app| {
        on_session(state, app, Job::ReadOnly, Session::obd_faults)
    })
    .await
}

#[tauri::command]
pub async fn obd_readiness(app: AppHandle) -> Result<Vec<obd::Readiness>> {
    work(app, |state, app| {
        on_session(state, app, Job::ReadOnly, Session::readiness)
    })
    .await
}

#[tauri::command]
pub async fn clear_obd_faults(
    app: AppHandle,
    confirmation: String,
) -> Result<Vec<obd::ClearResult>> {
    work(app, move |state, app| {
        let (results, lost) = session(state)?.clear_obd(&confirmation).map_err(text)?;
        if lost {
            recover(state, app, Error::Adapter(diag::elm::Error::Desynchronized));
        }
        Ok(results)
    })
    .await
}

/// The faults of the ECU at `address` on `bus` that the last scan found, as
/// its definition decodes them.
#[tauri::command]
pub async fn read_ecu_faults(app: AppHandle, address: String, bus: Protocol) -> Result<Vec<Fault>> {
    with_ecu(app, address, bus, Job::Definition, Session::read_faults).await
}

#[tauri::command]
pub async fn clear_ecu_faults(app: AppHandle, address: String, bus: Protocol) -> Result<()> {
    with_ecu(app, address, bus, Job::Write, Session::clear_faults).await
}

async fn with_ecu<T: Send + 'static>(
    app: AppHandle,
    address: String,
    bus: Protocol,
    kind: Job,
    action: fn(&mut crate::DiagSession) -> std::result::Result<T, Error>,
) -> Result<T> {
    work(app, move |state, app| {
        let found = state
            .found()
            .iter()
            .find(|found| found.address == address && found.bus == bus)
            .cloned()
            .ok_or("Scan again: that ECU is gone")?;
        let (href, _) = found
            .definition
            .as_ref()
            .ok_or("No definition for this ECU")?;
        let db = state.db.as_mut().ok_or(NO_DATABASE)?;
        let file = db.ecu_file(href).map_err(text)?;
        on_session(state, app, kind, |session| {
            session.aside(|session| {
                session.open_found(file.clone(), &found)?;
                action(session)
            })
        })
    })
    .await
}

#[tauri::command]
pub fn list_systems(app: AppHandle) -> Systems {
    let mut systems = System::built_in();
    let mut problems = Vec::new();
    let folder = folder(&app);
    let mut files: Vec<PathBuf> = folder
        .as_ref()
        .and_then(|folder| fs::read_dir(folder).ok())
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    files.sort();
    for file in files {
        match fs::read_to_string(&file)
            .map_err(text)
            .and_then(|json| System::parse(&json))
        {
            Ok(system) => {
                systems.retain(|known| known.name != system.name);
                systems.push(system);
            }
            Err(problem) => problems.push(format!("{}: {problem}", file.display())),
        }
    }
    Systems {
        systems,
        folder: folder.map(|f| f.display().to_string()).unwrap_or_default(),
        problems,
    }
}

/// The ECUs taking part in `system`, those with a role first: every ECU with a
/// definition, including those picked by hand.
#[tauri::command]
pub async fn system_ecus(app: AppHandle, system: System) -> Result<Vec<Taking>> {
    work(app, move |state, _| {
        let db = state.db.as_ref().ok_or(NO_DATABASE)?;
        let generation = state.session.as_ref().ok_or("Not connected")?.generation();
        Ok(systems::participants(&system, &db.ecus, state.found())
            .into_iter()
            .map(|participant| Taking {
                generation,
                address: participant.found.address.clone(),
                bus: participant.found.bus,
                name: card(db, participant.found).name,
                role: participant.role.map(|role| role.name.clone()),
            })
            .collect())
    })
    .await
}

/// Reads the ECU at `address` on `bus` for `system`, everything the check needs
/// without a `previous` reading, else only the checks' values, into it.
#[tauri::command]
pub async fn read_system_ecu(
    app: AppHandle,
    system: System,
    address: String,
    bus: Protocol,
    generation: u64,
    previous: Option<Reading>,
) -> Result<Reading> {
    work(app, move |state, app| {
        if session(state)?.generation() != generation {
            return Err("Connection changed. Scan again.".into());
        }
        let db = state.db.as_ref().ok_or(NO_DATABASE)?;
        let participant = systems::participants(&system, &db.ecus, state.found())
            .into_iter()
            .find(|p| p.found.address == address && p.found.bus == bus)
            .ok_or("Scan again: that ECU is gone")?;
        let name = card(db, participant.found).name;
        let (href, role) = (participant.href.to_owned(), participant.role.cloned());
        let part = Part {
            ecu: match &role {
                Some(role) => format!("{} ({name})", role.name),
                None => name,
            },
            role: role.as_ref(),
            approximate: participant.approximate,
        };
        let found = participant.found.clone();
        let mut file = state
            .db
            .as_mut()
            .ok_or(NO_DATABASE)?
            .ecu_file(&href)
            .map_err(text)?;
        found.apply_can_route(&mut file);
        on_session(state, app, Job::Definition, |session| {
            session.aside(|session| {
                systems::read(
                    session,
                    file.clone(),
                    &system,
                    part.clone(),
                    previous.clone(),
                )
            })
        })
    })
    .await
}

/// Checkpoints, findings and the verdict, from what was read. Reads nothing.
#[tauri::command]
pub fn evaluate_system(system: System, readings: Vec<Reading>) -> Report {
    systems::evaluate(&system, &readings)
}

/// Keep the destination under the user's control, including overwrite confirmation.
#[tauri::command]
pub async fn save_diagnostics(app: AppHandle, html: String) -> Result<bool> {
    use tauri_plugin_dialog::DialogExt;

    let Some(file) = app
        .dialog()
        .file()
        .add_filter("HTML", &["html"])
        .set_file_name("diagally.html")
        .blocking_save_file()
    else {
        return Ok(false);
    };
    fs::write(file.into_path().map_err(text)?, html).map_err(text)?;
    Ok(true)
}
