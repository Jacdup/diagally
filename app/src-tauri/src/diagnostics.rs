//! The Diagnostics menu: checks of a whole system, such as air conditioning, on
//! the ECUs the scan found (crate `systems`). Systems come built in, and from
//! JSON files in the user's systems folder; one there replaces the built-in
//! system of the same name.
//!
//! Nothing is kept here between commands: the UI holds each ECU's reading and
//! hands it back, so a check is plain repetition until the user stops it.

use std::fs;
use std::path::PathBuf;

use diag::db::{Match, Protocol};
use diag::session::Found;
use serde::Serialize;
use systems::{Part, Reading, Report, Role, System};
use tauri::{AppHandle, Manager};

use crate::{Result, State, card, on_session, text, work};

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

/// The ECUs taking part in `system`: those with a role first, in the system's
/// order, then the rest of the ECUs with a definition.
#[tauri::command]
pub async fn system_ecus(app: AppHandle, system: System) -> Result<Vec<Taking>> {
    work(app, move |state, _| {
        let db = state.db.as_ref().ok_or("Not connected")?;
        let mut taking = taking_part(state, &system)?;
        taking.sort_by_key(|(_, role)| {
            role.map_or(usize::MAX, |role| {
                system.ecus.iter().position(|r| r == role).unwrap_or(0)
            })
        });
        Ok(taking
            .into_iter()
            .map(|(found, role)| Taking {
                address: found.address.clone(),
                bus: found.bus,
                name: card(db, found).name,
                role: role.map(|role| role.name.clone()),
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
        let (found, role) = taking_part(state, &system)?
            .into_iter()
            .find(|(found, _)| found.address == address && found.bus == bus)
            .map(|(found, role)| (found.clone(), role.cloned()))
            .ok_or("Scan again: that ECU is gone")?;
        let (href, matched) = found
            .definition
            .clone()
            .ok_or("No definition for this ECU")?;
        let db = state.db.as_mut().ok_or("Not connected")?;
        let name = card(db, &found).name;
        let part = Part {
            ecu: match &role {
                Some(role) => format!("{} ({name})", role.name),
                None => name,
            },
            role: role.as_ref(),
            approximate: match matched {
                Match::Closest => true,
                Match::Tested { answered, reads } => answered < reads,
                Match::Exact | Match::Chosen => false,
            },
        };
        let file = db.ecu_file(&href).map_err(text)?;
        on_session(state, app, true, |session| {
            systems::read(
                session,
                file.clone(),
                &system,
                part.clone(),
                previous.clone(),
            )
        })
    })
    .await
}

/// Checkpoints, findings and the verdict, from what was read. Reads nothing.
#[tauri::command]
pub fn evaluate_system(system: System, readings: Vec<Reading>) -> Report {
    systems::evaluate(&system, &readings)
}

/// The scanned ECUs with a definition, and the role each takes in `system`.
fn taking_part<'a>(
    state: &'a State,
    system: &'a System,
) -> Result<Vec<(&'a Found, Option<&'a Role>)>> {
    let db = state.db.as_ref().ok_or("Not connected")?;
    let defined: Vec<(&Found, String)> = state
        .found
        .iter()
        .filter_map(|found| {
            let entry = db.ecus.get(&found.definition.as_ref()?.0)?;
            Some((found, format!("{} {}", entry.group, entry.name)))
        })
        .collect();
    let named: Vec<(&str, &str)> = defined
        .iter()
        .map(|(found, name)| (found.address.as_str(), name.as_str()))
        .collect();
    let roles = systems::roles(system, &named);
    Ok(defined
        .into_iter()
        .map(|(found, _)| found)
        .zip(roles)
        .collect())
}
