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

use diag::db::{Fault, Protocol};
use diag::obd;
use diag::session::{self, Error};
use serde::Serialize;
use systems::{Part, Reading, Report, System};
use tauri::{AppHandle, Manager};

use crate::{Job, NO_DATABASE, Result, card, obd_ecus, obd_link, on_session, text, work};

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

/// The emissions ECUs' OBD fault codes, and which of the engine's monitors
/// have run.
#[tauri::command]
pub async fn obd_faults(app: AppHandle) -> Result<obd::Faults> {
    work(app, |state, app| {
        let link = obd_link(state, app)?;
        let ecus = obd_ecus(state, app, &link)?;
        on_session(state, app, Job::ReadOnly, |session| {
            session
                .run_on_adapter(|adapter| obd::faults(adapter, &link, &ecus).map_err(Error::from))
        })
    })
    .await
}

/// Clears the emissions ECUs' OBD fault codes, in Expert mode only: the
/// engine's monitors go back to not ready, which fails an emissions inspection
/// until they have run.
#[tauri::command]
pub async fn clear_obd_faults(app: AppHandle) -> Result<()> {
    work(app, |state, app| {
        session::allowed(&[obd::CLEAR], state.expert).map_err(text)?;
        let link = obd_link(state, app)?;
        let ecus = obd_ecus(state, app, &link)?;
        on_session(state, app, Job::Write, |session| {
            session.run_on_adapter(|adapter| obd::clear(adapter, &link, &ecus).map_err(Error::from))
        })
    })
    .await
}

/// The faults of the ECU at `address` on `bus` that the last scan found, as
/// its definition decodes them.
#[tauri::command]
pub async fn read_ecu_faults(app: AppHandle, address: String, bus: Protocol) -> Result<Vec<Fault>> {
    work(app, move |state, app| {
        let href = state
            .found
            .iter()
            .find(|found| found.address == address && found.bus == bus)
            .and_then(|found| found.definition.as_ref())
            .map(|(href, _)| href.clone())
            .ok_or("Scan again: that ECU is gone")?;
        let db = state.db.as_mut().ok_or(NO_DATABASE)?;
        let file = db.ecu_file(&href).map_err(text)?;
        on_session(state, app, Job::ReadOnly, |session| {
            session.aside(|session| {
                session.open(file.clone())?;
                session.read_faults()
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
        Ok(systems::participants(&system, &db.ecus, &state.found)
            .into_iter()
            .map(|participant| Taking {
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
    previous: Option<Reading>,
) -> Result<Reading> {
    work(app, move |state, app| {
        let db = state.db.as_ref().ok_or(NO_DATABASE)?;
        let participant = systems::participants(&system, &db.ecus, &state.found)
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
        let file = state
            .db
            .as_mut()
            .ok_or(NO_DATABASE)?
            .ecu_file(&href)
            .map_err(text)?;
        on_session(state, app, Job::ReadOnly, |session| {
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
