//! The Diagnostics menu: the emissions ECUs' OBD fault codes, which need no
//! database; the faults of every ECU the scan found; and checks of a whole
//! system, such as air conditioning, on those ECUs (crate `systems`). Systems
//! come built in, and from JSON files in the user's systems folder; one there
//! replaces the built-in system of the same name. An ECU open in ECU Edit stays
//! open throughout.
//!
//! System checks keep their readings in the UI. Clear confirmations stay with the connection.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use diag::db::{EcuFile, Fault, Match, Obd, Protocol};
use diag::identification::{READ_BUDGET, VehicleInformation};
use diag::obd;
use diag::session::{Error, Found, Session};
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

#[derive(Serialize)]
pub struct EcuReading {
    faults: Vec<Fault>,
    confirmation: Option<String>,
}

#[derive(PartialEq)]
struct Target {
    generation: u64,
    found: Found,
    route: Obd,
    request: Vec<u8>,
}

struct Pending {
    target: Target,
    token: String,
    issued: Instant,
}

#[derive(Default)]
pub struct FaultClears {
    // An exact match restored from a saved car is not evidence about this connection.
    pub live_scan: bool,
    pending: Vec<Pending>,
}

impl FaultClears {
    fn forget(&mut self, address: &str, bus: Protocol) {
        self.pending
            .retain(|p| p.target.found.address != address || p.target.found.bus != bus);
    }

    fn issue(&mut self, target: Target) -> Option<String> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        if !self.live_scan || !matches!(target.found.definition, Some((_, Match::Exact))) {
            return None;
        }
        let token = format!(
            "ecu-{}-{}",
            target.generation,
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        self.pending.push(Pending {
            target,
            token: token.clone(),
            issued: Instant::now(),
        });
        Some(token)
    }

    fn consume(&mut self, expert: bool, current: &Target, token: &str) -> Result<()> {
        let stale = "Read the faults again before clearing.";
        let index = self
            .pending
            .iter()
            .position(|p| p.token == token)
            .ok_or(stale)?;
        let pending = self.pending.swap_remove(index);
        if !expert {
            return Err("Clearing needs Expert mode.".into());
        }
        if !self.live_scan
            || !matches!(current.found.definition, Some((_, Match::Exact)))
            || pending.target != *current
            || pending.issued.elapsed() >= Duration::from_secs(300)
        {
            return Err(stale.into());
        }
        Ok(())
    }
}

fn resolve(state: &mut crate::State, address: &str, bus: Protocol) -> Result<(Found, EcuFile)> {
    let found = state
        .found()
        .iter()
        .find(|f| f.address == address && f.bus == bus)
        .cloned()
        .ok_or("Scan again: that ECU is gone")?;
    let (href, _) = found
        .definition
        .as_ref()
        .ok_or("No definition for this ECU")?;
    let mut file = state
        .db
        .as_mut()
        .ok_or(NO_DATABASE)?
        .ecu_file(href)
        .map_err(text)?;
    found.apply_can_route(&mut file);
    Ok((found, file))
}

fn target(generation: u64, found: Found, file: &EcuFile) -> Option<Target> {
    let request = file.fault_clear_request().ok()?;
    if request.first() != Some(&0x14)
        || file.obd.protocol != found.bus
        || !file.obd.address.eq_ignore_ascii_case(&found.address)
    {
        return None;
    }
    Some(Target {
        generation,
        found,
        route: file.obd.clone(),
        request,
    })
}

#[tauri::command]
pub async fn read_ecu_faults(app: AppHandle, address: String, bus: Protocol) -> Result<EcuReading> {
    work(app, move |state, app| {
        state.fault_clears.forget(&address, bus);
        let (found, file) = resolve(state, &address, bus)?;
        let faults = on_session(state, app, Job::Definition, |session| {
            session.aside(|session| {
                session.open(file.clone())?;
                session.read_faults()
            })
        })?;
        let confirmation = if faults.is_empty() {
            None
        } else {
            target(session(state)?.generation(), found, &file)
                .and_then(|target| state.fault_clears.issue(target))
        };
        Ok(EcuReading {
            faults,
            confirmation,
        })
    })
    .await
}

#[tauri::command]
pub async fn clear_ecu_faults(
    app: AppHandle,
    address: String,
    bus: Protocol,
    confirmation: String,
) -> Result<()> {
    work(app, move |state, app| {
        let (found, file) = resolve(state, &address, bus)?;
        let current = target(session(state)?.generation(), found, &file)
            .ok_or("This control unit cannot be cleared.")?;
        let expert = state.expert && session(state)?.expert;
        state
            .fault_clears
            .consume(expert, &current, &confirmation)?;
        on_session(state, app, Job::Write, |session| {
            session.aside(|session| {
                session.open(file.clone())?;
                session.clear_faults()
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

#[cfg(test)]
mod tests {
    use super::*;
    fn example(matched: Match) -> Target {
        Target {
            generation: 1,
            found: Found {
                address: "01".into(),
                bus: Protocol::Can,
                ident: Default::default(),
                definition: Some(("example".into(), matched)),
                can_route: None,
            },
            route: Obd::default(),
            request: vec![0x14, 0xff, 0],
        }
    }

    #[test]
    fn only_live_exact_matches_can_confirm_a_clear() {
        let mut clears = FaultClears::default();
        assert!(clears.issue(example(Match::Exact)).is_none());
        clears.live_scan = true;
        for m in [
            Match::Closest,
            Match::Chosen,
            Match::Tested {
                answered: 3,
                reads: 3,
            },
        ] {
            assert!(clears.issue(example(m)).is_none());
            let token = clears.issue(example(Match::Exact)).unwrap();
            assert!(clears.consume(true, &example(m), &token).is_err());
        }
    }

    #[test]
    fn rejects_stale_changed_non_expert_and_replayed_clears_before_opening_the_ecu() {
        let mut clears = FaultClears {
            live_scan: true,
            ..Default::default()
        };
        let exact = || example(Match::Exact);
        let mut changed = [exact(), exact(), exact(), exact(), exact()];
        changed[0].generation += 1;
        changed[1].found.definition = Some(("other".into(), Match::Exact));
        changed[2].route.send_id = "123".into();
        changed[3].request.push(0);
        changed[4].found.address = "02".into();
        for current in changed {
            let token = clears.issue(exact()).unwrap();
            assert!(clears.consume(true, &current, &token).is_err());
        }
        let token = clears.issue(exact()).unwrap();
        assert!(clears.consume(false, &exact(), &token).is_err());
        assert!(clears.consume(true, &exact(), &token).is_err());
        let token = clears.issue(exact()).unwrap();
        clears.pending[0].issued -= Duration::from_secs(301);
        assert!(clears.consume(true, &exact(), &token).is_err());
        let token = clears.issue(exact()).unwrap();
        clears.forget("01", Protocol::Can);
        assert!(clears.consume(true, &exact(), &token).is_err());
        let token = clears.issue(exact()).unwrap();
        clears.consume(true, &exact(), &token).unwrap();
        assert!(clears.consume(true, &exact(), &token).is_err());
    }
}
