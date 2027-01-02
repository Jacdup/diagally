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

use diag::db::{Addressing, EcuFile, FaultList, Obd, Protocol};
use diag::identification::{READ_BUDGET, VehicleInformation};
use diag::obd;
use diag::session::{Error, Found, Session};
use serde::Serialize;
use serde_json::json;
use systems::{Part, Reading, Report, System};
use tauri::{AppHandle, Manager};

use crate::{
    Job, NO_DATABASE, Result, card, logged_session, on_session, recover, scan_log, session, text,
    work,
};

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
    coverage_address: String,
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
pub async fn vehicle_information(
    app: AppHandle,
    webview: tauri::Webview,
    progress: Option<tauri::ipc::JavaScriptChannelId>,
) -> Result<VehicleInformation> {
    let progress = progress.map(|id| id.channel_on(webview));
    let started = Instant::now();
    let deadline = started + READ_BUDGET;
    work(app, move |state, app| {
        let first = std::cell::Cell::new(None);
        logged_session(
            state,
            app,
            Job::ReadOnly,
            "identification",
            |session| {
                first.set(None);
                let result = session.vehicle_information_with_progress(deadline, |info| {
                    if first.get().is_none() {
                        first.set(Some(started.elapsed().as_millis()));
                    }
                    if let Some(channel) = &progress {
                        let _ = channel.send(Some(info.clone()));
                    }
                });
                if result.is_err()
                    && let Some(channel) = &progress
                {
                    // Recovery may open a different car before this command retries.
                    let _ = channel.send(None);
                }
                result
            },
            |info| {
                json!({
                    "result": info.map(scan_log::identification),
                    "first_result_ms": first.get(),
                    "total_ms": started.elapsed().as_millis(),
                    "budget_elapsed": Instant::now() >= deadline,
                })
            },
        )
    })
    .await
}

#[tauri::command]
pub async fn inspection_counters(app: AppHandle) -> Result<obd::InspectionCounters> {
    work(app, |state, app| {
        logged_session(
            state,
            app,
            Job::ReadOnly,
            "inspection",
            Session::inspection_counters,
            |result| json!(result.map(scan_log::inspection)),
        )
    })
    .await
}

#[tauri::command]
pub async fn obd_faults(app: AppHandle) -> Result<obd::Faults> {
    work(app, |state, app| {
        logged_session(
            state,
            app,
            Job::ReadOnly,
            "obd_faults",
            Session::obd_faults,
            |report| json!(report.map(scan_log::faults)),
        )
    })
    .await
}

#[tauri::command]
pub async fn obd_readiness(app: AppHandle) -> Result<Vec<obd::Readiness>> {
    work(app, |state, app| {
        logged_session(
            state,
            app,
            Job::ReadOnly,
            "readiness",
            Session::readiness,
            |rows| {
                json!(rows.map(|rows| json!({
                    "units": rows.len(),
                    "with_lamp": rows.iter().filter(|r| r.lamp.is_some()).count(),
                })))
            },
        )
    })
    .await
}

#[tauri::command]
pub async fn clear_obd_faults(
    app: AppHandle,
    confirmation: String,
) -> Result<Vec<obd::ClearResult>> {
    work(app, move |state, app| {
        // The initiating OBD panel resets its own scan and displays the
        // per-unit outcomes. Its clear also invalidates individual ECU permits.
        state.fault_clears = Default::default();
        let (results, lost) =
            session(state)?
                .clear_obd(&confirmation)
                .map_err(|error| match error {
                    Error::Adapter(diag::elm::Error::UnverifiedTarget) => {
                        "Read the faults again before clearing.".to_owned()
                    }
                    other => text(other),
                })?;
        if lost {
            recover(state, app, Error::Adapter(diag::elm::Error::Desynchronized));
        }
        Ok(results)
    })
    .await
}

#[derive(Serialize)]
pub struct EcuReading {
    #[serde(flatten)]
    list: FaultList,
    history_key: Option<String>,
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
    pending: Vec<Pending>,
}

impl FaultClears {
    fn preview(
        &mut self,
        list: FaultList,
        target: Option<Target>,
        history_key: Option<String>,
    ) -> EcuReading {
        // Clearing affects the entire unit, including records missing from a
        // truncated reply. Keep the evidence but withhold the clear permit.
        let confirmation = target
            .filter(|_| list.complete && !list.faults.is_empty())
            .map(|target| self.issue(target));
        EcuReading {
            list,
            history_key,
            confirmation,
        }
    }

    fn forget(&mut self, address: &str, bus: Protocol) {
        self.pending
            .retain(|p| p.target.found.address != address || p.target.found.bus != bus);
    }

    fn issue(&mut self, target: Target) -> String {
        static NEXT: AtomicU64 = AtomicU64::new(1);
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
        token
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
            return Err("Clearing needs Write Mode.".into());
        }
        if pending.target != *current || pending.issued.elapsed() >= Duration::from_secs(300) {
            return Err(stale.into());
        }
        Ok(())
    }
}

fn resolve(
    state: &mut crate::State,
    address: &str,
    bus: Protocol,
) -> Result<(EcuFile, Option<Target>)> {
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
    let generation = session(state)?.generation();
    let db = state.db.as_mut().ok_or(NO_DATABASE)?;
    let file = db.ecu_file(href).map_err(text)?;
    Ok(routed_definition(generation, found, file))
}

fn routed_definition(
    generation: u64,
    found: Found,
    mut file: EcuFile,
) -> (EcuFile, Option<Target>) {
    found.apply_can_route(&mut file);
    let target = file
        .fault_clear_request()
        .ok()
        .filter(|request| request.first() == Some(&0x14))
        .map(|request| Target {
            generation,
            found,
            route: file.obd.clone(),
            request,
        });
    (file, target)
}

#[tauri::command]
pub async fn read_ecu_faults(app: AppHandle, address: String, bus: Protocol) -> Result<EcuReading> {
    work(app, move |state, app| {
        state.fault_clears.forget(&address, bus);
        let (file, target) = resolve(state, &address, bus)?;
        let (list, history_key) = logged_session(
            state,
            app,
            Job::Definition,
            "ecu_faults",
            |session| {
                session.aside(|session| {
                    session.open(file.clone())?;
                    let list = session.read_fault_list()?;
                    Ok((list, session.fault_history_key(&address, bus, &file)))
                })
            },
            |result| {
                json!({
                    "address": address, "bus": bus,
                    "codes": result.map(|(list, _)| list.faults.len()),
                    "complete": result.map(|(list, _)| list.complete),
                })
            },
        )?;
        Ok(state.fault_clears.preview(list, target, history_key))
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
        let (file, target) = resolve(state, &address, bus)?;
        let current = target.ok_or("This control unit cannot be cleared.")?;
        let expert = state.write_mode.is_some() && session(state)?.expert;
        state
            .fault_clears
            .consume(expert, &current, &confirmation)?;
        on_session(state, app, Job::Write, |session| {
            session.aside(|session| {
                session.open_found(file.clone(), &current.found)?;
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
        let session = state.session.as_ref().ok_or("Not connected")?;
        let generation = session.generation();
        Ok(systems::session_participants(&system, &db.ecus, session)
            .into_iter()
            .map(|participant| Taking {
                generation,
                address: participant.found.address.clone(),
                coverage_address: participant.representative.address.clone(),
                bus: participant.found.bus,
                name: if system.inspection {
                    Addressing::builtin()
                        .names
                        .get(&participant.found.address)
                        .map(|(_, description)| description.clone())
                        .unwrap_or_else(|| card(db, participant.found).name)
                } else {
                    card(db, participant.found).name
                },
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
        let session = state.session.as_ref().ok_or("Not connected")?;
        if session.generation() != generation {
            return Err("Connection changed. Scan again.".into());
        }
        let db = state.db.as_ref().ok_or(NO_DATABASE)?;
        let participant = systems::session_participants(&system, &db.ecus, session)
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
    use diag::db::Match;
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
    fn a_separate_write_retires_clear_permits_until_another_complete_read() {
        let mut db = diag::db::Database::empty();
        db.ecus.insert(
            "body.json".into(),
            diag::db::EcuEntry {
                name: "Body".into(),
                group: "Body".into(),
                protocol: Protocol::Can,
                address: "26".into(),
                projects: vec![],
                autoidents: vec![],
            },
        );
        let mut state = crate::State::default();
        let mut session = state.new_session(Box::new(diag::sim::Simulator::new(db)));
        session.expert = true;
        let standard = session.obd_faults().unwrap();
        let generation = session.generation();
        let target = || Target {
            generation,
            ..example(Match::Exact)
        };
        let preview = |clears: &mut FaultClears, complete| {
            let list = FaultList {
                faults: vec![[("DTC".into(), "0001".into())].into()],
                complete,
            };
            clears.preview(list, Some(target()), None).confirmation
        };
        let old = preview(&mut state.fault_clears, true).unwrap();
        let file = EcuFile::from_json(
            br#"{"ecuname":"Body","devices":[],"requests":[],"data":{},
            "obd":{"protocol":"CAN","funcaddr":"26","send_id":"745","recv_id":"765"}}"#,
        )
        .unwrap();
        session.open(file).unwrap();
        session.send_command(&[0x22, 0xf1, 0x90]).unwrap();
        state.session = Some(session);
        assert!(!state.retire_fault_previews());
        assert_eq!(state.fault_clears.pending.len(), 1);
        crate::session(&mut state)
            .unwrap()
            .send_command(&[0x14, 0xff, 0xff, 0xff])
            .unwrap();
        assert!(state.retire_fault_previews());
        assert!(
            crate::session(&mut state)
                .unwrap()
                .clear_obd(&standard.confirmation)
                .is_err()
        );
        assert!(state.fault_clears.consume(true, &target(), &old).is_err());
        assert!(preview(&mut state.fault_clears, false).is_none());
        let fresh = preview(&mut state.fault_clears, true).unwrap();
        state.fault_clears.consume(true, &target(), &fresh).unwrap();
    }

    #[test]
    fn a_truncated_preview_shows_returned_codes_but_cannot_authorise_clearing() {
        let file = EcuFile::from_json(
            br#"{
            "devices": [], "data": {"DTC": {}},
            "requests": [{"name": "ReadDTC", "shiftbytescount": 1,
                "receivebyte_dataitems": {"DTC": {"firstbyte": 3}}}]
        }"#,
        )
        .unwrap();
        let request = file.fault_read_request().unwrap();
        let mut clears = FaultClears::default();
        for (reply, complete, count) in [
            (&[0x57, 2, 0x41][..], false, 1),
            (&[0x57, 1], false, 0),
            (&[0x57, 0], true, 0),
            (&[0x57, 1, 0x41], true, 1),
        ] {
            let list = file.decode_fault_list(request, reply).unwrap();
            let preview = clears.preview(list, Some(example(Match::Exact)), None);
            let json = serde_json::to_value(&preview).unwrap();
            assert_eq!(json["complete"], complete);
            assert_eq!(json["faults"].as_array().unwrap().len(), count);
            assert_eq!(preview.confirmation.is_some(), complete && count > 0);
        }
        assert_eq!(clears.pending.len(), 1);
    }

    #[test]
    fn confirms_the_route_used_for_the_fault_read_even_for_manual_definitions() {
        use diag::session::CanRoute;
        let mut clears = FaultClears::default();
        for matched in [
            Match::Closest,
            Match::Chosen,
            Match::Tested {
                answered: 3,
                reads: 3,
            },
        ] {
            let mut found = example(matched).found;
            found.can_route = Some(CanRoute {
                tx: "701".into(),
                rx: "709".into(),
            });
            let file=EcuFile::from_json(br#"{"devices":[],"requests":[{"name":"ClearDiagnosticInformation.All","sentbytes":"14FFFFFF"}],"data":{},"obd":{"protocol":"CAN","funcaddr":"02"}}"#).unwrap();
            let (read, target) = routed_definition(1, found, file);
            let target = target.unwrap();
            assert_eq!(read.obd.address, "01");
            assert_eq!(read.obd.send_id, "701");
            assert_eq!(target.route, read.obd);
            let token = clears.issue(target);
            assert!(
                clears
                    .consume(true, &example(Match::Exact), &token)
                    .is_err()
            );
            let token = clears.issue(example(matched));
            clears.consume(true, &example(matched), &token).unwrap();
        }
    }

    #[test]
    fn rejects_stale_changed_non_expert_and_replayed_clears_before_opening_the_ecu() {
        let mut clears = FaultClears::default();
        let exact = || example(Match::Exact);
        let mut changed = [exact(), exact(), exact(), exact(), exact()];
        changed[0].generation += 1;
        changed[1].found.definition = Some(("other".into(), Match::Exact));
        changed[2].route.send_id = "123".into();
        changed[3].request.push(0);
        changed[4].found.address = "02".into();
        for current in changed {
            let token = clears.issue(exact());
            assert!(clears.consume(true, &current, &token).is_err());
        }
        let token = clears.issue(exact());
        assert!(clears.consume(false, &exact(), &token).is_err());
        assert!(clears.consume(true, &exact(), &token).is_err());
        let token = clears.issue(exact());
        clears.pending[0].issued -= Duration::from_secs(301);
        assert!(clears.consume(true, &exact(), &token).is_err());
        let token = clears.issue(exact());
        clears.forget("01", Protocol::Can);
        assert!(clears.consume(true, &exact(), &token).is_err());
        let token = clears.issue(exact());
        clears.consume(true, &exact(), &token).unwrap();
        assert!(clears.consume(true, &exact(), &token).is_err());
    }
}
