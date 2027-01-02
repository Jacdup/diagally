//! A diagnostic session: scanning the vehicle for ECUs, then working with one ECU's
//! screens and faults. Port of ddt4all's `ecu_scanner.py` and of the request
//! handling in `param_widget.py`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{Read, Seek};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::db::{
    AutoIdent, Button, Database, EcuEntry, EcuFile, EncodeError, Fault, Match, Obd, Protocol,
    Request, Screen,
};
use crate::elm::{self, CanBitRate, Elm, KLineInit};
use crate::hex;
use crate::proto::NegativeResponse;
use crate::transport::Transport;

mod log;
pub use log::ScreenLog;

/// Non-programming sessions, reads, fault reads and tester present.
const SAFE_SERVICES: [u8; 10] = [0x10, 0x12, 0x17, 0x18, 0x19, 0x1A, 0x21, 0x22, 0x23, 0x3E];
const AFTER_SALES: [u8; 2] = [0x10, 0xC0];
const UDS_TESTER_PRESENT: [u8; 2] = [0x3E, 0x00];
/// UDS default session, where UDS ECUs must take fault requests.
const DEFAULT_SESSION: [u8; 2] = [0x10, 0x01];
/// The only services definitions are tested with: reads, which change nothing.
const READS: [u8; 2] = [0x21, 0x22];
/// ddt4all waits this long before clearing faults.
const CLEAR_DELAY: Duration = Duration::from_millis(500);
/// Requests that reprogram an ECU, which commands typed by the user may not start:
/// the programming sessions (UDS 10 02, KWP2000 10 85), and the data transfers
/// (34 to 37).
/// Sessions and services diagally never sends, even in Write Mode: it doesn't
/// reprogram ECUs.
// 82 is the UDS programming session with positive response suppressed.
pub(crate) const PROGRAMMING_SESSIONS: [u8; 3] = [0x02, 0x82, 0x85];
pub(crate) const TRANSFERS: [u8; 4] = [0x34, 0x35, 0x36, 0x37];

/// What a session needs from an adapter: `Elm` provides it; tests and a
/// simulator can stand in.
pub trait Adapter {
    /// The transmit/receive pair alone selects a CAN target. Gateways and
    /// simulations can use a logical address instead.
    fn physical_can(&self) -> bool {
        false
    }
    /// Some(true) on the secondary CAN line, Some(false) on primary.
    /// None on adapters that cannot switch.
    fn can_line(&self) -> Option<bool> {
        None
    }
    fn select_can_line(&mut self, _second: bool) -> Result<(), elm::Error> {
        Err(elm::Error::UnsupportedService)
    }
    fn activity(&self) -> Option<&elm::Activity> {
        None
    }
    fn log_macro(&mut self, _file: Option<std::fs::File>) {}
    fn mark_target(&mut self, _name: &str, _address: &str) {}
    /// Only transports with physical OBD CAN addressing may opt in.
    fn obd_rate(&self) -> Result<Option<CanBitRate>, elm::Error> {
        Err(elm::Error::Invalid(
            "OBD requires a CAN adapter. Ethernet is unsupported.".into(),
        ))
    }
    fn confirm_obd_rate(&mut self, _rate: CanBitRate) {}

    /// Whether discovery probes use a shorter timeout than regular requests.
    fn short_obd_probe(&self) -> bool {
        false
    }

    /// A read-only discovery request on a CAN address that may be silent.
    fn probe_obd(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        self.request(request)
    }

    /// Reaches the CAN ECU at diagnostic address `address` (hex), which takes
    /// requests on CAN ID `request_id` and answers on `response_id` (hex, 11- or
    /// 29-bit) at `rate`, or at the car's own speed if `None`. Over Ethernet, the
    /// car's gateway passes them on.
    fn connect_can(
        &mut self,
        address: &str,
        request_id: &str,
        response_id: &str,
        rate: Option<CanBitRate>,
    ) -> Result<(), elm::Error>;
    fn connect_kline(&mut self, address: &str, init: KLineInit) -> Result<(), elm::Error>;
    /// Reaches the ECU at diagnostic address `address` (hex) on the car's
    /// Ethernet (DoIP). Adapters on the OBD bus refuse.
    fn connect_doip(&mut self, _address: &str) -> Result<(), elm::Error> {
        Err(elm::Error::Invalid(
            "this ECU needs an Ethernet connection".into(),
        ))
    }
    /// Address confirmed by routing activation on the open Ethernet connection.
    fn doip_gateway(&self) -> Option<u16> {
        None
    }
    fn start_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error>;
    /// Only for the initial scan handshake on a previously silent CAN route.
    fn quick_scan_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        self.start_session(request)
    }
    fn request(&mut self, payload: &[u8]) -> Result<Vec<u8>, elm::Error>;
    /// Sends a line to the adapter itself, such as an AT command, and returns
    /// its reply. Command macros do this; adapters without commands refuse.
    fn command(&mut self, line: &str) -> Result<String, elm::Error> {
        Err(elm::Error::Invalid(format!(
            "this adapter takes no commands ({line})"
        )))
    }
    /// Listens to the CAN bus at `rate` for frames with `id` (hex, 11- or 29-bit),
    /// handing each frame's data to `frame` until it breaks. It also gets `None`
    /// while the bus is quiet, so it can stop then too. Adapters that can't
    /// listen refuse.
    fn sniff(
        &mut self,
        _id: &str,
        _rate: CanBitRate,
        _frame: &mut dyn FnMut(Option<&[u8]>) -> ControlFlow<()>,
    ) -> Result<(), elm::Error> {
        Err(elm::Error::Invalid(
            "this adapter can't listen to the bus".into(),
        ))
    }

    /// Ends the bus's protocol, so the adapter stops keeping the last ECU awake.
    /// Best effort.
    fn close_protocol(&mut self) {}

    /// Lets the adapter go, leaving it as a new one would find it. Best effort.
    fn close(&mut self) {}
}

impl<T: Transport> Adapter for Elm<T> {
    fn physical_can(&self) -> bool {
        true
    }
    fn can_line(&self) -> Option<bool> {
        self.switchable_line()
    }
    fn select_can_line(&mut self, second: bool) -> Result<(), elm::Error> {
        self.switch_line(second)
    }
    fn activity(&self) -> Option<&elm::Activity> {
        Some(&self.activity)
    }
    fn log_macro(&mut self, file: Option<std::fs::File>) {
        self.macro_log = file;
    }
    fn mark_target(&mut self, name: &str, address: &str) {
        let name = name.replace(['\r', '\n', ']'], " ");
        self.mark(&format!("Connect to: [{name}] Addr: {address}"));
    }
    fn obd_rate(&self) -> Result<Option<CanBitRate>, elm::Error> {
        Ok(self.known_rate())
    }
    fn confirm_obd_rate(&mut self, rate: CanBitRate) {
        self.confirm_rate(rate)
    }

    fn connect_can(
        &mut self,
        _address: &str,
        request_id: &str,
        response_id: &str,
        rate: Option<CanBitRate>,
    ) -> Result<(), elm::Error> {
        Elm::connect_can(self, request_id, response_id, rate)
    }

    fn connect_kline(&mut self, address: &str, init: KLineInit) -> Result<(), elm::Error> {
        Elm::connect_kline(self, address, init)
    }

    fn start_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        let result = Elm::start_session(self, request);
        self.ensure_sync()?;
        result
    }

    fn quick_scan_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        Elm::quick_scan_session(self, request)
    }

    fn request(&mut self, payload: &[u8]) -> Result<Vec<u8>, elm::Error> {
        let result = Elm::request(self, payload);
        self.ensure_sync()?;
        result
    }

    fn short_obd_probe(&self) -> bool {
        self.uses_short_probe()
    }
    fn probe_obd(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        self.probe_can(request)
    }

    fn command(&mut self, line: &str) -> Result<String, elm::Error> {
        Elm::command(self, line)
    }

    fn sniff(
        &mut self,
        id: &str,
        rate: CanBitRate,
        frame: &mut dyn FnMut(Option<&[u8]>) -> ControlFlow<()>,
    ) -> Result<(), elm::Error> {
        Elm::sniff(self, id, rate, frame)
    }

    fn close_protocol(&mut self) {
        Elm::close_protocol(self);
    }

    fn close(&mut self) {
        Elm::close(self);
    }
}

/// So an app can pick the adapter at run time.
impl<A: Adapter + ?Sized> Adapter for Box<A> {
    fn physical_can(&self) -> bool {
        (**self).physical_can()
    }
    fn can_line(&self) -> Option<bool> {
        (**self).can_line()
    }
    fn select_can_line(&mut self, second: bool) -> Result<(), elm::Error> {
        (**self).select_can_line(second)
    }
    fn activity(&self) -> Option<&elm::Activity> {
        (**self).activity()
    }
    fn log_macro(&mut self, file: Option<std::fs::File>) {
        (**self).log_macro(file);
    }
    fn mark_target(&mut self, name: &str, address: &str) {
        (**self).mark_target(name, address);
    }
    fn obd_rate(&self) -> Result<Option<CanBitRate>, elm::Error> {
        (**self).obd_rate()
    }
    fn confirm_obd_rate(&mut self, rate: CanBitRate) {
        (**self).confirm_obd_rate(rate)
    }

    fn short_obd_probe(&self) -> bool {
        (**self).short_obd_probe()
    }
    fn probe_obd(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        (**self).probe_obd(request)
    }

    fn connect_can(
        &mut self,
        address: &str,
        request_id: &str,
        response_id: &str,
        rate: Option<CanBitRate>,
    ) -> Result<(), elm::Error> {
        (**self).connect_can(address, request_id, response_id, rate)
    }

    fn connect_kline(&mut self, address: &str, init: KLineInit) -> Result<(), elm::Error> {
        (**self).connect_kline(address, init)
    }

    fn connect_doip(&mut self, address: &str) -> Result<(), elm::Error> {
        (**self).connect_doip(address)
    }

    fn doip_gateway(&self) -> Option<u16> {
        (**self).doip_gateway()
    }

    fn start_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        (**self).start_session(request)
    }

    fn quick_scan_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        (**self).quick_scan_session(request)
    }

    fn request(&mut self, payload: &[u8]) -> Result<Vec<u8>, elm::Error> {
        (**self).request(payload)
    }

    fn command(&mut self, line: &str) -> Result<String, elm::Error> {
        (**self).command(line)
    }

    fn sniff(
        &mut self,
        id: &str,
        rate: CanBitRate,
        frame: &mut dyn FnMut(Option<&[u8]>) -> ControlFlow<()>,
    ) -> Result<(), elm::Error> {
        (**self).sniff(id, rate, frame)
    }

    fn close_protocol(&mut self) {
        (**self).close_protocol();
    }

    fn close(&mut self) {
        (**self).close();
    }
}

#[derive(Debug)]
pub enum Error {
    Adapter(elm::Error),
    /// The ECU refused the request.
    Refused(NegativeResponse),
    /// A request for this service could change the ECU; it needs Write Mode.
    Blocked(u8),
    /// The ECU file has nothing for this, e.g. no fault-reading request.
    Missing(String),
    Encode(EncodeError),
    /// The ECU's fault reply couldn't be split into faults.
    Undecodable,
    Unsupported(String),
    NoEcuOpen,
    CommunicationLost,
    /// Stopped on request.
    Cancelled,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Adapter(e) => e.fmt(f),
            Self::Refused(negative) => write!(f, "the ECU refused: {negative}"),
            Self::Blocked(_) => f.write_str("Write Mode needed"),
            Self::Missing(what) => write!(f, "the ECU file has no {what}"),
            Self::Encode(e) => e.fmt(f),
            Self::Undecodable => f.write_str("the fault list couldn't be read"),
            Self::Unsupported(what) => write!(f, "{what} is not supported"),
            Self::NoEcuOpen => f.write_str("no ECU open"),
            Self::CommunicationLost => f.write_str("vehicle stopped responding"),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl std::error::Error for Error {}

impl From<elm::Error> for Error {
    fn from(e: elm::Error) -> Self {
        Self::Adapter(e)
    }
}

impl From<EncodeError> for Error {
    fn from(e: EncodeError) -> Self {
        Self::Encode(e)
    }
}

/// An ECU that answered a scan. Saved with a car, to open it again unscanned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    /// Diagnostic address, hex.
    pub address: String,
    /// `Can`, `Kwp2000` (K-line) or `Doip` (Ethernet).
    pub bus: Protocol,
    /// What it reported about itself.
    pub ident: AutoIdent,
    /// Href of its definition in the database, if one fits.
    pub definition: Option<(String, Match)>,
    /// IDs used by the successful CAN scan. Older saved cars have no route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can_route: Option<CanRoute>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanRoute {
    pub tx: String,
    pub rx: String,
}

impl CanRoute {
    fn key(&self) -> (String, String) {
        (self.tx.to_ascii_uppercase(), self.rx.to_ascii_uppercase())
    }
}

#[derive(Default)]
struct CanScan {
    previous_silence: BTreeSet<(String, String)>,
    replies: BTreeMap<(String, String), AutoIdent>,
    silent: BTreeSet<(String, String)>,
}

#[derive(PartialEq)]
enum ScanStart {
    Open,
    Silent,
    Other,
}

#[derive(Default)]
struct Identification {
    ident: Option<AutoIdent>,
    silent: bool,
}

impl Found {
    /// Include the decoder as well as its name. Updating a database in place
    /// can change the meaning of an otherwise identical fault record.
    fn fault_history_key(&self, file: &EcuFile, second_line: bool) -> Option<String> {
        use sha2::{Digest, Sha256};
        if !matches!(self.definition, Some((_, Match::Exact)))
            || self.ident == AutoIdent::default()
            || (self.bus == Protocol::Can && self.can_route.is_none())
        {
            return None;
        }
        let request = file.fault_read_request()?;
        let fields: Vec<_> = request
            .outputs
            .keys()
            .map(|name| file.data.get(name))
            .collect();
        let evidence = (self, second_line, &file.obd, file.endian, request, fields);
        Some(hex::lower(&Sha256::digest(
            serde_json::to_vec(&evidence).ok()?,
        )))
    }

    /// Use the scanned CAN destination with the definition's diagnostic data.
    pub fn apply_can_route(&self, file: &mut EcuFile) {
        if let Some(route) = &self.can_route
            && self.bus == Protocol::Can
        {
            let obd = &mut file.obd;
            obd.protocol = Protocol::Can;
            obd.address.clone_from(&self.address);
            obd.send_id.clone_from(&route.tx);
            obd.recv_id.clone_from(&route.rx);
        }
    }
}

/// One request's decoded outputs, or why there are none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RequestValues {
    /// Display value per data name; `None` where there is none.
    pub values: BTreeMap<String, Option<String>>,
    pub problem: Option<String>,
}

/// What a closest-match search reports progress on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Definitions read from the database.
    Reading,
    /// Distinct commands sent to the ECUs, or ruled out because no definition
    /// left to test reads them.
    Testing,
}

/// The definitions to test on one ECU. They share most of their reads, so each
/// distinct command is sent once.
#[derive(Default)]
struct Candidates {
    /// How the definitions reach the ECU: connection and session.
    links: Distinct<(Obd, Vec<u8>)>,
    /// Each request with the link it is sent over.
    commands: Distinct<(usize, Vec<u8>)>,
    definitions: Vec<Candidate>,
}

/// A definition to test: its link, and its reads as commands with the reply
/// length each needs.
struct Candidate {
    href: String,
    link: usize,
    reads: Vec<(usize, usize)>,
}

impl Candidates {
    /// Adds `file`, unless it has no reads.
    fn add(&mut self, href: &str, file: &EcuFile) {
        let reads: Vec<(Vec<u8>, usize)> = file
            .requests
            .iter()
            .filter(|request| request.inputs.is_empty() && !request.outputs.is_empty())
            .filter_map(|request| {
                Some((hex::parse(&request.sent_bytes)?, file.response_len(request)))
            })
            .filter(|(bytes, _)| bytes.first().is_some_and(|service| READS.contains(service)))
            .collect();
        if reads.is_empty() {
            return;
        }
        let session = screens_session(&diagnostic_sessions(file));
        let link = self.links.add((file.obd.clone(), session));
        let reads = reads
            .into_iter()
            .map(|(request, len)| (self.commands.add((link, request)), len))
            .collect();
        self.definitions.push(Candidate {
            href: href.to_owned(),
            link,
            reads,
        });
    }
}

/// Values in the order first added, each kept once.
struct Distinct<T> {
    values: Vec<T>,
    index: BTreeMap<T, usize>,
}

impl<T> Default for Distinct<T> {
    fn default() -> Self {
        Self {
            values: Vec::new(),
            index: BTreeMap::new(),
        }
    }
}

impl<T: Ord + Clone> Distinct<T> {
    /// The value's index, adding it if it is new.
    fn add(&mut self, value: T) -> usize {
        if let Some(&index) = self.index.get(&value) {
            return index;
        }
        self.values.push(value.clone());
        self.index.insert(value, self.values.len() - 1);
        self.values.len() - 1
    }
}

enum SessionState {
    Unknown,
    // A failed transition must not be repeated on every screen refresh.
    Unconfirmed(Vec<u8>),
    Active(Vec<u8>),
}

struct OpenEcu {
    file: EcuFile,
    target: Found,
    sessions: Vec<(String, Vec<u8>)>,
    session: Vec<u8>,
    state: SessionState,
    tester_present: Vec<u8>,
    keep_alive_answered: bool,
    keep_alive_failures: u8,
    /// The adapter is set up for this ECU: not once it was lent out
    /// (`run_on_adapter`), until the next request connects again.
    connected: bool,
}

pub mod backup;
mod connection;
mod verification;
pub use verification::UtilitySource;
pub struct Session<A> {
    connection: connection::Connection,
    adapter: A,
    write_attempted: bool,
    /// Allows requests that can change the ECU: writes, routines, resets.
    pub expert: bool,
    pub backup: Option<std::sync::Arc<dyn backup::Prompt>>,
    ecu: Option<OpenEcu>,
    screen_log: Option<ScreenLog>,
}

impl<A: Adapter> Session<A> {
    pub fn can_line(&self) -> Option<bool> {
        self.adapter.can_line()
    }

    /// The old routes and clear permits are unsafe even if switching fails.
    pub fn select_can_line(&mut self, second: bool) -> Result<(), Error> {
        if self.can_line() != Some(!second) {
            return Err(Error::Adapter(elm::Error::UnsupportedService));
        }
        self.connection = Default::default();
        self.ecu = None;
        Ok(self.adapter.select_can_line(second)?)
    }

    pub fn activity(&self) -> Option<&elm::Activity> {
        self.adapter.activity()
    }

    pub fn new(adapter: A) -> Self {
        Self {
            adapter,
            connection: Default::default(),
            write_attempted: false,
            expert: false,
            backup: None,
            ecu: None,
            screen_log: None,
        }
    }

    /// A lost reply cannot establish that a write had no effect. The desktop
    /// worker consumes this once per job, including jobs that failed.
    pub fn take_write_attempt(&mut self) -> bool {
        std::mem::take(&mut self.write_attempted)
    }

    fn mark_write_attempt(&mut self) {
        self.connection.pending = None;
        self.write_attempted = true;
    }

    /// Logs what buttons write to `log` from now on.
    pub fn log_screens_to(&mut self, log: ScreenLog) {
        self.screen_log = Some(log);
    }

    /// The screen log, for what the caller knows of: ECUs opened and screens read.
    pub fn screen_log(&mut self) -> Option<&mut ScreenLog> {
        self.screen_log.as_mut()
    }

    /// Ends the session, letting its adapter go.
    pub fn close(mut self) {
        self.adapter.close();
    }

    /// Drop the port and vehicle-specific state before reopening the adapter.
    pub fn release_adapter(self) -> impl FnOnce(A) -> Result<Self, Error> {
        let Self {
            expert,
            backup,
            screen_log,
            ..
        } = self;
        move |adapter| {
            Ok(Self {
                expert,
                backup,
                screen_log,
                ..Self::new(adapter)
            })
        }
    }

    /// A replacement adapter can be connected to a different car.
    pub fn replace_adapter(&mut self, adapter: A) -> Result<(), Error> {
        self.forget_vehicle();
        self.adapter = adapter;
        Ok(())
    }

    /// Keep the adapter, discard the previous vehicle's routes, open ECU,
    /// samples and clear confirmations before another selection is made.
    pub fn forget_vehicle(&mut self) {
        self.connection = Default::default();
        self.ecu = None;
    }

    /// The adapter is no longer set up for the open ECU, nor the ECU in its session.
    fn forget_target(&mut self) {
        if let Some(ecu) = &mut self.ecu {
            ecu.state = SessionState::Unknown;
            ecu.connected = false;
        }
    }

    /// Runs `job` on the adapter itself, as command macros and OBD reads do. A
    /// job may talk to other ECUs and change the adapter's settings, so the open
    /// ECU, if any, is connected again, and its session entered again, before its
    /// next request. A job run over and over, such as a dashboard's reads, doesn't
    /// pay for that each time.
    pub fn run_on_adapter<T>(&mut self, job: impl FnOnce(&mut A) -> T) -> T {
        self.forget_target();
        job(&mut self.adapter)
    }

    /// Runs `job`, which may open other ECUs, as Diagnostics does reading them all,
    /// then puts back the ECU that was open. That one is connected again, and
    /// its session entered again, before its next request.
    pub fn aside<T>(&mut self, job: impl FnOnce(&mut Self) -> T) -> T {
        let open = self.ecu.take();
        let done = job(self);
        self.ecu = open;
        self.forget_target();
        done
    }

    /// Connects to the open ECU again if the adapter was lent out since.
    fn reconnect(&mut self) -> Result<(), Error> {
        let Some(ecu) = self.ecu.as_ref().filter(|ecu| !ecu.connected) else {
            return Ok(());
        };
        let obd = ecu.file.obd.clone();
        self.connect(&obd)?;
        self.open_ecu_mut()?.connected = true;
        Ok(())
    }

    /// Looks for ECUs at every address in the database, or only those fitted to
    /// vehicle `project`: CAN first, then K-line, then Ethernet. `progress` gets the number of
    /// addresses tried, their total, and the ECU found at the last one.
    pub fn scan<R>(
        &mut self,
        db: &Database<R>,
        project: Option<&str>,
        progress: impl FnMut(usize, usize, Option<&Found>),
    ) -> Result<Vec<Found>, Error> {
        self.scan_cancellable(db, project, &AtomicBool::new(false), progress)
    }

    /// Finish the current address before stopping. Only a finished scan
    /// installs routes for subsequent reads.
    pub fn scan_cancellable<R>(
        &mut self,
        db: &Database<R>,
        project: Option<&str>,
        cancel: &AtomicBool,
        mut progress: impl FnMut(usize, usize, Option<&Found>),
    ) -> Result<Vec<Found>, Error> {
        self.ecu = None;
        self.discovered_mut().clear();
        self.connection.live_scan = false;
        let targets = scan_targets(db, project);
        let mut found = Vec::new();
        let mut routes = CanScan {
            previous_silence: std::mem::take(&mut self.connection.silent_routes),
            ..Default::default()
        };
        for (done, (bus, address)) in targets.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let identified = match bus {
                Protocol::Can => self
                    .identify_on_can(db, address, project, &mut routes)?
                    .map(|(ident, route)| (ident, Some(route))),
                Protocol::Doip => {
                    let connected = self.adapter.connect_doip(address);
                    self.identify(connected, false)?
                        .ident
                        .map(|ident| (ident, None))
                }
                _ => self
                    .identify_on_kline(address, *bus)?
                    .map(|ident| (ident, None)),
            };
            let ecu = identified.map(|(ident, can_route)| Found {
                can_route,
                address: address.clone(),
                bus: *bus,
                definition: db
                    .identify(*bus, address, &ident)
                    .map(|(href, how)| (href.to_owned(), how)),
                ident,
            });
            progress(done + 1, targets.len(), ecu.as_ref());
            found.extend(ecu);
        }
        self.adapter.close_protocol();
        stop_if(cancel)?;
        self.connection.silent_routes = routes.silent;
        self.connection.scanned = found.clone();
        self.connection.live_scan = true;
        Ok(found)
    }

    /// A closest-match search only updates unresolved entries. Discovery
    /// traffic does not count as an ordinary read.
    pub fn search_discovered<R: Read + Seek>(
        &mut self,
        db: &mut Database<R>,
        project: Option<&str>,
        cancel: &AtomicBool,
        progress: impl FnMut(Stage, usize, usize),
    ) -> Result<(), Error> {
        let mut found = std::mem::take(&mut self.connection.scanned);
        let result = self.find_closest(db, &mut found, project, cancel, progress);
        self.connection.scanned = found;
        result
    }

    /// For each ECU in `found` that wasn't identified exactly, tests the database's
    /// definitions for its address and bus, and keeps the one whose reads it
    /// answers best. Tries the likeliest first and stops at one it answers in
    /// full. Sends only reads, even in Write Mode. `progress` gets the stage, what
    /// is done of it and its total. Setting `cancel` stops with
    /// [`Error::Cancelled`]: the ECUs searched in full keep their match.
    pub fn find_closest<R: Read + Seek>(
        &mut self,
        db: &mut Database<R>,
        found: &mut [Found],
        project: Option<&str>,
        cancel: &AtomicBool,
        mut progress: impl FnMut(Stage, usize, usize),
    ) -> Result<(), Error> {
        self.ecu = None;
        let targets: Vec<(usize, Vec<String>)> = found
            .iter()
            .enumerate()
            .filter(|(_, ecu)| matches!(ecu.definition, None | Some((_, Match::Closest))))
            .map(|(at, ecu)| (at, candidates(db, ecu, project)))
            .collect();
        let total = targets.iter().map(|(_, hrefs)| hrefs.len()).sum();
        let mut done = 0;
        let mut searches = Vec::new();
        for (at, hrefs) in targets {
            let mut candidates = Candidates::default();
            for href in hrefs {
                stop_if(cancel)?;
                // Definitions that can't be read are skipped: opening one says why.
                if let Ok(mut file) = db.ecu_file(&href) {
                    found[at].apply_can_route(&mut file);
                    candidates.add(&href, &file);
                }
                done += 1;
                progress(Stage::Reading, done, total);
            }
            searches.push((at, candidates));
        }
        let total = searches.iter().map(|(_, c)| c.commands.values.len()).sum();
        let mut done = 0;
        for (at, candidates) in searches {
            let best = self.best_definition(&candidates, cancel, |checked| {
                progress(Stage::Testing, done + checked, total)
            })?;
            done += candidates.commands.values.len();
            progress(Stage::Testing, done, total);
            if best.is_some() {
                found[at].definition = best;
            }
        }
        Ok(())
    }

    /// The candidate whose reads the ECU answers the largest share of, if it
    /// answers any; the earlier one on a tie. A candidate is dropped as soon as it
    /// can't beat the best so far. `checked` gets the number of commands sent, or
    /// ruled out because no candidate left reads them.
    fn best_definition(
        &mut self,
        candidates: &Candidates,
        cancel: &AtomicBool,
        mut checked: impl FnMut(usize),
    ) -> Result<Option<(String, Match)>, Error> {
        // The commands each candidate is the last to read.
        let mut last_reads = vec![Vec::new(); candidates.definitions.len()];
        let mut last = vec![0; candidates.commands.values.len()];
        for (at, candidate) in candidates.definitions.iter().enumerate() {
            for &(command, _) in &candidate.reads {
                last[command] = at;
            }
        }
        for (command, at) in last.into_iter().enumerate() {
            last_reads[at].push(command);
        }
        // Command -> length of its positive reply, if it got one.
        let mut replies: BTreeMap<usize, Option<usize>> = BTreeMap::new();
        let mut ruled_out = 0;
        let mut link = None;
        let mut best: Option<(&str, usize, usize)> = None;
        for (candidate, last_reads) in candidates.definitions.iter().zip(&last_reads) {
            let total = candidate.reads.len();
            let (best_answered, best_reads) = best.map_or((0, 1), |(_, a, r)| (a, r));
            let beats = |answered: usize| answered * best_reads > best_answered * total;
            let answered = 'test: {
                let mut answered = 0;
                for (n, &(command, len)) in candidate.reads.iter().enumerate() {
                    if !beats(answered + total - n) {
                        break 'test None;
                    }
                    let reply = match replies.get(&command) {
                        Some(&reply) => reply,
                        None => {
                            stop_if(cancel)?;
                            if link != Some(candidate.link) {
                                link = None;
                                let (obd, session) = &candidates.links.values[candidate.link];
                                if !self.reach(obd, session)? {
                                    break 'test None;
                                }
                                link = Some(candidate.link);
                            }
                            let request = &candidates.commands.values[command].1;
                            let reply = self.probe(request)?;
                            let reply = reply.filter(|r| echoes(request, r)).map(|r| r.len());
                            replies.insert(command, reply);
                            checked(replies.len() + ruled_out);
                            reply
                        }
                    };
                    if reply.is_some_and(|reply| reply >= len) {
                        answered += 1;
                    }
                }
                Some(answered)
            };
            let unsent = last_reads
                .iter()
                .filter(|c| !replies.contains_key(c))
                .count();
            if unsent > 0 {
                ruled_out += unsent;
                checked(replies.len() + ruled_out);
            }
            if let Some(answered) = answered.filter(|&answered| beats(answered)) {
                best = Some((&candidate.href, answered, total));
                if answered == total {
                    break;
                }
            }
        }
        Ok(
            best.map(|(href, answered, reads)| {
                (href.to_owned(), Match::Tested { answered, reads })
            }),
        )
    }

    /// Connects to the ECU `obd` describes and enters `session`, if it has
    /// sessions. False if it can't connect.
    fn reach(&mut self, obd: &Obd, session: &[u8]) -> Result<bool, Error> {
        match self.connect(obd) {
            Err(Error::Adapter(e)) if e.requires_reconnect() => {
                return Err(Error::Adapter(e));
            }
            Err(_) => return Ok(false),
            Ok(()) => {}
        }
        if has_sessions(obd.protocol) {
            self.opens_session(session)?;
        }
        Ok(true)
    }

    fn identify_on_can<R>(
        &mut self,
        db: &Database<R>,
        address: &str,
        project: Option<&str>,
        scan: &mut CanScan,
    ) -> Result<Option<(AutoIdent, CanRoute)>, Error> {
        let Some((tx, rx)) = db.scan_ids(project, address) else {
            return Ok(None);
        };
        let route = CanRoute {
            tx: tx.into(),
            rx: rx.into(),
        };
        let key = route.key();
        let physical = self.adapter.physical_can();
        if physical {
            if let Some(ident) = scan.replies.get(&key) {
                return Ok(Some((ident.clone(), route)));
            }
            if scan.silent.contains(&key) {
                return Ok(None);
            }
        }
        // First establish that the bus is awake in this scan. Never learn
        // silence from short timing, adapter errors or negative responses.
        let quick = physical && !scan.replies.is_empty() && scan.previous_silence.remove(&key);
        let connected = self.adapter.connect_can(address, tx, rx, None);
        if connected.is_ok() {
            self.adapter.mark_target("SCAN", address);
        }
        let result = self.identify(connected, quick)?;
        if physical {
            if let Some(ident) = &result.ident {
                scan.replies.insert(key, ident.clone());
            } else if result.silent && !quick {
                scan.silent.insert(key);
            }
        }
        Ok(result.ident.map(|ident| (ident, route)))
    }

    /// Once `connected` to a CAN or Ethernet ECU: UDS identification, else the
    /// KWP2000 identification record (ddt4all `identify_new`, `identify_old`,
    /// `_identify_doip_ecu`).
    fn identify(
        &mut self,
        connected: Result<(), elm::Error>,
        quick: bool,
    ) -> Result<Identification, Error> {
        match connected {
            Err(e) if e.requires_reconnect() => {
                return Err(Error::Adapter(e));
            }
            Err(_) => return Ok(Identification::default()),
            Ok(()) => {}
        }
        let extended = self.scan_start(&[0x10, 0x03], quick)?;
        if extended == ScanStart::Open {
            let ident = self.read_uds_ident()?;
            // Back to the default session, so the ECU doesn't disturb later requests.
            self.probe(&[0x10, 0x01])?;
            if ident.is_some() {
                return Ok(Identification {
                    ident,
                    silent: false,
                });
            }
        }
        let legacy = self.scan_start(&AFTER_SALES, quick && extended == ScanStart::Silent)?;
        if legacy != ScanStart::Open {
            return Ok(Identification {
                ident: None,
                silent: extended == ScanStart::Silent && legacy == ScanStart::Silent,
            });
        }
        let ident = self.probe(&[0x21, 0x80])?.as_deref().and_then(kwp_ident);
        self.probe(&[0x10, 0x81])?;
        Ok(Identification {
            ident,
            silent: false,
        })
    }

    /// Reject a missing diagnostic version before querying the other DIDs.
    fn read_uds_ident(&mut self) -> Result<Option<AutoIdent>, Error> {
        let Some(diag) = self
            .probe(&[0x22, 0xF1, 0xA0])?
            .and_then(|r| r.get(3).copied())
        else {
            return Ok(None);
        };
        let Some(supplier) = self.probe(&[0x22, 0xF1, 0x8A])?.filter(|r| r.len() >= 6) else {
            return Ok(None);
        };
        let Some(soft) = self.lenient(&[0x22, 0xF1, 0x94])? else {
            return Ok(None);
        };
        let Some(version) = self.lenient(&[0x22, 0xF1, 0x95])? else {
            return Ok(None);
        };
        let field = |reply: &[u8]| {
            let bytes = reply.get(3..).unwrap_or_default();
            let end = bytes
                .iter()
                .rposition(|b| !matches!(b, 0 | 0xff | b' '))
                .map_or(0, |last| last + 1);
            text(&bytes[..end])
        };
        Ok(Some(AutoIdent {
            diagnostic_version: diag.to_string(),
            supplier_code: supplier[3..].iter().copied().map(char::from).collect(),
            soft_version: field(&soft),
            version: field(&version),
        }))
    }

    /// 5-baud init, then the KWP2000 identification record (ddt4all `scan_kwp`).
    fn identify_on_kline(
        &mut self,
        address: &str,
        bus: Protocol,
    ) -> Result<Option<AutoIdent>, Error> {
        let init = if bus == Protocol::Iso8 {
            KLineInit::Iso9141
        } else {
            KLineInit::Slow
        };
        match self.adapter.connect_kline(address, init) {
            Err(e) if e.requires_reconnect() => {
                return Err(Error::Adapter(e));
            }
            Err(_) => return Ok(None),
            Ok(()) => {}
        }
        self.adapter.mark_target("SCAN", address);
        if has_sessions(bus) {
            self.opens_session(&AFTER_SALES)?;
        }
        Ok(self.probe(&[0x21, 0x80])?.as_deref().and_then(kwp_ident))
    }

    fn opens_session(&mut self, request: &[u8]) -> Result<bool, Error> {
        Ok(self.scan_start(request, false)? == ScanStart::Open)
    }

    fn scan_start(&mut self, request: &[u8], quick: bool) -> Result<ScanStart, Error> {
        let result = if quick {
            self.adapter.quick_scan_session(request)
        } else {
            self.adapter.start_session(request)
        };
        match result {
            Ok(reply) if reply.first() == Some(&0x50) && elm::answers(request, &reply) => {
                Ok(ScanStart::Open)
            }
            Err(elm::Error::Adapter(note)) if note == "NO DATA" => Ok(ScanStart::Silent),
            Err(e) if e.requires_reconnect() => Err(Error::Adapter(e)),
            _ => Ok(ScanStart::Other),
        }
    }

    /// A scan request whose failure ddt4all ignores: the positive reply, empty for
    /// silence or a refusal, `None` only for garbled frames.
    fn lenient(&mut self, request: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        match self
            .adapter
            .request(request)
            .and_then(|reply| elm::validate(request, reply))
        {
            Ok(reply) if NegativeResponse::parse(&reply).is_none() => Ok(Some(reply)),
            Err(e) if e.requires_reconnect() => Err(Error::Adapter(e)),
            Err(elm::Error::Frames(_)) => Ok(None),
            Ok(_) | Err(_) => Ok(Some(Vec::new())),
        }
    }

    /// A scan request: the positive reply, or `None` for silence or a refusal.
    fn probe(&mut self, request: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        match self
            .adapter
            .request(request)
            .and_then(|reply| elm::validate(request, reply))
        {
            Ok(reply) if !reply.is_empty() && NegativeResponse::parse(&reply).is_none() => {
                Ok(Some(reply))
            }
            Ok(_) => Ok(None),
            Err(e) if e.requires_reconnect() => Err(Error::Adapter(e)),
            Err(_) => Ok(None),
        }
    }

    /// Opens a discovered ECU using the destination established by its scan.
    pub fn open_found(&mut self, mut file: EcuFile, found: &Found) -> Result<(), Error> {
        found.apply_can_route(&mut file);
        self.open(file)?;
        let target = &mut self.open_ecu_mut()?.target;
        target.definition = found.definition.clone();
        if target.address.eq_ignore_ascii_case(&found.address) && target.bus == found.bus {
            target.ident = found.ident.clone();
        }
        Ok(())
    }

    /// Connects to the ECU `file` describes and opens its default diagnostic session.
    pub fn open(&mut self, file: EcuFile) -> Result<(), Error> {
        self.ecu = None;
        self.connect(&file.obd)?;
        self.adapter.mark_target(&file.name, &file.obd.address);
        let sessions = diagnostic_sessions(&file);
        let session = screens_session(&sessions);
        let tester_present = file
            .requests
            .iter()
            .find(|r| {
                let name = r.name.to_lowercase();
                name.contains("tester") && name.contains("present")
            })
            .and_then(|r| hex::parse(&r.sent_bytes))
            .filter(|bytes| bytes.first() == Some(&0x3e))
            .unwrap_or_else(|| vec![0x3E]);
        self.ecu = Some(OpenEcu {
            target: Found::from_route(&file.obd),
            file,
            sessions,
            session,
            state: SessionState::Unknown,
            tester_present,
            keep_alive_answered: false,
            keep_alive_failures: 0,
            connected: true,
        });
        self.enter_session(None)
    }

    /// Connects to the ECU `obd` describes.
    fn connect(&mut self, obd: &Obd) -> Result<(), Error> {
        connect(&mut self.adapter, obd)
    }

    /// The open ECU's definition.
    pub fn ecu(&self) -> Option<&EcuFile> {
        self.ecu.as_ref().map(|ecu| &ecu.file)
    }

    /// The open ECU's diagnostic sessions, as (name, request).
    pub fn sessions(&self) -> &[(String, Vec<u8>)] {
        self.ecu.as_ref().map_or(&[], |ecu| &ecu.sessions)
    }

    /// Makes `request` the session screens are read in, and enters it.
    pub fn set_session(&mut self, request: &[u8]) -> Result<(), Error> {
        check_session(request)?;
        if matches!(self.open_ecu()?.state, SessionState::Unconfirmed(_)) {
            self.open_ecu_mut()?.state = SessionState::Unknown;
        }
        self.open_ecu_mut()?.session = request.to_vec();
        self.enter_session(None)
    }

    /// Sends a request typed by the user to the open ECU, and gives its reply. As
    /// on screens, only reads go out without Write Mode, and a negative reply is
    /// an error. A session start (10 xx) becomes the ECU's session, for screens
    /// too; anything else is sent in that session. Programming sessions and data
    /// transfers are refused: diagally doesn't reprogram ECUs.
    pub fn send_command(&mut self, request: &[u8]) -> Result<Vec<u8>, Error> {
        self.open_ecu()?;
        self.check_request(request)?;
        match *request {
            [0x10, ..] => {
                self.reconnect()?;
                // Through the adapter's session start, so it keeps this session alive.
                self.open_ecu_mut()?.state = SessionState::Unconfirmed(request.to_vec());
                let reply = elm::validate(request, self.adapter.start_session(request)?)?;
                if let Some(negative) = NegativeResponse::parse(&reply) {
                    return Err(Error::Refused(negative));
                }
                let ecu = self.open_ecu_mut()?;
                ecu.session = request.to_vec();
                ecu.state = SessionState::Active(request.to_vec());
                Ok(reply)
            }
            _ => {
                self.enter_session(None)?;
                let reply = self.send(request)?;
                self.record_reply(request, &reply);
                Ok(reply)
            }
        }
    }

    fn record_reply(&mut self, request: &[u8], reply: &[u8]) {
        if let Some(ecu) = &self.ecu {
            self.connection.record_reply(&ecu.target, request, reply);
        }
    }

    /// Keeps the ECU's session open while nothing else is sent: ddt4all sends this
    /// every 1.5 s.
    pub fn tester_present(&mut self) -> Result<(), Error> {
        let ecu = self.open_ecu()?;
        if !has_sessions(ecu.file.obd.protocol) {
            return Ok(());
        }
        let request = ecu.tester_present.clone();
        let result = self.send(&request);
        // A silent ECU may deliberately suppress tester-present replies. Count
        // silence only after an actual answer. A bus failure needs no such proof.
        let ecu = self.open_ecu_mut()?;
        let lost = match &result {
            Ok(reply) => {
                ecu.keep_alive_answered |= !reply.is_empty();
                false
            }
            Err(Error::Adapter(elm::Error::Adapter(note))) => {
                note.contains("CAN ERROR")
                    || note.contains("BUS ERROR")
                    || (note == "NO DATA" && ecu.keep_alive_answered)
            }
            Err(Error::Adapter(elm::Error::Frames(crate::proto::isotp::Error::NoReply))) => {
                ecu.keep_alive_answered
            }
            _ => false,
        };
        ecu.keep_alive_failures = if lost { ecu.keep_alive_failures + 1 } else { 0 };
        if ecu.keep_alive_failures >= 3 {
            self.forget_vehicle();
            return Err(Error::CommunicationLost);
        }
        match result {
            // A definition from another model can name a form this ECU refuses, such
            // as 3E 01 to a UDS ECU: the standard one keeps its session open instead.
            Err(Error::Refused(negative))
                if negative.code == 0x12 && request != UDS_TESTER_PRESENT =>
            {
                self.open_ecu_mut()?.tester_present = UDS_TESTER_PRESENT.to_vec();
                self.tester_present()
            }
            Err(Error::Refused(_)) => Ok(()),
            result => result.map(drop),
        }
    }

    // A late reply to the previous screen can arrive first. Retry only a single
    // identifier read, never the opening sequence or a mutating request.
    fn screen_request(&mut self, request: &[u8]) -> Result<Vec<u8>, Error> {
        match self.send_prepared(request) {
            Err(Error::Adapter(elm::Error::Mismatch))
                if matches!(request, [0x21, _] | [0x22, _, _]) =>
            {
                self.send(request)
            }
            reply => reply,
        }
    }

    /// Sends a screen's opening requests, each after its delay.
    pub fn open_screen(&mut self, screen: &Screen) -> Result<(), Error> {
        self.enter_session(None)?;
        let requests = self.prepare_sequence(&screen.presend, &BTreeMap::new())?;
        for (send, request) in screen.presend.iter().zip(requests) {
            thread::sleep(delay(&send.delay));
            let reply = self.screen_request(&request)?;
            self.record_reply(&request, &reply);
        }
        Ok(())
    }

    /// Reads everything a screen displays, sending each of its requests once.
    /// Requests sent only on demand are skipped.
    pub fn read_screen(
        &mut self,
        screen: &Screen,
    ) -> Result<BTreeMap<String, RequestValues>, Error> {
        self.enter_session(None)?;
        let names: BTreeSet<&str> = screen.displays.iter().map(|d| d.request.as_str()).collect();
        let mut read = BTreeMap::new();
        for name in names {
            let file = &self.open_ecu()?.file;
            let Some(request) = file.request(name) else {
                let problem = Some("not in the ECU file".to_owned());
                read.insert(
                    name.to_owned(),
                    RequestValues {
                        values: BTreeMap::new(),
                        problem,
                    },
                );
                continue;
            };
            if request.manual_send {
                continue;
            }
            let bytes = file.build_request(request, &[]);
            // A reading earlier in the poll must never cause a later display
            // request to run a routine or change a setting automatically.
            if bytes
                .as_ref()
                .is_ok_and(|b| verification::changes_unit(b, file.obd.protocol))
            {
                continue;
            }
            let values = match bytes {
                Ok(bytes) => {
                    let reply = self.screen_request(&bytes);
                    self.decode(name, &bytes, reply)?
                }
                Err(error) => self.decode(name, &[], Err(error.into()))?,
            };
            read.insert(name.to_owned(), values);
        }
        Ok(read)
    }

    /// Sends a button's requests in order, each after its delay, filling in the
    /// `inputs` (data name -> value) each request takes. The UI shows the
    /// button's messages first. Stops at the first refusal.
    pub fn press_button(
        &mut self,
        button: &Button,
        inputs: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, RequestValues>, Error> {
        self.enter_session(None)?;
        let mut replies = BTreeMap::new();
        let requests = self.prepare_sequence(&button.send, inputs)?;
        for (send, request) in button.send.iter().zip(requests) {
            thread::sleep(delay(&send.delay));
            let reply = self.send_prepared(&request);
            self.log_written(&send.request, inputs, &reply);
            replies.insert(
                send.request.clone(),
                self.decode(&send.request, &request, Ok(reply?))?,
            );
        }
        Ok(replies)
    }

    /// Logs the inputs request `name` sent, as ddt4all logs a button's writes,
    /// whatever the ECU made of them.
    fn log_written(
        &mut self,
        name: &str,
        inputs: &BTreeMap<String, String>,
        reply: &Result<Vec<u8>, Error>,
    ) {
        let (Some(log), Some(ecu)) = (self.screen_log.as_mut(), self.ecu.as_ref()) else {
            return;
        };
        let Some(request) = ecu.file.request(name) else {
            return;
        };
        let values = filled(request, inputs);
        if !values.is_empty() {
            log.written(
                &values,
                matches!(
                    reply,
                    Err(Error::Blocked(_) | Error::Adapter(elm::Error::UnverifiedTarget))
                ),
            );
        }
    }

    /// Reads the ECU's faults, in the after-sales session as ddt4all does.
    pub fn read_faults(&mut self) -> Result<Vec<Fault>, Error> {
        self.read_fault_list().map(|list| list.faults)
    }

    /// A saved car can supply a route for a read, but its stored identification
    /// cannot establish that this controller is still installed.
    pub fn fault_history_key(
        &self,
        address: &str,
        bus: Protocol,
        file: &EcuFile,
    ) -> Option<String> {
        if !self.connection.live_scan {
            return None;
        }
        let found = self
            .discovered()
            .iter()
            .find(|f| f.address == address && f.bus == bus)?;
        found.fault_history_key(file, bus == Protocol::Can && self.can_line() == Some(true))
    }

    pub fn read_fault_list(&mut self) -> Result<crate::db::FaultList, Error> {
        let file = &self.open_ecu()?.file;
        let request = file
            .fault_read_request()
            .ok_or_else(|| Error::Missing("request to read faults".into()))?;
        let (name, mut bytes) = (request.name.clone(), file.build_request(request, &[])?);
        let more = request.inputs.get("MoreDTC").map(|item| item.first_byte);
        let record_len = request.shift_bytes_count;
        self.enter_session(Some(&AFTER_SALES))?;
        let mut reply = self.send_for_faults(&bytes)?;
        // Only the count-based read has a two-byte page header. Never
        // overwrite a service byte or infer a continuation for UDS 19 02.
        if let (Some(position), [0x17 | 0x18, ..], [service, count, ..]) =
            (more, bytes.as_slice(), reply.as_slice())
        {
            let service = *service;
            let needed = usize::from(*count)
                .checked_mul(record_len)
                .and_then(|len| len.checked_add(2))
                .ok_or(Error::Undecodable)?;
            if reply.len() < needed {
                if position < 2 || record_len == 0 {
                    return Err(Error::Undecodable);
                }
                *bytes.get_mut(position - 1).ok_or(Error::Undecodable)? = 0xff;
                let mut seen = BTreeSet::from([reply[2..].to_vec()]);
                for _ in 0..50 {
                    let page = self.send_for_faults(&bytes)?;
                    let records = page.get(2..).ok_or(Error::Undecodable)?;
                    if page[0] != service
                        || records.is_empty()
                        || records.len() % record_len != 0
                        || !seen.insert(records.to_vec())
                    {
                        return Err(Error::Undecodable);
                    }
                    reply.extend_from_slice(records);
                    if reply.len() >= needed {
                        break;
                    }
                }
                if reply.len() != needed {
                    return Err(Error::Undecodable);
                }
            }
        }
        let file = &self.open_ecu()?.file;
        let request = file.request(&name).expect("still there");
        let faults = file
            .decode_fault_list(request, &reply)
            .ok_or(Error::Undecodable)?;
        self.record_reply(&bytes, &reply);
        Ok(faults)
    }

    /// Clears all of the ECU's faults, in its screens' session as ddt4all does.
    pub fn clear_faults(&mut self) -> Result<(), Error> {
        let request = self.open_ecu()?.file.fault_clear_request()?;
        allowed(&request, self.expert)?;
        self.enter_session(None)?;
        thread::sleep(CLEAR_DELAY);
        self.send_for_faults(&request).map(drop)
    }

    /// Sends a fault request. An ECU that refuses it in the current session
    /// (codes 7E, 7F) gets it again in the default session: some UDS ECUs ignore
    /// the after-sales session and keep their faults to the default one.
    fn send_for_faults(&mut self, request: &[u8]) -> Result<Vec<u8>, Error> {
        match self.send(request) {
            Err(Error::Refused(negative)) if matches!(negative.code, 0x7E | 0x7F) => {
                self.enter_session(Some(&DEFAULT_SESSION))?;
                self.send(request)
            }
            result => result,
        }
    }

    /// Enters `session`, or the screens' session, unless already in it. ISO 9141
    /// ECUs have none (ddt4all `startDiagnosticSession`).
    fn enter_session(&mut self, session: Option<&[u8]>) -> Result<(), Error> {
        self.reconnect()?;
        let ecu = self.open_ecu()?;
        let wanted = session.map_or_else(|| ecu.session.clone(), <[u8]>::to_vec);
        if !has_sessions(ecu.file.obd.protocol)
            || matches!(&ecu.state, SessionState::Active(last)|SessionState::Unconfirmed(last) if *last==wanted)
        {
            return Ok(());
        }
        // Some legacy ECUs allow reads even when they refuse session control.
        check_session(&wanted)?;
        self.open_ecu_mut()?.state = SessionState::Unconfirmed(wanted.clone());
        match self.adapter.start_session(&wanted) {
            Err(e) if e.requires_reconnect() => return Err(Error::Adapter(e)),
            Ok(reply) if reply.first() == Some(&0x50) && elm::answers(&wanted, &reply) => {
                self.open_ecu_mut()?.state = SessionState::Active(wanted)
            }
            _ => {}
        }
        Ok(())
    }

    // Build every request first so cancelling the backup also stops earlier
    // steps in a button or screen's opening sequence.
    fn prepare_sequence(
        &mut self,
        sends: &[crate::db::Send],
        inputs: &BTreeMap<String, String>,
    ) -> Result<Vec<Vec<u8>>, Error> {
        let file = &self.open_ecu()?.file;
        let mut requests = Vec::with_capacity(sends.len());
        for send in sends {
            let name = &send.request;
            let request = file
                .request(name)
                .ok_or_else(|| Error::Missing(format!("request {name:?}")))?;
            requests.push(file.build_request(request, &filled(request, inputs))?);
        }
        self.prepare_editor(requests.iter().map(Vec::as_slice))?;
        Ok(requests)
    }

    fn decode(
        &mut self,
        name: &str,
        bytes: &[u8],
        reply: Result<Vec<u8>, Error>,
    ) -> Result<RequestValues, Error> {
        let file = &self.open_ecu()?.file;
        let request = file.request(name).expect("looked up before sending");
        Ok(match reply {
            Ok(reply) => {
                let values = file.decode_response(request, &reply);
                if values.values().flatten().any(|s| !s.trim().is_empty()) {
                    self.record_reply(bytes, &reply);
                }
                RequestValues {
                    values,
                    problem: None,
                }
            }
            Err(Error::Adapter(e)) if e.requires_reconnect() => {
                return Err(Error::Adapter(e));
            }
            Err(e) => RequestValues {
                values: request
                    .outputs
                    .keys()
                    .map(|data| (data.clone(), None))
                    .collect(),
                problem: Some(e.to_string()),
            },
        })
    }

    fn check_request(&self, request: &[u8]) -> Result<(), Error> {
        // Safir ISO8 uses 33 xx for live data. Other protocols use 33 for routines.
        if matches!(request, [0x33, _]) && self.open_ecu()?.file.obd.protocol == Protocol::Iso8 {
            return Ok(());
        }
        allowed(request, self.expert)
    }

    /// Sends a request, refusing services that can change the ECU outside Write Mode,
    /// and turning a negative reply into an error. An ECU that doesn't answer
    /// may have lost its session with the ignition: the next request starts it again.
    fn send(&mut self, request: &[u8]) -> Result<Vec<u8>, Error> {
        if backup::configuration(request) {
            self.prepare_editor([request])?;
        }
        self.send_prepared(request)
    }

    fn send_prepared(&mut self, request: &[u8]) -> Result<Vec<u8>, Error> {
        self.check_request(request)?;
        self.reconnect()?;
        let target = &self.open_ecu()?.target;
        if request[0] == crate::obd::CLEAR {
            return Err(elm::Error::UnverifiedTarget.into());
        }
        if verification::changes_unit(request, target.bus) {
            self.connection.require_read(target)?;
            self.mark_write_attempt();
        }
        let reply = self.adapter.request(request);
        if let (Err(error), Some(ecu)) = (&reply, &mut self.ecu)
            && (error.requires_reconnect() || matches!(error, elm::Error::Adapter(_)))
        {
            ecu.state = SessionState::Unknown;
        }
        let reply = reply?;
        // DoIP acknowledges delivery but the ECU suppresses its positive reply.
        if request == [0x3e, 0x80] && reply.is_empty() {
            return Ok(reply);
        }
        let reply = elm::validate(request, reply)?;
        match NegativeResponse::parse(&reply) {
            Some(negative) => Err(Error::Refused(negative)),
            None => Ok(reply),
        }
    }

    fn open_ecu(&self) -> Result<&OpenEcu, Error> {
        self.ecu.as_ref().ok_or(Error::NoEcuOpen)
    }

    fn open_ecu_mut(&mut self) -> Result<&mut OpenEcu, Error> {
        self.ecu.as_mut().ok_or(Error::NoEcuOpen)
    }
}

/// The ECU's diagnostic sessions as ddt4all lists them: after-sales (10 C0), then
/// each StartDiagnosticSession request, once per session name if it takes one.
pub fn diagnostic_sessions(file: &EcuFile) -> Vec<(String, Vec<u8>)> {
    let mut sessions = vec![(
        "After sales (default) [10C0]".to_owned(),
        AFTER_SALES.to_vec(),
    )];
    let mut add = |name: &str, bytes: Vec<u8>| {
        if check_session(&bytes).is_ok() {
            sessions.push((format!("{name} [{}]", hex::upper(&bytes)), bytes));
        }
    };
    for request in &file.requests {
        let upper = request.name.to_uppercase();
        if !(upper.contains("START") && upper.contains("DIAG") && upper.contains("SESSION")) {
            continue;
        }
        let mut named = false;
        for input in request.inputs.keys() {
            let upper = input.to_uppercase();
            if !(upper.contains("SESSION") && upper.contains("NAME")) {
                continue;
            }
            let Some(data) = file.data.get(input) else {
                continue;
            };
            for label in data.lists.values() {
                if let Ok(bytes) = file.build_request(request, &[(input, label)]) {
                    add(label, bytes);
                    named = true;
                }
            }
        }
        if !named && let Ok(bytes) = file.build_request(request, &[]) {
            add(&request.name, bytes);
        }
    }
    sessions
}

/// Connects `adapter` to the ECU `obd` describes.
pub fn connect<A: Adapter + ?Sized>(adapter: &mut A, obd: &Obd) -> Result<(), Error> {
    if obd.address == "00" {
        return Err(Error::Unsupported(
            "an ECU file without a diagnostic address".into(),
        ));
    }
    match obd.protocol {
        Protocol::Can => {
            if obd.send_id.is_empty() || obd.recv_id.is_empty() {
                return Err(Error::Missing("CAN route. Scan this ECU first".into()));
            }
            // At the car's own speed: the definition's is that of the cars it was
            // written for, and often a placeholder (10400). Sending at a wrong one
            // fills the bus with errors.
            adapter.connect_can(&obd.address, &obd.send_id, &obd.recv_id, None)?;
        }
        Protocol::Kwp2000 => {
            let init = if obd.fastinit {
                KLineInit::Fast
            } else {
                KLineInit::Slow
            };
            adapter.connect_kline(&obd.address, init)?;
        }
        Protocol::Iso8 => {
            let init = match obd
                .slow_init
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(address) => KLineInit::Iso9141At(
                    u8::from_str_radix(address, 16)
                        .map_err(|_| Error::Unsupported("Invalid ISO8 wake-up address".into()))?,
                ),
                None => KLineInit::Iso9141,
            };
            adapter.connect_kline(&obd.address, init)?;
        }
        Protocol::Doip => adapter.connect_doip(&obd.address)?,
        Protocol::Other => return Err(Error::Unsupported("this ECU's protocol".into())),
    }
    Ok(())
}

/// Whether `request` may be sent: services that can change an ECU need Write Mode.
pub fn allowed(request: &[u8], expert: bool) -> Result<(), Error> {
    let service = *request
        .first()
        .ok_or_else(|| Error::Missing("request bytes".into()))?;
    if service == 0x10 {
        return check_session(request);
    }
    if TRANSFERS.contains(&service) {
        return Err(Error::Unsupported("reprogramming".into()));
    }
    if !expert && !SAFE_SERVICES.contains(&service) {
        return Err(Error::Blocked(service));
    }
    Ok(())
}

fn check_session(request: &[u8]) -> Result<(), Error> {
    match request {
        [0x10, kind, ..] if !PROGRAMMING_SESSIONS.contains(kind) => Ok(()),
        [0x10, _, ..] => Err(Error::Unsupported("reprogramming".into())),
        _ => Err(Error::Unsupported("invalid session".into())),
    }
}

fn has_sessions(protocol: Protocol) -> bool {
    matches!(protocol, Protocol::Can | Protocol::Kwp2000 | Protocol::Doip)
}

/// The session screens are read in: extended diagnostic if the ECU has one, else
/// after-sales.
fn screens_session(sessions: &[(String, Vec<u8>)]) -> Vec<u8> {
    sessions
        .iter()
        .find(|(name, _)| name.to_uppercase().contains("EXTENDED"))
        .unwrap_or(&sessions[0])
        .1
        .clone()
}

/// [`Error::Cancelled`] once `cancel` is set.
fn stop_if(cancel: &AtomicBool) -> Result<(), Error> {
    if cancel.load(Ordering::Relaxed) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

/// Addresses to scan: the vehicle's, or every one in the database. Addresses 00
/// and FF are whole networks, not ECUs.
fn scan_targets<R>(db: &Database<R>, project: Option<&str>) -> Vec<(Protocol, String)> {
    let all = match project {
        Some(project) => db.addresses_for_project(project),
        None => db
            .ecus
            .values()
            .map(|ecu| (ecu.protocol, ecu.address.as_str()))
            .collect(),
    };
    all.into_iter()
        .filter(|(bus, address)| {
            matches!(
                bus,
                Protocol::Can | Protocol::Kwp2000 | Protocol::Iso8 | Protocol::Doip
            ) && !matches!(*address, "00" | "FF")
        })
        .map(|(bus, address)| (bus, address.to_owned()))
        .collect()
}

/// The definitions an ECU could be, at its address and on its bus, likeliest
/// first: its closest match, then those sharing most of its identity, then those
/// fitted to vehicle `project`.
pub fn candidates<R>(db: &Database<R>, ecu: &Found, project: Option<&str>) -> Vec<String> {
    let guess = ecu.definition.as_ref().map(|(href, _)| href);
    let mut hrefs: Vec<(&String, &EcuEntry)> = db
        .ecus
        .iter()
        .filter(|(_, entry)| {
            entry.protocol == ecu.bus && entry.address.eq_ignore_ascii_case(&ecu.address)
        })
        .collect();
    hrefs.sort_by_cached_key(|&(href, entry)| {
        let shared = entry
            .autoidents
            .iter()
            .map(|known| known.shared(&ecu.ident))
            .max();
        let fitted = project.is_some_and(|project| entry.is_for(project));
        Reverse((Some(href) == guess, shared, fitted))
    });
    hrefs.into_iter().map(|(href, _)| href.clone()).collect()
}

/// `reply` is a positive reply to `request`, echoing its identifier.
fn echoes(request: &[u8], reply: &[u8]) -> bool {
    reply.first() == Some(&(request[0] + 0x40)) && reply.get(1..request.len()) == request.get(1..)
}

/// ddt4all's reading of a KWP2000 identification record (`21 80` reply, `check_ecu`).
fn kwp_ident(reply: &[u8]) -> Option<AutoIdent> {
    let (diag, supplier, soft, version) = match reply.len() {
        20.. => (reply[7], &reply[8..12], &reply[16..18], &reply[18..20]),
        15.. => (reply[2], &reply[3..7], &reply[7..11], &reply[11..15]),
        _ => return None,
    };
    Some(AutoIdent {
        diagnostic_version: diag.to_string(),
        supplier_code: text(supplier),
        soft_version: hex::upper(soft),
        version: hex::upper(version),
    })
}

/// Text in an ECU reply; invalid UTF-8 is dropped, as in ddt4all.
fn text(bytes: &[u8]) -> String {
    bytes.utf8_chunks().map(|chunk| chunk.valid()).collect()
}

/// The `(data, value)` inputs that `request` sends.
fn filled<'a>(request: &Request, inputs: &'a BTreeMap<String, String>) -> Vec<(&'a str, &'a str)> {
    inputs
        .iter()
        .filter(|(data, _)| request.inputs.contains_key(*data))
        .map(|(data, value)| (data.as_str(), value.as_str()))
        .collect()
}

/// A layout delay in milliseconds; ddt4all's are decimal text.
fn delay(text: &str) -> Duration {
    Duration::from_secs_f64(text.trim().parse::<f64>().unwrap_or(0.0).max(0.0) / 1000.0)
}

#[cfg(test)]
mod tests;
