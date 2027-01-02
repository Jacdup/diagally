//! diagally's desktop app: the window, and the commands its UI calls the
//! diagnostics core with. Adapter work runs on a worker thread, one command at
//! a time.

// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod authoring;
mod backup;
mod dashboards;
mod diagnostics;
mod history;
mod plugin_windows;
mod recording;
mod scan_log;
mod sniffer;
mod utilities;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use diag::db::{Addressing, AutoIdent, Database, EcuFile, FaultList, Layout, Match, Protocol};
use diag::doip::{self, Doip};
use diag::elm::{self, Elm, SessionLog};
use diag::session::{self, Adapter, Error, Found, RequestValues, ScreenLog, Session, Stage};
use diag::sim::Simulator;
use diag::transport::{self, SerialPortType};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

/// The adapter choice that works without hardware: a simulated vehicle.
const SIMULATOR: &str = "Simulator";
/// ELM327 adapters' usual serial speed; others are tried after it.
const BAUD_RATE: u32 = 38400;
/// How long cars on Ethernet get to answer: gateways wait up to half a second.
const DISCOVERY_WAIT: Duration = Duration::from_secs(1);

type Result<T> = std::result::Result<T, String>;
type DiagSession = Session<Box<dyn Adapter + Send>>;

/// What a command says when the adapter was lost and is back.
const RECONNECTED: &str = "Adapter reconnected. Check the result before repeating the last action.";
/// What a command needing ECU definitions says without them.
const NO_DATABASE: &str = "Choose an ECU database in ECU Edit first.";

/// Remembered between runs. Write Mode isn't: it starts off every time.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// A serial port, "<ip>:<port>" for WiFi, "<ip>:13400" for a car's DoIP
    /// gateway, or the simulator.
    adapter: String,
    /// Path of ecu.zip.
    database: String,
    /// Last successful speed per serial port.
    baud_rates: BTreeMap<String, u32>,
    profiles: BTreeMap<String, Profile>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
struct Profile {
    ethernet: bool,
    manual: bool,
    tls: bool,
    kind: String,
    prompt_ms: u16,
    host_frames: bool,
    dsr_dtr: bool,
    timeout_ms: u16,
    second: bool,
    speed: u32,
    rts_cts: bool,
}

impl Profile {
    fn timeout(&self) -> Result<Option<Duration>> {
        match self.timeout_ms {
            0 => Ok(None),
            1..=30000 => Ok(Some(Duration::from_millis(self.timeout_ms.into()))),
            _ => Err("Invalid timeout".into()),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct CarDetails {
    name: String,
    // Older saved scans only had a name.
    #[serde(default)]
    make: String,
    #[serde(default)]
    model: String,
}

#[derive(Serialize)]
struct CarSummary {
    #[serde(flatten)]
    details: CarDetails,
    scanned: bool,
}

/// A car and its optional scan, saved in the original flat cars.json format.
#[derive(Debug, Serialize, Deserialize)]
struct SavedCar {
    #[serde(flatten)]
    details: CarDetails,
    /// Vehicle project code; empty for all.
    vehicle: String,
    ecus: Vec<Found>,
}

/// A definition in the database, as the list to choose an ECU from shows it.
#[derive(Debug, Serialize)]
struct Definition {
    href: String,
    name: String,
    group: String,
    address: String,
    bus: Protocol,
    /// Fitted to the vehicle chosen for scanning.
    fitted: bool,
    /// The identity of the first ECU version it was written for, to compare with
    /// what an ECU reports.
    ident: Option<AutoIdent>,
}

/// An ECU opened from a chosen definition, and the cards with its own.
#[derive(Debug, Serialize)]
struct Chosen {
    ecu: EcuView,
    cards: Vec<Card>,
}

/// A saved car, opened.
#[derive(Debug, Serialize)]
struct Loaded {
    vehicle: String,
    cards: Vec<Card>,
}

#[derive(Default)]
struct State {
    /// Write Mode is enabled only while its backup prompt is installed.
    write_mode: Option<std::sync::Arc<dyn session::backup::Prompt>>,
    /// What `session` was opened on, to open it again.
    adapter: String,
    can_rate: Option<elm::CanBitRate>,
    profile: Profile,
    session: Option<DiagSession>,
    scan_log: scan_log::Log,
    fault_clears: diagnostics::FaultClears,
    db: Option<Database>,
    /// Project chosen for this connection and database. Empty for all.
    vehicle: String,
    layout: Option<Layout>,
    /// The Live screen being recorded to a CSV file.
    recording: Option<recording::Recording<BufWriter<File>>>,
    /// The screen whose next reading goes in the screen log: one just opened, or
    /// whose button was just pressed, as in ddt4all.
    log_reading: Option<String>,
    /// Open plugin windows' plugins, by plugin id.
    plugins: BTreeMap<String, plugin_windows::Open>,
}

/// Stops discovery or a closest-match search without locking the worker.
#[derive(Default)]
struct Cancel(AtomicBool);

/// An ECU found by a scan, as the UI shows it.
#[derive(Debug, Clone, Serialize)]
struct Card {
    alias: bool,
    address: String,
    /// `Can`, or `Kwp2000` for K-line: some addresses answer on both.
    bus: Protocol,
    name: String,
    group: String,
    /// "exact", "tested" (answers every read of its definition), "closest" or
    /// "unknown" (no definition in the database).
    matched: &'static str,
    /// For a definition found by testing: reads answered, and its reads.
    reads: Option<(usize, usize)>,
    ident: AutoIdent,
    identification_rescan_required: bool,
}

/// A car found on Ethernet.
#[derive(Debug, Serialize)]
struct EthernetCar {
    /// Its gateway, as `connect` takes it: "<ip>:13400".
    address: String,
    /// Empty if the car doesn't say.
    vin: String,
}

/// A serial port an adapter may be on.
#[derive(Debug, Serialize)]
struct Port {
    name: String,
    /// "usb", "bluetooth", or "other" when the system doesn't say.
    kind: &'static str,
    /// The USB device's name, if it gives one.
    description: String,
}

/// A database's vehicles, before a project has been selected.
#[derive(Debug, Serialize)]
struct Vehicles {
    /// (project code, vehicle name) for vehicles in the database, by name.
    vehicles: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize)]
struct Progress {
    request: u32,
    done: usize,
    total: usize,
    /// What is counted: "addresses", "definitions" or "commands".
    unit: &'static str,
    ecu: Option<Card>,
}

#[derive(Debug, Serialize)]
struct EcuView {
    second_line: Option<bool>,
    generation: u64,
    card: Card,
    protocol: Protocol,
    layout: Option<Layout>,
    descriptions: BTreeMap<String, String>,
    /// Unit of each data shown on a screen.
    units: BTreeMap<String, String>,
    /// The labels an input can choose from, for inputs that have them.
    choices: BTreeMap<String, Vec<String>>,
}

fn text(error: impl Display) -> String {
    error.to_string()
}

/// Runs `job` on a worker thread with the app's state.
async fn work<T: Send + 'static>(
    app: AppHandle,
    job: impl FnOnce(&mut State, &AppHandle) -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<State>>();
        // A panic mid-command leaves the state usable: the session reconnects as needed.
        let mut state = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let result = job(&mut state, &app);
        if state.retire_fault_previews() {
            let _ = app.emit("faults-invalidated", ());
        }
        result
    })
    .await
    .map_err(text)?
}

fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("settings.json"))
}

fn load_settings(app: &AppHandle) -> Settings {
    settings_path(app)
        .and_then(|path| fs::read(path).ok())
        .and_then(|json| serde_json::from_slice(&json).ok())
        .unwrap_or_default()
}

/// Best effort: forgetting settings is no reason to fail a command.
fn save_settings(app: &AppHandle, settings: &Settings) {
    if let Some(path) = settings_path(app)
        && let Some(dir) = path.parent()
        && fs::create_dir_all(dir).is_ok()
        && let Ok(json) = serde_json::to_vec_pretty(settings)
    {
        let _ = fs::write(path, json);
    }
}

fn cars_path(app: &AppHandle) -> Result<PathBuf> {
    Ok(app.path().app_data_dir().map_err(text)?.join("cars.json"))
}

/// Saved cars, by name. None if there is no file yet.
fn load_cars(app: &AppHandle) -> Result<Vec<SavedCar>> {
    match fs::read(cars_path(app)?) {
        Ok(json) => serde_json::from_slice(&json).map_err(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(text(e)),
    }
}

fn save_cars(app: &AppHandle, cars: &[SavedCar]) -> Result<()> {
    let path = cars_path(app)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(text)?;
    }
    let json = serde_json::to_vec_pretty(cars).map_err(text)?;
    fs::write(path, json).map_err(text)
}

/// Where adapter sessions are logged, in ddt4all's formats.
fn log_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_log_dir().ok()
}

/// Best effort, like settings: diagnostics go on without a log.
fn session_log(app: &AppHandle) -> Option<SessionLog> {
    log_dir(app).and_then(|dir| SessionLog::in_dir(&dir).ok())
}

/// Opens `adapter` (a serial port, "<ip>:<port>", or the simulator, which has
/// no ECUs until a database is opened), returning it and its identity. Port
/// 13400 is a car's DoIP gateway.
fn open_adapter(
    profile: &Profile,
    can_rate: Option<elm::CanBitRate>,
    adapter: &str,
    app: &AppHandle,
) -> Result<(Box<dyn Adapter + Send>, String)> {
    if adapter == SIMULATOR {
        let simulated = Simulator::new(Database::empty());
        return Ok((Box::new(simulated), SIMULATOR.to_owned()));
    }
    if profile.ethernet
        || adapter
            .rsplit_once(':')
            .is_some_and(|(_, port)| port == doip::PORT.to_string())
    {
        let mut car = Doip::open(adapter, profile.timeout()?, profile.tls).map_err(text)?;
        if let Some(log) = session_log(app) {
            car.log_to(log);
        }
        let identity = format!("DoIP gateway {:04X}", car.gateway());
        return Ok((Box::new(car), identity));
    }
    if adapter.contains(':') {
        let mut elm = Elm::open_tcp(adapter, session_log(app)).map_err(text)?;
        elm.set_adapter_options(profile.prompt_ms, false, profile.host_frames)
            .map_err(text)?;
        elm.set_can_options(profile.timeout_ms, profile.second)
            .map_err(text)?;
        elm.set_can_rate(can_rate);
        let identity = elm.identity().to_owned();
        Ok((Box::new(elm), identity))
    } else {
        let mut settings = load_settings(app);
        let first = settings.baud_rates.get(adapter).copied().unwrap_or(
            if matches!(profile.kind.as_str(), "obdlink" | "vgate") {
                115200
            } else {
                BAUD_RATE
            },
        );
        let mut elm = Elm::open_configured(
            adapter,
            first,
            profile.speed,
            profile.rts_cts,
            profile.dsr_dtr,
            session_log(app),
        )
        .map_err(text)?;
        elm.set_adapter_options(
            profile.prompt_ms,
            profile.kind == "els27",
            profile.host_frames,
        )
        .map_err(text)?;
        elm.set_can_options(profile.timeout_ms, profile.second)
            .map_err(text)?;
        // Trying it first next time saves probing the other speeds.
        if let Some(rate) = elm.baud_rate() {
            settings.baud_rates.insert(adapter.into(), rate);
        }
        save_settings(app, &settings);
        elm.set_can_rate(can_rate);
        let identity = elm.identity().to_owned();
        Ok((Box::new(elm), identity))
    }
}

/// After the adapter's connection failed (unplugged, say), opens it again in
/// case it is back. The message to show for `error`.
fn recover(state: &mut State, app: &AppHandle, error: Error) -> String {
    if !matches!(&error, Error::Adapter(e) if e.requires_reconnect()) {
        return text(error);
    }
    let Some(old) = state.session.take() else {
        return text(error);
    };
    let resume = old.release_adapter();
    let reopened = open_adapter(&state.profile, state.can_rate, &state.adapter, app).and_then(
        |(link, identity)| {
            resume(link)
                .map(|session| (session, identity))
                .map_err(text)
        },
    );
    state.scan_log.connection("reconnect", reopened.is_ok());
    let (change, message) = finish_recovery(state, reopened);
    invalidate_vehicle(state, app, change);
    message
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind")]
enum InventoryChange {
    DatabaseOpened,
    CarLoaded,
    ProjectChanged,
    VehicleChanged,
    CommunicationLost,
    Reconnected { identity: String },
    Disconnected,
}

fn finish_recovery(
    state: &mut State,
    reopened: Result<(DiagSession, String)>,
) -> (InventoryChange, String) {
    state.vehicle.clear();
    match reopened {
        Ok((session, identity)) => {
            state.session = Some(session);
            (
                InventoryChange::Reconnected { identity },
                RECONNECTED.to_owned(),
            )
        }
        Err(reason) => {
            state.session = None;
            (
                InventoryChange::Disconnected,
                format!("Reconnect the adapter. {reason}"),
            )
        }
    }
}

#[derive(Clone, Copy)]
enum Job {
    ReadOnly,
    Definition,
    // Screen presends and display requests come from the database and can write.
    Screen,
    Write,
}

fn on_session<T>(
    state: &mut State,
    app: &AppHandle,
    kind: Job,
    job: impl Fn(&mut DiagSession) -> std::result::Result<T, Error>,
) -> Result<T> {
    session_job(state, app, kind, |session, _| job(session))
}

fn logged_session<T>(
    state: &mut State,
    app: &AppHandle,
    kind: Job,
    operation: &'static str,
    job: impl Fn(&mut DiagSession) -> std::result::Result<T, Error>,
    details: impl Fn(Option<&T>) -> Value,
) -> Result<T> {
    session_job(state, app, kind, |session, log| {
        log.measure(session, operation, &job, &details)
    })
}

fn session_job<T>(
    state: &mut State,
    app: &AppHandle,
    kind: Job,
    job: impl Fn(&mut DiagSession, &mut scan_log::Log) -> std::result::Result<T, Error>,
) -> Result<T> {
    session(state)?;
    run_job(
        state,
        kind,
        state.write_mode.is_some(),
        |state| {
            let result = job(
                state
                    .session
                    .as_mut()
                    .ok_or(Error::Adapter(elm::Error::NotConnected))?,
                &mut state.scan_log,
            );
            if matches!(result, Err(Error::CommunicationLost)) {
                state.vehicle.clear();
                invalidate_vehicle(state, app, InventoryChange::CommunicationLost);
            }
            result
        },
        |state, error| {
            let message = recover(state, app, error);
            if state.session.is_some() {
                Ok(())
            } else {
                Err(message)
            }
        },
    )
}

fn run_job<T, S>(
    state: &mut S,
    kind: Job,
    expert: bool,
    job: impl Fn(&mut S) -> std::result::Result<T, Error>,
    reconnect: impl FnOnce(&mut S, Error) -> Result<()>,
) -> Result<T> {
    match job(state) {
        Err(Error::Adapter(e)) if e.requires_reconnect() => {
            reconnect(state, Error::Adapter(e))?;
            if matches!(kind, Job::ReadOnly) && !expert {
                job(state).map_err(text)
            } else {
                Err(RECONNECTED.into())
            }
        }
        result => result.map_err(text),
    }
}

fn session(state: &mut State) -> Result<&mut DiagSession> {
    state
        .session
        .as_mut()
        .ok_or_else(|| "Not connected".to_owned())
}

fn inventory_cards(db: &Database, session: &DiagSession) -> Vec<Card> {
    let aliases = session.coverage_aliases();
    session
        .discovered()
        .iter()
        .enumerate()
        .map(|(i, ecu)| Card {
            alias: aliases.contains(&i),
            ..card(db, ecu)
        })
        .collect()
}

fn card(db: &Database, ecu: &Found) -> Card {
    let names = Addressing::builtin().names.get(&ecu.address);
    let entry = ecu
        .definition
        .as_ref()
        .and_then(|(href, _)| db.ecus.get(href));
    let name = entry
        .map(|e| e.name.clone())
        .or_else(|| names.map(|n| n.1.clone()));
    let group = names
        .map(|n| n.0.clone())
        .or_else(|| entry.map(|e| e.group.clone()));
    let (matched, reads) = match_details(ecu);
    Card {
        alias: false,
        address: ecu.address.clone(),
        bus: ecu.bus,
        name: name.unwrap_or_else(|| format!("ECU {}", ecu.address)),
        group: group.unwrap_or_default(),
        matched,
        reads,
        ident: ecu.ident.clone(),
        identification_rescan_required: ecu.bus == Protocol::Can && ecu.can_route.is_none(),
    }
}

fn match_details(ecu: &Found) -> (&'static str, Option<(usize, usize)>) {
    match ecu.definition {
        Some((_, Match::Exact)) => ("exact", None),
        Some((_, Match::Chosen)) => ("chosen", None),
        Some((_, Match::Closest)) => ("closest", None),
        Some((_, Match::Tested { answered, reads })) => (
            if answered == reads {
                "tested"
            } else {
                "closest"
            },
            Some((answered, reads)),
        ),
        None => ("unknown", None),
    }
}

/// Vehicles with ECUs in the database, by name.
fn vehicles(db: &Database) -> Vec<(String, String)> {
    let codes: BTreeSet<String> = db
        .ecus
        .values()
        .flat_map(|ecu| &ecu.projects)
        .map(|code| code.to_uppercase())
        .collect();
    let mut vehicles: Vec<(String, String)> = codes
        .into_iter()
        .map(|code| {
            let name = db
                .projects
                .get(&code)
                .map(|p| &p.name)
                .or_else(|| Addressing::builtin().projects.get(&code))
                .unwrap_or(&code);
            (code.clone(), name.clone())
        })
        .collect();
    vehicles.sort_by(|a, b| a.1.cmp(&b.1));
    vehicles
}

#[tauri::command]
fn settings(app: AppHandle) -> Settings {
    load_settings(&app)
}

#[tauri::command]
fn log_folder(app: AppHandle) -> String {
    log_dir(&app)
        .map(|dir| dir.display().to_string())
        .unwrap_or_default()
}

#[tauri::command]
fn adapters() -> Vec<Port> {
    transport::serial_ports()
        .into_iter()
        .map(|port| {
            let (kind, description) = match port.port_type {
                SerialPortType::UsbPort(usb) => ("usb", usb.product.or(usb.manufacturer)),
                SerialPortType::BluetoothPort => ("bluetooth", None),
                _ => ("other", None),
            };
            Port {
                name: port.port_name,
                kind,
                description: description.unwrap_or_default(),
            }
        })
        .collect()
}

/// Cars whose diagnostic gateways answer on the system's networks.
#[tauri::command]
async fn cars_on_ethernet() -> Result<Vec<EthernetCar>> {
    let found = tauri::async_runtime::spawn_blocking(|| doip::discover(DISCOVERY_WAIT))
        .await
        .map_err(text)?
        .map_err(text)?;
    Ok(found
        .into_iter()
        .map(|car| EthernetCar {
            address: std::net::SocketAddr::new(car.ip, doip::PORT).to_string(),
            vin: car.vin,
        })
        .collect())
}

/// Opens `adapter`, returning its identity. OBD needs nothing more; ECU Edit
/// opens a database.
#[tauri::command]
async fn connect(
    app: AppHandle,
    adapter: String,
    can_rate: Option<u16>,
    profile: Option<Profile>,
) -> Result<String> {
    work(app, move |state, app| {
        reset(state);
        state.can_rate = match can_rate {
            None => None,
            Some(250) => Some(elm::CanBitRate::Kbps250),
            Some(500) => Some(elm::CanBitRate::Kbps500),
            _ => return Err("Invalid CAN speed".into()),
        };
        state.profile = profile.unwrap_or_default();
        if adapter != SIMULATOR
            && let Some(dir) = log_dir(app)
        {
            state.scan_log = scan_log::Log::start(&dir);
        }
        let opened = open_adapter(&state.profile, state.can_rate, &adapter, app);
        state.scan_log.connection("connect", opened.is_ok());
        let (link, identity) = opened?;
        state.adapter = adapter.clone();
        let mut settings = load_settings(app);
        settings
            .profiles
            .insert(adapter.clone(), state.profile.clone());
        settings.adapter = adapter;
        save_settings(app, &settings);
        let mut session = state.new_session(link);
        // As in ddt4all, the demo isn't logged.
        if state.adapter != SIMULATOR
            && let Some(log) = log_dir(app).and_then(|dir| ScreenLog::in_dir(&dir).ok())
        {
            session.log_screens_to(log);
        }
        state.session = Some(session);
        Ok(identity)
    })
    .await
}

/// Opens the ECU database at `database`, forgetting the last scan, whose ECUs
/// were another's. The simulator then answers as the database's ECUs.
#[tauri::command]
async fn open_database(app: AppHandle, database: String) -> Result<Vehicles> {
    work(app, move |state, app| {
        let db = Database::open(&database).map_err(text)?;
        if state.adapter == SIMULATOR {
            let simulated = Simulator::new(Database::open(&database).map_err(text)?);
            session(state)?
                .replace_adapter(Box::new(simulated))
                .map_err(text)?;
        }
        let mut settings = load_settings(app);
        settings.database = database;
        save_settings(app, &settings);
        session(state)?.forget_vehicle();
        state.vehicle.clear();
        invalidate_vehicle(state, app, InventoryChange::DatabaseOpened);
        let opened = Vehicles {
            vehicles: vehicles(&db),
        };
        state.db = Some(db);
        Ok(opened)
    })
    .await
}

#[tauri::command]
async fn forget_vehicle(app: AppHandle, vehicle: String) -> Result<()> {
    work(app, move |state, app| {
        session(state)?.forget_vehicle();
        state.vehicle = vehicle;
        invalidate_vehicle(state, app, InventoryChange::ProjectChanged);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn disconnect(app: AppHandle) -> Result<()> {
    work(app.clone(), |state, _| {
        reset(state);
        Ok(())
    })
    .await?;
    history::flush(&app)
}

/// Starts afresh, keeping Write Mode, and lets the adapter go.
fn reset(state: &mut State) {
    if let Some(session) = state.session.take() {
        session.close();
        state.scan_log.connection("disconnect", false);
    }
    *state = State {
        write_mode: state.write_mode.take(),
        ..State::default()
    };
}

/// Scans the vehicle (or every address with no vehicle), reporting each address
/// as "scan-progress".
#[tauri::command]
async fn scan(app: AppHandle, vehicle: String, request: u32) -> Result<Option<Vec<Card>>> {
    app.state::<Cancel>().0.store(false, Ordering::Relaxed);
    work(app, move |state, app| {
        state.vehicle.clone_from(&vehicle);
        let State { session, db, .. } = state;
        let (Some(session), Some(db)) = (session, db) else {
            return Err("Not connected".into());
        };
        let project = (!vehicle.is_empty()).then_some(vehicle.as_str());
        state.fault_clears = Default::default();
        let cancel = &app.state::<Cancel>().0;
        let progress_counts = std::cell::Cell::new((0, 0));
        let scanned = state.scan_log.measure(
            session,
            "discovery",
            |session| {
                session.scan_cancellable(db, project, cancel, |done, total, ecu| {
                    progress_counts.set((done, total));
                    let ecu = ecu.map(|ecu| card(db, ecu));
                    let unit = "addresses";
                    let progress = Progress {
                        request,
                        done,
                        total,
                        unit,
                        ecu,
                    };
                    let _ = app.emit("scan-progress", progress);
                })
            },
            |found| {
                scan_log::discovery(
                    project,
                    found.map_or(&[], Vec::as_slice),
                    progress_counts.get(),
                )
            },
        );
        match scanned {
            Ok(_) => Ok(Some(inventory_cards(db, session))),
            Err(Error::Cancelled) => Ok(None),
            Err(e) => Err(recover(state, app, e)),
        }
    })
    .await
}

/// Tests the database's definitions on the ECUs the last scan didn't identify
/// exactly, reporting each definition read and each command sent as
/// "scan-progress". Once cancelled, the ECUs searched in full keep their match.
#[tauri::command]
async fn find_closest(app: AppHandle, request: u32) -> Result<Vec<Card>> {
    app.state::<Cancel>().0.store(false, Ordering::Relaxed);
    work(app, move |state, app| {
        let vehicle = &state.vehicle;
        let State { session, db, .. } = state;
        let (Some(session), Some(db)) = (session, db) else {
            return Err("Not connected".into());
        };
        let project = (!vehicle.is_empty()).then_some(vehicle.as_str());
        let cancel = &app.state::<Cancel>().0;
        let searched = session.search_discovered(db, project, cancel, |stage, done, total| {
            let unit = match stage {
                Stage::Reading => "definitions",
                Stage::Testing => "commands",
            };
            let progress = Progress {
                request,
                done,
                total,
                unit,
                ecu: None,
            };
            let _ = app.emit("scan-progress", progress);
        });
        match searched {
            Ok(()) | Err(Error::Cancelled) => Ok(inventory_cards(db, session)),
            Err(e) => Err(recover(state, app, e)),
        }
    })
    .await
}

/// Stop between addresses or search steps, after the current exchange.
#[tauri::command]
fn cancel_search(cancel: tauri::State<Cancel>) {
    cancel.0.store(true, Ordering::Relaxed);
}

#[tauri::command]
fn cars(app: AppHandle) -> Result<Vec<CarSummary>> {
    Ok(load_cars(&app)?
        .into_iter()
        .map(|car| CarSummary {
            details: car.details,
            scanned: !car.ecus.is_empty(),
        })
        .collect())
}

fn update_cars(
    cars: &mut Vec<SavedCar>,
    details: CarDetails,
    previous: Option<&str>,
    state: &State,
) -> Result<()> {
    let models: BTreeMap<String, Vec<String>> =
        serde_json::from_str(include_str!("../../src/vehicleModels.json")).map_err(text)?;
    if details.name.trim().is_empty()
        || !models
            .get(&details.make)
            .is_some_and(|list| list.contains(&details.model))
    {
        return Err("Choose a make and model and give the car a name".into());
    }
    // Editing a profile must preserve its original scan, even after another
    // project was selected. Saving without a scan preserves existing units too.
    let existing = previous.unwrap_or(&details.name);
    let index = cars.iter().position(|car| car.details.name == existing);
    if previous.is_some() && index.is_none() {
        return Err("That car is no longer saved".into());
    }
    let saved =
        if let Some(index) = index.filter(|_| previous.is_some() || state.found().is_empty()) {
            SavedCar {
                details,
                ..cars.remove(index)
            }
        } else {
            SavedCar {
                details,
                vehicle: state.vehicle.clone(),
                ecus: state.found().to_vec(),
            }
        };
    cars.retain(|car| car.details.name != saved.details.name);
    cars.push(saved);
    cars.sort_by(|a, b| a.details.name.cmp(&b.details.name));
    Ok(())
}

#[tauri::command]
async fn save_car(app: AppHandle, details: CarDetails, previous: Option<String>) -> Result<()> {
    work(app, move |state, app| {
        let mut cars = load_cars(app)?;
        update_cars(&mut cars, details, previous.as_deref(), state)?;
        save_cars(app, &cars)
    })
    .await
}

/// Opens the saved car `name`: its ECUs, as if just scanned.
#[tauri::command]
async fn load_car(app: AppHandle, name: String) -> Result<Loaded> {
    work(app, move |state, app| {
        let car = load_cars(app)?
            .into_iter()
            .find(|car| car.details.name == name)
            .ok_or("That car is no longer saved")?;
        if !car.ecus.is_empty() && state.db.is_none() {
            return Err(NO_DATABASE.into());
        }
        let session = state.session.as_mut().ok_or("Not connected")?;
        session.forget_vehicle();
        *session.discovered_mut() = car.ecus;
        let cards = state
            .db
            .as_ref()
            .map(|db| inventory_cards(db, session))
            .unwrap_or_default();
        invalidate_vehicle(state, app, InventoryChange::CarLoaded);
        // A closest-match search goes by the car's vehicle, as after its scan.
        state.vehicle.clone_from(&car.vehicle);
        Ok(Loaded {
            vehicle: car.vehicle,
            cards,
        })
    })
    .await
}

#[tauri::command]
async fn open_ecu(app: AppHandle, address: String, bus: Protocol) -> Result<EcuView> {
    work(app, move |state, app| {
        let found = state
            .found()
            .iter()
            .find(|ecu| ecu.address == address && ecu.bus == bus)
            .cloned()
            .ok_or("Scan again: that ECU is gone")?;
        open_found(state, app, &found)
    })
    .await
}

/// Connects to `found` with its definition and reads its screens' layout.
fn open_found(state: &mut State, app: &AppHandle, found: &Found) -> Result<EcuView> {
    let (href, _) = found
        .definition
        .clone()
        .ok_or("No definition for this ECU")?;
    let db = state.db.as_mut().ok_or(NO_DATABASE)?;
    let mut file = db.ecu_file(&href).map_err(text)?;
    let mut layout = db.layout(&href).map_err(text)?.unwrap_or_default();
    layout.add_unlisted(&mut file);
    let layout = Some(layout);
    let card = card(db, found);
    let (units, choices) = field_details(&file, layout.as_ref());
    let descriptions = file
        .data
        .iter()
        .filter_map(|(name, data)| {
            let text = if data.description.trim().is_empty() {
                &data.comment
            } else {
                &data.description
            };
            (!text.trim().is_empty()).then(|| (name.clone(), text.clone()))
        })
        .collect();
    on_session(state, app, Job::Definition, |session| {
        session.open_found(file.clone(), found)
    })?;
    let protocol = session(state)?
        .ecu()
        .ok_or("No control unit open")?
        .obd
        .protocol;
    if let Some(log) = session(state)?.screen_log() {
        log.ecu(&href);
    }
    state.layout = layout.clone();
    state.recording = None;
    Ok(EcuView {
        second_line: session(state)?.can_line(),
        generation: session(state)?.generation(),
        descriptions,
        card,
        protocol,
        layout,
        units,
        choices,
    })
}

/// The definitions to choose an ECU from. For the scanned ECU at `address` on
/// `bus`: those at its address and on its bus, likeliest first. Otherwise those
/// fitted to the vehicle chosen for scanning, by group; with `every`, all of
/// them, the vehicle's first.
#[tauri::command]
async fn definitions(
    app: AppHandle,
    address: Option<String>,
    bus: Option<Protocol>,
    every: bool,
) -> Result<Vec<Definition>> {
    work(app, move |state, _| {
        let db = state.db.as_ref().ok_or(NO_DATABASE)?;
        let vehicle = &state.vehicle;
        let project = (!vehicle.is_empty()).then_some(vehicle.as_str());
        let hrefs: Vec<String> = match (address, bus) {
            (Some(address), Some(bus)) => {
                let scanned = state
                    .found()
                    .iter()
                    .find(|ecu| ecu.address == address && ecu.bus == bus)
                    .ok_or("Scan again: that ECU is gone")?;
                session::candidates(db, scanned, project)
            }
            _ => {
                let fits = |entry: &diag::db::EcuEntry| project.is_none_or(|p| entry.is_for(p));
                let mut listed: Vec<(&String, &diag::db::EcuEntry)> = db
                    .ecus
                    .iter()
                    .filter(|(_, entry)| every || fits(entry))
                    .collect();
                listed.sort_by_key(|(_, entry)| (!fits(entry), &entry.group, &entry.name));
                listed.into_iter().map(|(href, _)| href.clone()).collect()
            }
        };
        Ok(hrefs
            .into_iter()
            .map(|href| {
                let entry = &db.ecus[&href];
                Definition {
                    name: entry.name.clone(),
                    group: entry.group.clone(),
                    address: entry.address.clone(),
                    bus: entry.protocol,
                    fitted: project.is_some_and(|project| entry.is_for(project)),
                    ident: entry.autoidents.first().cloned(),
                    href,
                }
            })
            .collect())
    })
    .await
}

/// Opens definition `href` on the ECU at its address, as the user's choice. The
/// ECU's card takes it, or a new card is made if no scan found the ECU.
#[tauri::command]
async fn choose_definition(app: AppHandle, href: String) -> Result<Chosen> {
    work(app, move |state, app| {
        let db = state.db.as_ref().ok_or(NO_DATABASE)?;
        let entry = db
            .ecus
            .get(&href)
            .ok_or("That definition is not in the database")?;
        let (address, bus) = (entry.address.clone(), entry.protocol);
        let found = select_definition(session(state)?, href, address, bus);
        let ecu = open_found(state, app, &found)?;
        let db = state.db.as_ref().ok_or(NO_DATABASE)?;
        let cards = inventory_cards(db, state.session.as_ref().ok_or("Not connected")?);
        Ok(Chosen { ecu, cards })
    })
    .await
}

fn select_definition(
    session: &mut DiagSession,
    href: String,
    address: String,
    bus: Protocol,
) -> Found {
    let inventory = session.discovered_mut();
    let at = inventory
        .iter()
        .position(|ecu| ecu.bus == bus && ecu.address.eq_ignore_ascii_case(&address));
    let at = at.unwrap_or_else(|| {
        inventory.push(Found {
            can_route: None,
            address,
            bus,
            ident: AutoIdent::default(),
            definition: None,
        });
        inventory.len() - 1
    });
    inventory[at].definition = Some((href, Match::Chosen));
    inventory[at].clone()
}

/// Units of the data screens show, and labels of the inputs that have them.
fn field_details(
    file: &EcuFile,
    layout: Option<&Layout>,
) -> (BTreeMap<String, String>, BTreeMap<String, Vec<String>>) {
    let (mut units, mut choices) = (BTreeMap::new(), BTreeMap::new());
    for screen in layout.iter().flat_map(|layout| layout.screens.values()) {
        for field in screen.displays.iter().chain(&screen.inputs) {
            if let Some(data) = file.data.get(&field.data)
                && !data.unit.is_empty()
            {
                units.insert(field.data.clone(), data.unit.clone());
            }
        }
        for input in &screen.inputs {
            if let Some(data) = file.data.get(&input.data)
                && !data.lists.is_empty()
            {
                choices.insert(input.data.clone(), data.lists.values().cloned().collect());
            }
        }
    }
    (units, choices)
}

fn screen_of(state: &State, name: &str) -> Result<diag::db::Screen> {
    state
        .layout
        .as_ref()
        .and_then(|layout| layout.screens.get(name))
        .cloned()
        .ok_or_else(|| format!("No screen {name:?}"))
}

/// The GIF of a screen's `::pic:<name>` label, as raw bytes.
#[tauri::command]
async fn picture(app: AppHandle, name: String) -> Result<tauri::ipc::Response> {
    work(app, move |state, _| {
        let db = state.db.as_mut().ok_or(NO_DATABASE)?;
        let gif = db.picture(&name).map_err(text)?;
        Ok(tauri::ipc::Response::new(gif.ok_or("No such picture")?))
    })
    .await
}

#[tauri::command]
async fn switch_can_line(app: AppHandle, generation: u64, second: bool) -> Result<()> {
    work(app, move |state, app| {
        let current = session(state)?;
        if current.generation() != generation
            || current.can_line() != Some(!second)
            || !current
                .ecu()
                .is_some_and(|file| file.obd.protocol == Protocol::Can)
            || state.recording.is_some()
        {
            return Err("Reopen the ECU before changing the line.".into());
        }
        state.vehicle.clear();
        invalidate_vehicle(state, app, InventoryChange::VehicleChanged);
        on_session(state, app, Job::Definition, |s| s.select_can_line(second))?;
        state.profile.second = second;
        let mut settings = load_settings(app);
        settings
            .profiles
            .insert(state.adapter.clone(), state.profile.clone());
        save_settings(app, &settings);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn open_screen(app: AppHandle, screen: String) -> Result<()> {
    work(app, move |state, app| {
        let layout = screen_of(state, &screen)?;
        on_session(state, app, Job::Screen, |session| {
            session.open_screen(&layout)
        })?;
        state.log_reading = Some(screen);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn read_screen(app: AppHandle, screen: String) -> Result<BTreeMap<String, RequestValues>> {
    work(app, move |state, app| {
        let layout = screen_of(state, &screen)?;
        let values = on_session(state, app, Job::Screen, |session| {
            session.read_screen(&layout)
        })?;
        if state.log_reading.as_ref() == Some(&screen) {
            state.log_reading = None;
            if let Some(log) = session(state)?.screen_log() {
                log.reading(&screen, &layout, &values);
            }
        }
        if let Some(recording) = state.recording.as_mut().filter(|r| r.screen == screen)
            && let Err(e) = recording.add(&values)
        {
            state.recording = None;
            return Err(format!("Recording stopped: {e}"));
        }
        Ok(values)
    })
    .await
}

/// Records each reading of `screen` from now on to the CSV file at `path`, in
/// ddt4all's format.
#[tauri::command]
async fn start_recording(app: AppHandle, screen: String, path: String) -> Result<()> {
    work(app, move |state, _| {
        let layout = screen_of(state, &screen)?;
        let file = session(state)?.ecu().ok_or("No ECU open")?;
        let out = BufWriter::new(File::create(&path).map_err(text)?);
        let recording = recording::Recording::start(out, &screen, &layout, file).map_err(text)?;
        state.recording = Some(recording);
        Ok(())
    })
    .await
}

/// Ends the recording; returns its number of readings.
#[tauri::command]
async fn stop_recording(app: AppHandle) -> Result<usize> {
    work(app, |state, _| {
        state
            .recording
            .take()
            .map_or(Ok(0), |recording| recording.finish().map_err(text))
    })
    .await
}

#[tauri::command]
async fn press_button(
    app: AppHandle,
    screen: String,
    button: usize,
    inputs: BTreeMap<String, String>,
) -> Result<BTreeMap<String, RequestValues>> {
    work(app, move |state, app| {
        let layout = screen_of(state, &screen)?;
        let button = layout.buttons.get(button).ok_or("No such button")?;
        let replies = on_session(state, app, Job::Write, |session| {
            session.press_button(button, &inputs)
        });
        // The next reading shows what the press did, however it went.
        state.log_reading = Some(screen);
        replies
    })
    .await
}

#[tauri::command]
async fn read_faults(app: AppHandle) -> Result<FaultList> {
    work(app, |state, app| {
        logged_session(
            state,
            app,
            Job::Definition,
            "open_ecu_faults",
            Session::read_fault_list,
            |list| json!(list.map(|l| json!({"codes": l.faults.len(), "complete": l.complete}))),
        )
    })
    .await
}

#[tauri::command]
async fn clear_faults(app: AppHandle) -> Result<()> {
    work(app, |state, app| {
        on_session(state, app, Job::Write, Session::clear_faults)
    })
    .await
}

#[tauri::command]
async fn gateway_status(address: String, timeout_ms: u16) -> Result<doip::Status> {
    tauri::async_runtime::spawn_blocking(move || {
        let timeout = Profile {
            timeout_ms,
            ..Profile::default()
        }
        .timeout()?
        .unwrap_or(DISCOVERY_WAIT);
        doip::status(&address, timeout).map_err(text)
    })
    .await
    .map_err(text)?
}

#[tauri::command]
async fn adapter_activity(app: AppHandle) -> Result<serde_json::Value> {
    work(app, |state, _| {
        serde_json::to_value(session(state)?.activity()).map_err(text)
    })
    .await
}

#[tauri::command]
async fn adapter_query(app: AppHandle, line: String) -> Result<String> {
    let query = elm::status_query(&line).ok_or("Unsupported query")?;
    work(app, move |state, app| {
        if state.write_mode.is_none() {
            return Err("Write Mode needed".into());
        }
        on_session(state, app, Job::Definition, |s| {
            s.run_on_adapter(|a| a.command(&query))
                .map_err(Error::Adapter)
        })
    })
    .await
}

#[tauri::command]
async fn write_templates(app: AppHandle) -> Result<BTreeMap<String, Vec<String>>> {
    work(app, |state, _| {
        let file = session(state)?.ecu().ok_or("Open an ECU first")?;
        Ok(file
            .requests
            .iter()
            .filter(|r| {
                matches!(
                    diag::hex::parse(&r.sent_bytes).as_deref(),
                    Some([0x2e | 0x3b, ..])
                )
            })
            .map(|r| (r.name.clone(), r.inputs.keys().cloned().collect()))
            .collect())
    })
    .await
}

#[tauri::command]
async fn preview_write(
    app: AppHandle,
    name: String,
    inputs: BTreeMap<String, String>,
) -> Result<String> {
    work(app, move |state, _| {
        let file = session(state)?.ecu().ok_or("Open an ECU first")?;
        file.prepare_write(&name, &inputs)
            .map(|bytes| diag::hex::upper(&bytes))
            .map_err(text)
    })
    .await
}

/// Sends a request typed in hex by the user to the open ECU. Its reply, as hex.
#[tauri::command]
async fn send_command(app: AppHandle, command: String) -> Result<String> {
    let request = diag::hex::parse(&command)
        .filter(|bytes| !bytes.is_empty())
        .ok_or("Type the request as pairs of hex digits, such as 22 F1 90")?;
    work(app, move |state, app| {
        let reply = on_session(state, app, Job::Write, |session| {
            session.send_command(&request)
        })?;
        let bytes: Vec<String> = reply.iter().map(|byte| format!("{byte:02X}")).collect();
        Ok(bytes.join(" "))
    })
    .await
}

#[tauri::command]
async fn tester_present(app: AppHandle) -> Result<()> {
    work(app, |state, app| {
        logged_session(
            state,
            app,
            Job::Definition,
            "keep_alive",
            Session::tester_present,
            |_| Value::Null,
        )
    })
    .await
}

#[tauri::command]
async fn set_expert(app: AppHandle, on: bool, labels: backup::Labels) -> Result<()> {
    work(app, move |state, app| {
        state.write_mode = if on {
            Some(std::sync::Arc::new(backup::Dialog {
                app: app.clone(),
                labels,
            }))
        } else {
            None
        };
        if let Some(session) = &mut state.session {
            session.expert = state.write_mode.is_some();
            session.backup = state.write_mode.clone();
        }
        Ok(())
    })
    .await
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(State::default()))
        .manage(history::Store::default())
        .manage(Cancel::default())
        .manage(utilities::MacroControl::default())
        .manage(sniffer::SnifferControl::default())
        .invoke_handler(tauri::generate_handler![
            utilities::vin_crc,
            utilities::run_macro,
            utilities::macro_catalog,
            utilities::macro_key,
            utilities::stop_macro,
            plugin_windows::plugin_list,
            plugin_windows::plugin_open,
            plugin_windows::plugin_act,
            plugin_windows::plugin_close,
            sniffer::message_lists,
            sniffer::message_frames,
            sniffer::sniff,
            sniffer::stop_sniffing,
            settings,
            log_folder,
            adapters,
            cars_on_ethernet,
            connect,
            open_database,
            authoring::document,
            authoring::identify,
            authoring::reverse_address,
            authoring::export_definition,
            authoring::build_database,
            disconnect,
            forget_vehicle,
            scan,
            find_closest,
            cancel_search,
            cars,
            save_car,
            load_car,
            definitions,
            choose_definition,
            open_ecu,
            picture,
            switch_can_line,
            open_screen,
            read_screen,
            start_recording,
            stop_recording,
            press_button,
            read_faults,
            clear_faults,
            send_command,
            write_templates,
            preview_write,
            gateway_status,
            adapter_activity,
            adapter_query,
            tester_present,
            set_expert,
            diagnostics::list_systems,
            diagnostics::system_ecus,
            diagnostics::read_system_ecu,
            diagnostics::evaluate_system,
            diagnostics::save_diagnostics,
            diagnostics::vehicle_information,
            diagnostics::inspection_counters,
            diagnostics::obd_faults,
            diagnostics::obd_readiness,
            diagnostics::clear_obd_faults,
            diagnostics::read_ecu_faults,
            diagnostics::clear_ecu_faults,
            dashboards::obd_pids,
            dashboards::battery_voltage,
            dashboards::obd_read,
            history::history,
            history::trip_samples,
            history::flush_trips,
            history::delete_day,
            history::save_trips,
        ])
        .build(tauri::generate_context!())
        .expect("the window opens")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                let _ = history::flush(app);
            }
            // A command still running holds the adapter, which then goes as it is.
            if let tauri::RunEvent::Exit = event
                && let Ok(mut state) = app.state::<Mutex<State>>().try_lock()
            {
                reset(&mut state);
            }
        });
}

fn invalidate_vehicle(state: &mut State, app: &AppHandle, change: InventoryChange) {
    state.layout = None;
    state.recording = None;
    state.log_reading = None;
    state.fault_clears = Default::default();
    state.plugins.clear();
    let _ = app.emit("inventory-invalidated", change);
}

impl State {
    /// Retire every ECU preview under the worker lock, before another window
    /// can use a permit and before notifying the UI.
    fn retire_fault_previews(&mut self) -> bool {
        let changed = self
            .session
            .as_mut()
            .is_some_and(Session::take_write_attempt);
        if changed {
            self.fault_clears = Default::default();
        }
        changed
    }

    fn new_session(&self, link: Box<dyn Adapter + Send>) -> DiagSession {
        let mut session = Session::new(link);
        session.expert = self.write_mode.is_some();
        session.backup = self.write_mode.clone();
        session
    }

    fn found(&self) -> &[Found] {
        self.session.as_ref().map_or(&[], Session::discovered)
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;

    fn swift(name: &str) -> CarDetails {
        CarDetails {
            name: name.into(),
            make: "Suzuki".into(),
            model: "Swift".into(),
        }
    }

    #[test]
    fn cars_can_be_saved_without_scans_but_require_a_matching_make_and_model() {
        let mut cars = Vec::new();
        let state = State::default();
        update_cars(&mut cars, swift("Work"), None, &state).unwrap();
        assert!(cars[0].ecus.is_empty());
        let invalid = CarDetails {
            make: "Renault".into(),
            ..swift("Work")
        };
        assert!(update_cars(&mut cars, invalid, None, &state).is_err());
        assert_eq!(cars[0].details.make, "Suzuki");
    }

    #[test]
    fn editing_and_renaming_a_legacy_car_keeps_its_project_and_ecus() {
        let mut cars: Vec<SavedCar> =
            serde_json::from_str(r#"[{"name":"Old","vehicle":"A","ecus":[]}]"#).unwrap();
        assert!(cars[0].details.make.is_empty());
        let link: Box<dyn Adapter + Send> = Box::new(Simulator::new(Database::empty()));
        let mut session = Session::new(link);
        let unit = select_definition(&mut session, "old".into(), "26".into(), Protocol::Can);
        cars[0].ecus.push(unit.clone());
        update_cars(&mut cars, swift("Blue"), Some("Old"), &State::default()).unwrap();
        let json = serde_json::to_value(&cars).unwrap();
        assert_eq!(json[0]["name"], "Blue");
        assert_eq!(json[0]["model"], "Swift");
        let cars: Vec<SavedCar> = serde_json::from_value(json).unwrap();
        assert_eq!(cars.len(), 1);
        assert_eq!(cars[0].vehicle, "A");
        assert_eq!(cars[0].ecus, [unit]);
    }

    #[test]
    fn write_mode_still_offers_a_backup_after_connect_and_reconnect() {
        use session::backup::{Backup, Choice, Failure, Prompt};
        struct Cancel;
        impl Prompt for Cancel {
            fn choose(&self) -> Choice {
                Choice::Cancel
            }
            fn save(&self, _: &Backup) -> std::result::Result<(), Failure> {
                unreachable!()
            }
            fn retry(&self, _: Failure) -> bool {
                unreachable!()
            }
        }
        let mut db = Database::empty();
        db.ecus.insert(
            "doors.json".into(),
            diag::db::EcuEntry {
                name: "Doors".into(),
                group: "Doors".into(),
                address: "26".into(),
                protocol: Protocol::Can,
                projects: vec!["X84".into()],
                autoidents: vec![AutoIdent {
                    diagnostic_version: "12".into(),
                    supplier_code: "TEST".into(),
                    soft_version: "1234".into(),
                    version: "1000".into(),
                }],
            },
        );
        let mut state = State {
            write_mode: Some(std::sync::Arc::new(Cancel)),
            ..State::default()
        };
        for _ in 0..2 {
            reset(&mut state);
            let mut simulated = Database::empty();
            simulated.ecus.clone_from(&db.ecus);
            state.session = Some(state.new_session(Box::new(Simulator::new(simulated))));
            let session = session(&mut state).unwrap();
            let found = session.scan(&db, Some("X84"), |_, _, _| {}).unwrap();
            let file=EcuFile::from_json(br#"{"ecuname":"Doors","obd":{"protocol":"CAN","funcaddr":"26","send_id":"745","recv_id":"765"},"devices":[],"requests":[],"data":{}}"#).unwrap();
            session.open_found(file, &found[0]).unwrap();
            session.send_command(&[0x22, 0xf1, 0x94]).unwrap();
            assert!(matches!(
                session.send_command(&[0x2e, 1, 0, 7]),
                Err(Error::Adapter(elm::Error::BackupStopped))
            ));
            reset(&mut state);
        }
    }

    #[test]
    fn choosing_a_definition_after_changing_projects_cannot_restore_old_units() {
        let link: Box<dyn Adapter + Send> = Box::new(Simulator::new(Database::empty()));
        let mut session = Session::new(link);
        select_definition(&mut session, "old".into(), "26".into(), Protocol::Can);
        let old = session.obd_faults().unwrap();
        let generation = session.generation();
        session.forget_vehicle();
        let chosen = select_definition(&mut session, "new".into(), "04".into(), Protocol::Can);
        assert_ne!(session.generation(), generation);
        assert_eq!(session.discovered(), &[chosen]);
        assert_eq!(session.discovered()[0].address, "04");
        session.expert = true;
        assert!(session.clear_obd(&old.confirmation).is_err());
    }

    #[test]
    fn recovery_reports_the_installed_session_or_a_lost_connection() {
        let mut state = State {
            vehicle: "previous".into(),
            ..State::default()
        };
        let link: Box<dyn Adapter + Send> = Box::new(Simulator::new(Database::empty()));
        let (change, message) =
            finish_recovery(&mut state, Ok((Session::new(link), "replacement".into())));
        assert!(state.session.is_some());
        assert!(state.vehicle.is_empty());
        assert_eq!(message, RECONNECTED);
        assert_eq!(
            serde_json::to_value(change).unwrap(),
            serde_json::json!({"kind":"Reconnected","identity":"replacement"})
        );

        let (change, message) = finish_recovery(&mut state, Err("unplugged".into()));
        assert!(state.session.is_none());
        assert!(message.contains("unplugged"));
        assert_eq!(
            serde_json::to_value(change).unwrap(),
            serde_json::json!({"kind":"Disconnected"})
        );
    }

    #[test]
    fn older_saved_can_ecus_require_a_rescan_for_live_identification() {
        let mut found: Found = serde_json::from_value(serde_json::json!({
            "address": "26",
            "bus": "CAN",
            "ident": {
                "diagnostic_version": "1",
                "supplier_code": "",
                "soft_version": "",
                "version": ""
            },
            "definition": null
        }))
        .unwrap();

        assert!(card(&Database::empty(), &found).identification_rescan_required);
        found.can_route = Some(diag::session::CanRoute {
            tx: "745".into(),
            rx: "765".into(),
        });
        assert!(!card(&Database::empty(), &found).identification_rescan_required);
    }

    #[test]
    fn reconnects_without_repeating_an_interrupted_screen_write() {
        for (kind, expert, retries) in [
            (Job::Definition, false, false),
            (Job::Screen, true, false),
            (Job::Screen, false, false),
            (Job::Write, true, false),
            (Job::ReadOnly, true, false),
            (Job::ReadOnly, false, true),
        ] {
            let mut calls = Vec::new();
            let result = run_job(
                &mut calls,
                kind,
                expert,
                |calls| {
                    calls.push("send");
                    if calls.len() == 1 {
                        Err(Error::Adapter(elm::Error::Desynchronized))
                    } else {
                        Ok(())
                    }
                },
                |calls, _| {
                    calls.push("reconnect");
                    Ok(())
                },
            );
            assert_eq!(result.is_ok(), retries);
            if retries {
                assert_eq!(calls, ["send", "reconnect", "send"])
            } else {
                assert_eq!(calls, ["send", "reconnect"])
            }
        }
    }
}
