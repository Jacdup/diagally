//! ELM327 adapter driver: AT commands over a `Transport`, carrying diagnostic
//! requests over CAN (ISO-TP) or K-line. Port of ddt4all's `elm.py`. STN-based
//! adapters (OBDLink and others) are found when opened and do ISO-TP themselves
//! (`stn`).
//!
//! Adapter-specific options and restrictions are listed in docs/not-ported.md.

use std::fmt;
use std::io;
use std::ops::ControlFlow;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crate::hex;
use crate::proto::NegativeResponse;
use crate::proto::isotp;
use crate::transport::{self, Link, SerialPort, Tcp, Transport};

mod activity;
pub use activity::{Activity, status_query};
mod adapter_io;
mod command;
pub(crate) mod log;
mod options;
mod transaction;
pub(crate) use transaction::answers;
pub use transaction::validate;
use transaction::{Reply, select_reply};
mod renolink;
mod stn;
pub use log::SessionLog;
use stn::{Kind, Stn};

/// Longest wait for the adapter's prompt.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(5);
/// Prompt wait when probing a serial port at speeds less likely to be right.
const PROBE_TIMEOUT: Duration = Duration::from_millis(1500);
/// Silence after which the session request is resent on CAN, as in ddt4all.
const KEEP_ALIVE: Duration = Duration::from_secs(4);
/// Longest an ECU may stay silent after "response pending" (UDS P2* server).
const PENDING_TIMEOUT: Duration = Duration::from_secs(5);
/// How soon the car's CAN speed may be looked for again, so that scanning a car
/// without CAN isn't slowed down at every address.
const LOOK_AGAIN: Duration = Duration::from_secs(10);
/// How long a bus listener waits for a frame before it may stop.
const SNIFF_POLL: Duration = Duration::from_millis(100);
/// Tester present that wants no reply: sent to keep the adapter listening.
const LISTEN: &str = "023E80";
/// Reads that may be counted (`Elm::counted_read`): sessions, identification,
/// data and tester present. Not faults: ECUs often answer those late.
const COUNTED: [u8; 5] = [0x10, 0x1A, 0x21, 0x22, 0x3E];
/// Serial speeds to try after the user's choice, in ddt4all's order.
const BAUD_RATES: [u32; 8] = [
    38400, 115_200, 230_400, 57600, 9600, 500_000, 1_000_000, 2_000_000,
];

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// Something answered, but not an ELM327.
    NotElm(String),
    /// No prompt after this command.
    Timeout(String),
    /// The adapter reported a problem instead of a reply, e.g. "NO DATA".
    Adapter(String),
    /// The ECU's reply frames don't add up.
    Frames(isotp::Error),
    /// An argument the adapter can't take, e.g. a CAN ID that isn't hex.
    Invalid(String),
    Configuration(String),
    Mismatch,
    PendingTimeout,
    Desynchronized,
    NegativeReply(u8),
    UnsupportedService,
    UnverifiedTarget,
    BackupStopped,
    StpxUnsupported,
    NotConnected,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "adapter connection failed: {e}"),
            Self::NotElm(said) => write!(f, "not an ELM327 adapter (it said {said:?})"),
            Self::Timeout(command) => write!(f, "the adapter did not answer {command}"),
            Self::Adapter(message) => write!(f, "the adapter reported {message}"),
            Self::Frames(e) => e.fmt(f),
            Self::Invalid(reason) => f.write_str(reason),
            Self::Configuration(c) => write!(f, "adapter configuration failed at {c}"),
            Self::Mismatch => f.write_str("reply does not match request"),
            Self::PendingTimeout => f.write_str("ECU response pending timed out"),
            Self::Desynchronized => f.write_str("adapter lost synchronization, reconnect required"),
            Self::NegativeReply(code) => write!(f, "Negative response {code:02X}"),
            Self::UnsupportedService => f.write_str("Service unavailable on this ECU"),
            Self::BackupStopped => f.write_str("Change stopped before writing the settings."),
            Self::UnverifiedTarget => {
                f.write_str("Read data from this control unit before making changes.")
            }
            Self::StpxUnsupported => f.write_str("adapter refused STPX"),
            Self::NotConnected => f.write_str("no ECU connected"),
        }
    }
}

impl Error {
    pub fn requires_reconnect(&self) -> bool {
        matches!(
            self,
            Self::Io(_) | Self::Configuration(_) | Self::NotConnected | Self::Desynchronized
        )
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Frames(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanBitRate {
    Kbps500,
    Kbps250,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KLineInit {
    /// KWP2000 fast init.
    Fast,
    /// KWP2000 5-baud init, falling back to fast init.
    Slow,
    /// ISO 9141-2, 5-baud init.
    Iso9141,
    /// The five-baud wake-up address differs from the message header.
    Iso9141At(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Bus {
    None,
    Can {
        request_id: String,
        response_id: String,
        /// `None` for the car's own, `Elm::car_rate`.
        rate: Option<CanBitRate>,
    },
    KLine {
        address: String,
        init: KLineInit,
    },
}

/// Whether the adapter hands over a reply at once when told how many frames it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Counting {
    Untried,
    Works,
    Off,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Flow {
    Unknown,
    Auto,
    Counted,
    Manual,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Rate {
    Unknown,
    Probing,
    Confirmed(CanBitRate),
    Fixed(CanBitRate),
}
impl Rate {
    fn speed(self) -> CanBitRate {
        match self {
            Self::Unknown => CanBitRate::Kbps500,
            Self::Probing => CanBitRate::Kbps250,
            Self::Confirmed(rate) | Self::Fixed(rate) => rate,
        }
    }
}

pub struct Elm<T> {
    transport: T,
    pub(crate) activity: Activity,
    pub(crate) macro_log: Option<std::fs::File>,
    can_timeout: String,
    second_line: bool,
    host_frames: bool,
    prompt_timeout: Duration,
    // Only opening a fresh transport can restore synchronization.
    synchronized: bool,
    identity: String,
    bus: Bus,
    /// The speed of the car's CAN bus, as far as known.
    car_rate: Rate,
    baud: Option<u32>,
    /// When `car_rate` was last looked for.
    looked: Option<Instant>,
    /// The connected ECU has answered.
    answered: bool,
    flow: Flow,
    counting: Counting,
    /// Counted replies of the connected ECU don't add up: some ECUs also
    /// broadcast on their reply ID.
    uncounted: bool,
    /// Resent after `keep_alive` of silence to keep the ECU's session open.
    session: Option<Vec<u8>>,
    last_command: Instant,
    keep_alive: Duration,
    pending_timeout: Duration,
    /// Read faults with status mask AF (`with_fault_mask`). ddt4all turns this
    /// off on STN adapters with STPX, which carry the full list.
    mask_fault_reads: bool,
    /// The STN chip of an OBDLink or other STN-based adapter.
    stn: Option<Stn>,

    log: Option<SessionLog>,
}

impl Elm<Link<Box<dyn SerialPort>>> {
    /// Opens an ELM327 on a serial port (USB, or a Bluetooth adapter's serial
    /// port), trying `baud_rate` first and then the usual adapter speeds. Records
    /// it all in `log`.
    pub fn open_serial(path: &str, baud_rate: u32, log: Option<SessionLog>) -> Result<Self, Error> {
        Self::probe_serial(baud_rate, log, |rate| transport::open_serial(path, rate))
    }

    /// The serial speed it answered at.
    pub fn baud_rate(&self) -> Option<u32> {
        self.baud
    }
}

impl Elm<Link<Tcp>> {
    /// Opens a WiFi ELM327, usually at 192.168.0.10:35000. Records it all in `log`.
    pub fn open_tcp(address: &str, mut log: Option<SessionLog>) -> Result<Self, Error> {
        let link = transport::open_tcp(address)?;
        let mut elm = Self::init_within(link, None, &mut log)?;
        elm.detect_stn()?;
        Ok(elm)
    }
}

impl<T: Transport> Elm<T> {
    fn probe_serial(
        baud_rate: u32,
        mut log: Option<SessionLog>,
        mut open: impl FnMut(u32) -> io::Result<T>,
    ) -> Result<Self, Error> {
        let rates =
            std::iter::once(baud_rate).chain(BAUD_RATES.into_iter().filter(|&r| r != baud_rate));
        let mut last_error = None;
        let mut first_open = true;
        for rate in rates {
            if let Some(log) = &mut log {
                log.mark(&format!("Open at {rate} baud"));
            }
            // At the likely speed the adapter may still be resetting after the last
            // session: the Renolink cable takes 4 s.
            let link = match open(rate) {
                Ok(link) => link,
                Err(e) => {
                    if let Some(log) = &mut log {
                        log.mark(&format!("Open failed: {e}"))
                    }
                    if matches!(
                        e.kind(),
                        io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported
                    ) {
                        last_error = Some(Error::Io(e));
                        continue;
                    }
                    return Err(e.into());
                }
            };
            let wait = if first_open {
                first_open = false;
                PROMPT_TIMEOUT
            } else {
                PROBE_TIMEOUT
            };
            match Self::init_within(link, Some(wait), &mut log) {
                Err(e @ Error::NotElm(_)) => last_error = Some(e),
                Ok(mut elm) => {
                    elm.baud = Some(rate);
                    elm.detect_stn()?;
                    return Ok(elm);
                }
                Err(e) => return Err(e),
            }
        }
        Err(last_error.expect("tried at least one speed"))
    }

    /// Resets and identifies the adapter.
    pub fn init(transport: T) -> Result<Self, Error> {
        let mut elm = Self::init_within(transport, None, &mut None)?;
        elm.detect_stn()?;
        Ok(elm)
    }

    /// Takes `log`, unless it fails. With `probe`, the serial speed may be wrong,
    /// and the adapter gets that long to show it's right.
    fn init_within(
        transport: T,
        probe: Option<Duration>,
        log: &mut Option<SessionLog>,
    ) -> Result<Self, Error> {
        let mut elm = Self::new(transport);
        elm.log = log.take();
        if let Err(e) = elm.identify(probe) {
            *log = elm.log;
            return Err(e);
        }
        Ok(elm)
    }

    fn identify(&mut self, probe: Option<Duration>) -> Result<(), Error> {
        // Collect whatever an earlier session left unread; the next write drops it.
        self.transport
            .read_until(b'>', Duration::from_millis(500))?;
        // At the wrong speed no prompt comes back. A quick question finds out before
        // the reset, which the Renolink cable takes 4 s over.
        if let Some(wait) = probe {
            let answer = self.raw_within(command::READ_FIRMWARE_ID, wait)?;
            if !answer.contains('>') {
                let said: Vec<_> = reply_lines(&answer, command::READ_FIRMWARE_ID).collect();
                return Err(Error::NotElm(said.join(" | ")));
            }
        }
        let timeout = PROMPT_TIMEOUT;
        let reset = self.raw_within(command::RESET_ADAPTER, timeout)?;
        let version = self.raw_within(command::READ_FIRMWARE_ID, timeout)?;
        self.identity = match elm_line(&version, command::READ_FIRMWARE_ID)
            .or_else(|| elm_line(&reset, command::RESET_ADAPTER))
        {
            Some(identity) => identity,
            // Some clones only name themselves here.
            None => {
                let description = self.raw_within(command::READ_ADAPTER_DESCRIPTION, timeout)?;
                if !description.trim_end().ends_with('>') {
                    return Err(Error::NotElm("incomplete description".into()));
                }
                elm_line(&description, command::READ_ADAPTER_DESCRIPTION).ok_or_else(|| {
                    let said = [
                        (&reset, command::RESET_ADAPTER),
                        (&version, command::READ_FIRMWARE_ID),
                        (&description, command::READ_ADAPTER_DESCRIPTION),
                    ]
                    .into_iter()
                    .flat_map(|(reply, command)| reply_lines(reply, command))
                    .collect::<Vec<_>>();
                    Error::NotElm(said.join(" | "))
                })?
            }
        };
        if !reset.trim_end().ends_with('>') || !version.trim_end().ends_with('>') {
            return Err(Error::NotElm("incomplete reset or identity".into()));
        }
        Ok(())
    }

    fn new(transport: T) -> Self {
        Self {
            transport,
            activity: Activity::default(),
            macro_log: None,
            can_timeout: command::NORMAL_REPLY_TIMEOUT.into(),
            second_line: false,
            host_frames: false,
            prompt_timeout: PROMPT_TIMEOUT,
            synchronized: true,
            identity: String::new(),
            bus: Bus::None,
            car_rate: Rate::Unknown,
            baud: None,
            looked: None,
            answered: false,
            flow: Flow::Auto,
            counting: Counting::Untried,
            uncounted: false,
            session: None,
            last_command: Instant::now(),
            keep_alive: KEEP_ALIVE,
            pending_timeout: PENDING_TIMEOUT,
            mask_fault_reads: true,
            stn: None,

            log: None,
        }
    }

    /// Sends a line to the adapter as typed, such as "AT SH 69F", and returns
    /// its reply's lines. As it may change any setting, the next connection sets
    /// everything again.
    pub fn command(&mut self, line: &str) -> Result<String, Error> {
        self.hold_flow_control(false)?;
        let reply = self.raw(line)?;
        if status_query(line).is_none() {
            self.invalidate();
        }
        self.ensure_sync()?;
        Ok(reply_lines(&reply, line).collect::<Vec<_>>().join("\n"))
    }

    /// Resets the adapter before it is let go, as ddt4all does, so it stops
    /// whatever it was doing for the session, such as keeping a K-line ECU
    /// awake. Its reply isn't awaited, and a link that has failed is left be.
    pub fn close(&mut self) {
        self.invalidate();
        if self.synchronized {
            let _ = self.write_command(command::RESET_ADAPTER);
        }
    }

    /// Ends the protocol, as ddt4all does after a scan, so the adapter stops
    /// keeping the last ECU awake. The next connection sets everything again.
    pub fn close_protocol(&mut self) {
        self.invalidate();
        let _ = self.raw(command::CLOSE_PROTOCOL);
    }

    /// Shared by ECU Edit and OBD for this physical connection.
    pub(crate) fn known_rate(&self) -> Option<CanBitRate> {
        match self.car_rate {
            Rate::Confirmed(r) | Rate::Fixed(r) => Some(r),
            _ => None,
        }
    }
    pub(crate) fn confirm_rate(&mut self, rate: CanBitRate) {
        if self.known_rate().is_none() {
            self.car_rate = Rate::Confirmed(rate)
        }
    }

    /// Fix the speed for this adapter connection, or start discovery again.
    pub fn set_can_rate(&mut self, rate: Option<CanBitRate>) {
        self.invalidate();
        self.car_rate = rate.map_or(Rate::Unknown, Rate::Fixed);
        self.looked = None;
    }

    /// The adapter's own description, e.g. "ELM327 v1.5".
    pub fn identity(&self) -> &str {
        &self.identity
    }

    /// Talks to the ECU with these CAN IDs (hex, 11- or 29-bit) from now on, at
    /// `rate`, or at the car's own speed, which `start_session` finds.
    pub fn connect_can(
        &mut self,
        request_id: &str,
        response_id: &str,
        rate: Option<CanBitRate>,
    ) -> Result<(), Error> {
        let (tx, rx) = (
            request_id.to_ascii_uppercase(),
            response_id.to_ascii_uppercase(),
        );
        if !tx
            .bytes()
            .chain(rx.bytes())
            .all(|byte| byte.is_ascii_hexdigit())
            || tx.len() != rx.len()
            || ![&tx, &rx]
                .into_iter()
                .all(|id| match (id.len(), u32::from_str_radix(id, 16)) {
                    (3, Ok(value)) => value <= 0x7ff,
                    (8, Ok(value)) => value <= 0x1fff_ffff,
                    _ => false,
                })
        {
            self.invalidate();
            return Err(Error::Invalid("Invalid CAN address pair".into()));
        }
        let bus = Bus::Can {
            request_id: tx.clone(),
            response_id: rx.clone(),
            rate,
        };
        if self.bus == bus {
            return Ok(());
        }
        self.bus = Bus::None;
        self.mark("Init CAN");
        let extended = tx.len() > 3;
        let manual_flow = self.flow == Flow::Manual;
        // A broadcast must never trigger automatic ISO-TP flow control,
        // including on chips that normally reassemble replies themselves.
        let functional = tx == "7DF";
        let flow_control = if manual_flow || functional {
            command::AUTO_FLOW_CONTROL_OFF
        } else {
            command::AUTO_FLOW_CONTROL_ON
        };
        let header = match tx.split_at_checked(2) {
            Some((priority, rest)) if extended => {
                vec![
                    format!("{} {priority}", command::SET_CAN_PRIORITY),
                    format!("{} {rest}", command::SET_HEADER),
                ]
            }
            _ => vec![format!("{} {tx}", command::SET_HEADER)],
        };
        let speed = rate.unwrap_or(self.car_rate.speed());
        // An STN chip does ISO-TP itself: it adds and strips the frame headers
        // (CAF1), splits and joins messages (STCSEGT, STCSEGR) and answers the
        // ECU's first frames (STCFCPA). Plain ELMs get CAF0 again, as in ddt4all.
        let isotp = !functional && self.stn_isotp();
        let formatting = if isotp {
            [
                command::CAN_FORMATTING_ON,
                command::STN_CAN_RX_REASSEMBLY_ON,
                command::STN_CAN_TX_SEGMENTATION_ON,
            ]
            .as_slice()
        } else {
            [command::CAN_FORMATTING_OFF].as_slice()
        };
        let setup = [
            command::WARM_START,
            command::ECHO_ON,
            command::SPACES_OFF,
            command::HEADERS_OFF,
            command::LINEFEEDS_OFF,
            command::ALLOW_LONG_MESSAGES,
            command::CAN_FORMATTING_OFF,
        ]
        .into_iter()
        .chain(formatting.iter().copied())
        .chain([flow_control])
        .map(String::from);
        let mut addressing = header;
        if !functional {
            addressing.extend([
                format!("{} {tx}", command::SET_FLOW_CONTROL_HEADER),
                command::FLOW_CONTROL_CONTINUE_WITHOUT_LIMITS.into(),
                command::USE_CUSTOM_FLOW_CONTROL_HEADER_AND_DATA.into(),
            ]);
        }
        let mut protocol = vec![
            self.can_timeout.clone(),
            command::ADAPTIVE_TIMING_OFF.into(),
        ];
        protocol.extend(self.protocol_commands(speed, extended));
        // The Renolink cable forgets the header on AT SP, so there the protocol goes
        // first. It forgets the filter and formatting too, which follow anyway.
        let (first, then) = if self.is_renolink() || self.second_line {
            (protocol, addressing)
        } else {
            (addressing, protocol)
        };
        // Some clones reset formatting when the protocol changes. ddt4all sends CAF0
        // here even to an STN chip doing ISO-TP, which turns that off again.
        let formatting_again = if isotp {
            command::CAN_FORMATTING_ON
        } else {
            command::CAN_FORMATTING_OFF
        };
        let commands = setup.chain(first).chain(then).chain([
            formatting_again.into(),
            command::SPACES_OFF.into(),
            command::ALLOW_LONG_MESSAGES.into(),
            command::ADAPTIVE_TIMING_AUTO.into(),
            format!("{} {rx}", command::SET_CAN_RECEIVE_ADDRESS),
        ]);
        let pairing =
            isotp.then(|| format!("{} {tx}, {rx}", command::STN_ADD_FLOW_CONTROL_ADDRESS_PAIR));
        let mut refused = false;
        for command in commands.chain(pairing) {
            if !self.ack(&command)? {
                if !command.starts_with("ST") || command.starts_with("STP") {
                    return Err(Error::Configuration(command));
                }
                refused = true;
                break;
            }
        }
        if refused {
            // The chip can't do ISO-TP after all: connect as to a plain ELM327.
            if let Some(stn) = &mut self.stn {
                stn.kind = Kind::Plain;
            }
            self.mask_fault_reads = true;
            return self.connect_can(&tx, &rx, rate);
        }
        if functional {
            // Protocol selection can reset adapter settings.
            self.configure(command::AUTO_FLOW_CONTROL_OFF)?;
        }
        if self.is_renolink() {
            self.configure(renolink::REPLY_TIMEOUT)?;
        }

        self.session = None;
        self.answered = false;
        self.uncounted = false;
        self.flow = if manual_flow {
            Flow::Manual
        } else {
            Flow::Auto
        };
        self.bus = bus;
        Ok(())
    }

    /// Sets the connected CAN ECU up again, keeping the session to keep alive.
    fn reconnect_can(&mut self) -> Result<(), Error> {
        if let Bus::Can {
            request_id,
            response_id,
            rate,
        } = std::mem::replace(&mut self.bus, Bus::None)
        {
            let session = self.session.take();
            self.connect_can(&request_id, &response_id, rate)?;
            self.session = session;
        } else {
            return Err(Error::NotConnected);
        }
        Ok(())
    }

    /// Listens to the CAN bus at `rate` for frames with `id` (hex, 11- or 29-bit;
    /// message lists write 11-bit IDs with 4 digits), handing each frame's data
    /// to `frame` until it breaks, and `None` while the bus is quiet. The next
    /// connection sets everything again. Port of ddt4all's `init_can_sniffer` and
    /// `monitor_can_bus`, which cut 29-bit IDs to their last 3 digits.
    pub fn sniff(
        &mut self,
        id: &str,
        rate: CanBitRate,
        frame: &mut dyn FnMut(Option<&[u8]>) -> ControlFlow<()>,
    ) -> Result<(), Error> {
        if self.is_renolink() {
            return Err(Error::Invalid(
                "Monitoring unavailable on this adapter".into(),
            ));
        }
        let id = hex_argument(id)?;
        let extended = id.len() > 4;
        let filter = match u32::from_str_radix(&id, 16) {
            Ok(value) if extended && value <= 0x1FFF_FFFF => {
                format!("{} {value:08X}", command::SET_CAN_RECEIVE_ADDRESS)
            }
            Ok(value) if !extended && value <= 0x7FF => {
                format!("{} {value:03X}", command::SET_CAN_RECEIVE_ADDRESS)
            }
            _ => return Err(Error::Invalid(format!("{id} is not a CAN ID"))),
        };
        self.bus = Bus::None;
        self.session = None;
        self.mark("Init CAN sniffer");
        let protocols = self.protocol_commands(rate, extended);
        let setup = [
            command::WARM_START,
            command::ECHO_ON,
            command::LINEFEEDS_OFF,
            command::HEADERS_OFF,
            command::DISPLAY_CAN_DLC_OFF,
        ]
        .into_iter()
        .chain(protocols.iter().map(String::as_str))
        .chain([
            command::SPACES_OFF,
            command::ALLOW_LONG_MESSAGES,
            command::CAN_FORMATTING_OFF,
            &filter,
        ]);
        for command in setup {
            self.configure(command)?;
        }
        self.monitor_bus(frame)?;
        // Any character stops monitoring; the prompt comes once it has.
        self.stop_monitor()?;
        self.last_command = Instant::now();
        Ok(())
    }

    /// Monitors the bus (AT MA) until `frame` breaks. Each line is a frame's data;
    /// others (the echo, DATA ERROR) and quiet spells give `None`. If the adapter
    /// stops by itself, after BUFFER FULL say, monitoring starts again, unless
    /// nothing was heard: then what it last said is the error.
    fn monitor_bus(
        &mut self,
        frame: &mut dyn FnMut(Option<&[u8]>) -> ControlFlow<()>,
    ) -> Result<(), Error> {
        self.write_command(command::MONITOR_ALL)?;
        let (mut line, mut heard, mut said) = (Vec::new(), false, String::new());
        loop {
            // A read that ends without a line break timed out: the rest comes later.
            line.extend(self.transport.read_until(b'\r', SNIFF_POLL)?);
            let flow = if let Some(text) = line.strip_suffix(b"\r") {
                let text = String::from_utf8_lossy(text).trim().to_owned();
                line.clear();
                match hex::parse(&text).filter(|data| (1..=8).contains(&data.len())) {
                    Some(data) => {
                        heard = true;
                        frame(Some(&data))
                    }
                    None => {
                        if !text.is_empty() {
                            said = text;
                        }
                        frame(None)
                    }
                }
            } else if line.contains(&b'>') {
                if !heard {
                    return Err(Error::Adapter(said));
                }
                (line, heard) = (Vec::new(), false);
                self.write_command(command::MONITOR_ALL)?;
                frame(None)
            } else {
                frame(None)
            };
            if flow.is_break() {
                return Ok(());
            }
        }
    }

    fn bus_init(&mut self, command: &str) -> Result<Option<bool>, Error> {
        let text = self.raw(command)?;
        self.ensure_sync()?;
        match reply_lines(&text, command).collect::<Vec<_>>().as_slice() {
            ["BUS INIT: OK" | "BUS INIT: ...OK" | "OK"] => Ok(Some(true)),
            ["BUS INIT: ERROR" | "BUS INIT: ...ERROR" | "BUS INIT: FB ERROR"] => Ok(Some(false)),
            ["NO DATA"] => Ok(None),
            _ => Err(Error::Configuration(command.into())),
        }
    }

    /// Talks to the ECU at this K-line address (hex, e.g. "7A") from now on.
    pub fn connect_kline(&mut self, address: &str, init: KLineInit) -> Result<(), Error> {
        self.ensure_sync()?;
        if self.is_renolink() {
            self.invalidate();
            return Err(Error::Invalid("K-line unavailable on this adapter".into()));
        }
        let address = hex_argument(address)?;
        if address.len() != 2 {
            return Err(Error::Invalid("Invalid K-line address".into()));
        }
        let bus = Bus::KLine {
            address: address.clone(),
            init,
        };
        if self.bus == bus {
            return Ok(());
        }
        self.invalidate();
        self.mark("Init ISO");
        for command in [
            command::WARM_START,
            command::ECHO_ON,
            command::SPACES_ON,
            command::LINEFEEDS_ON,
            command::DISPLAY_CAN_DLC_ON,
            &format!("{} 81 {address} F1", command::SET_HEADER),
            command::WAKEUP_INTERVAL_3_SECONDS,
            &format!("{} 81 {address} F1 3E", command::SET_WAKEUP_MESSAGE),
            command::ISO_BAUD_10400,
            command::NORMAL_REPLY_TIMEOUT,
        ] {
            self.configure(command)?;
        }
        let iso = matches!(init, KLineInit::Iso9141 | KLineInit::Iso9141At(_));
        if iso {
            self.configure(command::ISO_9141_2)?;
        }
        self.configure(command::ADAPTIVE_TIMING_OFF)?;
        if iso {
            let wake = match init {
                KLineInit::Iso9141At(byte) => format!("{byte:02X}"),
                _ => address,
            };
            for command in [
                command::HEADERS_OFF,
                command::ALLOW_LONG_MESSAGES,
                command::KEYWORD_CHECK_OFF,
                &format!("{} {wake}", command::SET_SLOW_INIT_ADDRESS),
            ] {
                self.configure(command)?;
            }
            let initialized = self.bus_init(command::START_SLOW_INIT)?;
            self.configure(command::ADAPTIVE_TIMING_AUTO)?;
            if initialized != Some(true) {
                return Err(Error::Adapter("BUS INIT failed".into()));
            }
        } else {
            let mut initialized = false;
            // A failed slow initialization can prime the adapter for a fast retry.
            let attempts = [KLineInit::Fast, KLineInit::Slow, KLineInit::Fast];
            let start = usize::from(init == KLineInit::Slow);
            for attempt in &attempts[start..] {
                let fast = *attempt == KLineInit::Fast;
                let result = if fast {
                    self.configure(command::ISO_14230_FAST_INIT)?;
                    self.bus_init(command::START_FAST_INIT)?
                } else {
                    self.configure(command::ISO_14230_SLOW_INIT)?;
                    self.configure(&format!("{} {address}", command::SET_SLOW_INIT_ADDRESS))?;
                    self.bus_init(command::START_SLOW_INIT)?
                };
                if result == Some(true) {
                    initialized = true;
                    break;
                }
                if fast && result.is_none() {
                    break;
                }
            }
            if !initialized {
                return Err(Error::Adapter("BUS INIT failed".into()));
            }
            self.configure(command::ADAPTIVE_TIMING_AUTO)?;
            let reply = self.kline_request(&[0x81])?;
            self.ensure_sync()?;
            if reply.first() != Some(&0xc1) {
                return Err(Error::Adapter("StartCommunication refused".into()));
            }
        }
        self.session = None;
        self.bus = bus;
        Ok(())
    }

    /// Opens a diagnostic session with `request` (e.g. 10 C0) and, on CAN, resends
    /// it after 4 s of silence to keep the session open. Also finds the speed of
    /// the car's CAN bus, as a session can safely be started twice.
    pub fn start_session(&mut self, request: &[u8]) -> Result<Vec<u8>, Error> {
        self.session = None;
        let reply = self.request(request);
        if self.car_rate == Rate::Probing && matches!(self.bus, Bus::Can { rate: None, .. }) {
            return self.finish_probe(reply);
        }
        let look = is_can_error(&reply)
            && self.car_rate == Rate::Unknown
            && request.first() == Some(&0x10)
            && matches!(self.bus, Bus::Can { rate: None, .. })
            && self.looked.is_none_or(|at| at.elapsed() > LOOK_AGAIN);
        let reply = if look {
            self.find_car_rate(request)
        } else {
            reply
        };
        if request.first() == Some(&0x10)
            && reply.as_ref().is_ok_and(|r| r.first() == Some(&0x50))
            && self.bus != Bus::None
        {
            self.session = Some(request.to_vec());
        }
        reply
    }

    /// No one on the bus heard `request`. Sends it again, as the first may only
    /// have woken the bus: at the wrong speed it would disturb one that works.
    /// Then tries the other speed and goes back if that is no better.
    fn find_car_rate(&mut self, request: &[u8]) -> Result<Vec<u8>, Error> {
        self.looked = Some(Instant::now());
        let again = self.request(request);
        if !is_can_error(&again) {
            return again;
        }
        self.car_rate = Rate::Probing;
        let reply = self.reconnect_can().and_then(|()| self.request(request));
        self.finish_probe(reply)
    }

    fn finish_probe(&mut self, reply: Result<Vec<u8>, Error>) -> Result<Vec<u8>, Error> {
        // NO DATA after CAN ERROR is evidence of transmission, not of
        // an ECU at this address. Try the next target at this provisional rate.
        if self.car_rate == Rate::Probing
            && !matches!(&reply,Err(Error::Adapter(note)) if note=="NO DATA")
        {
            self.car_rate = Rate::Unknown;
            if is_can_error(&reply) {
                self.reconnect_can()?;
            } else {
                self.invalidate();
            }
        }
        reply
    }

    /// Sends a diagnostic request to the connected ECU and returns its reply,
    /// which may be a negative response.
    pub fn request(&mut self, payload: &[u8]) -> Result<Vec<u8>, Error> {
        if payload.is_empty() {
            return Err(Error::Frames(isotp::Error::Empty));
        }

        self.ensure_sync()?;
        let payload = if self.mask_fault_reads {
            with_fault_mask(payload)
        } else {
            payload.to_vec()
        };
        let outcome = match self.bus {
            Bus::None => return Err(Error::NotConnected),
            Bus::KLine { .. } => self
                .kline_request(&payload)
                .and_then(|reply| self.await_pending(&payload, reply)),
            Bus::Can { ref request_id, .. } if request_id == "7DF" => {
                self.functional_read(&payload)
            }
            Bus::Can { .. } => self
                .keep_session_alive()
                .and_then(|()| self.can_request(&payload))
                .and_then(|reply| self.await_pending(&payload, reply)),
        };
        let outcome = outcome.and_then(|reply| validate(&payload, reply));
        self.activity.requests += 1;
        match payload.as_slice() {
            [0x01, ..] => self.activity.mode_01 += 1,
            [0x22, 0xf4, ..] => self.activity.uds_f4 += 1,
            _ => {}
        }
        match &outcome {
            Ok(reply) if NegativeResponse::parse(reply).is_some() => self.activity.negative += 1,
            Err(Error::PendingTimeout) => self.activity.pending_timeouts += 1,
            _ => {}
        }
        if matches!(outcome, Err(Error::Frames(ref e)) if !matches!(e, isotp::Error::NoReply)) {
            self.activity.frames += 1;
        }
        self.answered |= outcome.is_ok();
        if outcome.is_ok()
            && matches!(self.bus, Bus::Can { rate: None, .. })
            && matches!(self.car_rate, Rate::Unknown | Rate::Probing)
        {
            self.car_rate = Rate::Confirmed(self.car_rate.speed());
        }
        if let Some(log) = &mut self.log {
            let target = match &self.bus {
                Bus::Can { request_id, .. } => request_id,
                Bus::KLine { address, .. } => address,
                Bus::None => "",
            };
            log.request(target, &payload, &outcome);
        }
        outcome
    }

    pub(crate) fn uses_short_probe(&self) -> bool {
        self.stn.is_none()
    }

    /// A plain ELM waits up to a second per silent address. Allow 128 ms for
    /// discovery, then restore normal timing before any other operation.
    pub(crate) fn probe_can(&mut self, request: &[u8]) -> Result<Vec<u8>, Error> {
        self.with_probe_timing(true, |elm| elm.request(request))
    }

    pub(crate) fn quick_scan_session(&mut self, request: &[u8]) -> Result<Vec<u8>, Error> {
        let eligible = self.known_rate().is_some()
            && self.can_timeout == command::NORMAL_REPLY_TIMEOUT
            && matches!(self.bus, Bus::Can { .. });
        self.with_probe_timing(eligible, |elm| elm.start_session(request))
    }

    fn with_probe_timing(
        &mut self,
        eligible: bool,
        send: impl FnOnce(&mut Self) -> Result<Vec<u8>, Error>,
    ) -> Result<Vec<u8>, Error> {
        self.ensure_sync()?;
        let quick = eligible && !self.answered && self.uses_short_probe();
        if quick {
            self.configure(command::PROBE_REPLY_TIMEOUT)?;
        }
        let reply = send(self);
        self.ensure_sync()?;
        if quick && self.bus != Bus::None {
            self.configure(&self.can_timeout.clone())?;
        }
        reply
    }

    pub(crate) fn mark(&mut self, what: &str) {
        if let Some(log) = &mut self.log {
            log.mark(what);
        }
    }

    fn keep_session_alive(&mut self) -> Result<(), Error> {
        let Some(session) = self.session.clone() else {
            return Ok(());
        };
        if self.last_command.elapsed() <= self.keep_alive {
            return Ok(());
        }
        let result = self
            .can_request(&session)
            .and_then(|reply| self.await_pending(&session, reply));
        if !result
            .as_ref()
            .is_ok_and(|reply| reply.first() == Some(&0x50))
        {
            self.session = None;
        }
        match result {
            Err(e) if e.requires_reconnect() || matches!(e, Error::PendingTimeout) => Err(e),
            // Like ddt4all, a failed keep-alive doesn't stop the request.
            _ if self.bus == Bus::None => Err(Error::NotConnected),
            _ => Ok(()),
        }
    }

    // Never ask for consecutive frames or send a tester present on 7DF.
    fn functional_read(&mut self, payload: &[u8]) -> Result<Vec<u8>, Error> {
        if !matches!(payload, [0x01, _]) {
            return Err(Error::UnsupportedService);
        }
        let reply = if self.is_renolink() {
            self.renolink_exchange(payload)?
        } else {
            self.send_paced(payload, false)?
        };
        if reply
            .frames
            .iter()
            .any(|frame| frame.len() > 8 || !matches!(frame.first(), Some(1..=7)))
        {
            return Err(Error::Frames(isotp::Error::BadReply(
                "expected a single-frame response",
            )));
        }
        let message = reply.reassemble(payload)?;
        if is_pending(&message) {
            return Err(Error::PendingTimeout);
        }
        Ok(message)
    }

    fn can_request(&mut self, payload: &[u8]) -> Result<Vec<u8>, Error> {
        if self.host_frames {
            return self.send_paced(payload, false)?.reassemble(payload);
        }
        if self.stn_isotp() {
            match self.stn_request(payload) {
                Err(Error::StpxUnsupported) if COUNTED.contains(&payload[0]) => {
                    self.stop_stn_isotp()?;
                    if !matches!(self.bus, Bus::Can { .. }) || self.flow == Flow::Unknown {
                        return Err(Error::NotConnected);
                    }
                }
                result => return result,
            }
        }
        if self.is_renolink() {
            // It can't be given frames: no counted reads or manual flow control.
            return self.renolink_exchange(payload)?.reassemble(payload);
        }
        if self.flow != Flow::Manual {
            if self.may_count(payload)
                && let Some(reply) = self.counted_read(payload)?
            {
                return Ok(reply);
            }
            self.hold_flow_control(false)?;
            if payload.len() > 7 {
                // Counted reads don't teach the adapter to wait less than 1 s for
                // a reply, and an ECU drops a request whose frames come that far
                // apart. So its frames are paced, and only the last waits that long.
                return self.send_paced(payload, false)?.reassemble(payload);
            }
            if !COUNTED.contains(&payload[0]) && !matches!(payload[0], 0x17..=0x19) {
                return self.can_request_auto(payload);
            }
            match self.can_request_auto(payload) {
                result if self.bus == Bus::None => return result,
                Err(Error::Frames(isotp::Error::BadReply(_))) => {}
                Err(Error::Adapter(message)) if message.contains("BUFFER FULL") => {}
                result => return result,
            }
            // Like ddt4all, fall back for good to handling flow control here.
            self.configure(command::AUTO_FLOW_CONTROL_OFF)?;
            self.flow = Flow::Manual;
        }
        self.can_request_manual(payload)
    }

    /// Whether to send `payload` as a counted read. The first is tried on an ECU
    /// that has just answered, so silence means the adapter can't do it.
    fn may_count(&self, payload: &[u8]) -> bool {
        let trusted = match self.counting {
            Counting::Untried => self.answered && !self.uncounted,
            Counting::Works => !self.uncounted,
            Counting::Off => false,
        };
        // Counts after full 8-byte frames trip an ELM bug (ddt4all).
        trusted && payload.len() < 7 && payload.first().is_some_and(|sid| COUNTED.contains(sid))
    }

    /// Sends a read as with manual flow control, where the adapter is told how
    /// many frames to wait for and so answers at once. Otherwise it waits for
    /// more: 1 s for each of the first requests to an ECU, until it has learned
    /// how fast that one is. `None` if the reply doesn't answer `payload`, which
    /// can then be sent the usual way.
    fn counted_read(&mut self, payload: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        self.hold_flow_control(true)?;
        let reply = self.can_request_manual(payload);
        let works = self.counting == Counting::Works;
        let settled = match &reply {
            Ok(_) => true,
            Err(Error::Io(_)) => true,
            // No one is there: asking again would only take longer.
            Err(Error::Timeout(_)) => true,
            Err(Error::Adapter(note)) => {
                works && (note.contains("NO DATA") || note.contains("CAN ERROR"))
            }
            Err(_) => false,
        };
        if settled || self.bus == Bus::None {
            if reply.is_ok() {
                self.counting = Counting::Works;
            }
            return reply.map(Some);
        }
        if matches!(&reply,Err(Error::Adapter(note)) if note=="?") {
            self.counting = Counting::Off;
        }
        self.uncounted = true;
        Ok(None)
    }

    /// Stops the adapter's own flow control for counted reads, or lets it go on.
    fn hold_flow_control(&mut self, hold: bool) -> Result<(), Error> {
        let wanted = if hold { Flow::Counted } else { Flow::Auto };
        if matches!(self.flow, Flow::Counted | Flow::Auto) && self.flow != wanted {
            self.configure(if hold {
                command::AUTO_FLOW_CONTROL_OFF
            } else {
                command::AUTO_FLOW_CONTROL_ON
            })?;
            self.flow = wanted;
        }
        Ok(())
    }

    fn can_request_auto(&mut self, payload: &[u8]) -> Result<Vec<u8>, Error> {
        let reply = self.send_paced(payload, false)?;
        if let Some(full) = reply.notes.iter().find(|note| note.contains("BUFFER FULL")) {
            return Err(Error::Adapter(full.clone()));
        }
        reply.reassemble(payload)
    }

    /// ddt4all's `send_can_cfc0`: the adapter sends no flow control (AT CFC0), so
    /// this asks for the rest of a multi-frame reply itself.
    fn can_request_manual(&mut self, payload: &[u8]) -> Result<Vec<u8>, Error> {
        let mut received = self.send_paced(payload, true)?;
        if let Some(first) = received.frames.iter().find(|f| f[0] >> 4 == 1).cloned() {
            self.request_consecutive_frames(&first, &mut received)?;
        }
        received.reassemble(payload)
    }

    fn await_pending(&mut self, request: &[u8], mut reply: Vec<u8>) -> Result<Vec<u8>, Error> {
        if is_pending(&reply) && matches!(self.bus, Bus::KLine { .. }) {
            if self.is_renolink() {
                return Err(Error::PendingTimeout);
            }
            return self.monitor_kline()?.ok_or(Error::PendingTimeout);
        }
        if is_pending(&reply) {
            if self.bus == Bus::None {
                return Err(Error::PendingTimeout);
            }
            self.hold_flow_control(false)?;
        }
        let deadline = Instant::now() + self.pending_timeout;
        while is_pending(&reply) && Instant::now() < deadline {
            if let Some(heard) = self.listen(request)? {
                reply = heard;
            }
        }
        if is_pending(&reply) {
            return Err(Error::PendingTimeout);
        }
        Ok(reply)
    }

    /// The reply to `service` that comes while a tester present that wants no
    /// reply goes out; `None` if nothing came.
    fn listen(&mut self, request: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        if self.stn_isotp() {
            return match self.stn_exchange(&[0x3E, 0x80], request) {
                Ok(reply) if matches!(reply[..], [0x7E, ..] | [0x7F, 0x3E, ..]) => Ok(None),
                Ok(reply) => Ok(Some(reply)),
                Err(e @ (Error::Io(_) | Error::Configuration(_))) => Err(e),
                Err(Error::Mismatch | Error::Adapter(_) | Error::Frames(_)) => Ok(None),
                Err(e) => Err(e),
            };
        }
        let mut heard = if self.is_renolink() {
            self.renolink_exchange(&[0x3E, 0x80])?
        } else {
            self.exchange(if self.host_frames {
                "STPX D:023E80"
            } else {
                LISTEN
            })?
        };
        heard.frames.retain(|frame| !answers_tester_present(frame));
        if heard.frames.is_empty() {
            return Ok(None);
        }
        if self.flow == Flow::Manual
            && let Some(first) = heard.frames.iter().find(|f| f[0] >> 4 == 1).cloned()
        {
            self.request_consecutive_frames(&first, &mut heard)?;
        }
        match heard.reassemble(request) {
            Err(Error::Mismatch) => Ok(None),
            result => result.map(Some),
        }
    }

    /// The reply that follows "response pending" on K-line, heard by monitoring
    /// (AT MA). Unlike on CAN, nothing may be sent meanwhile: on the single wire it
    /// could collide with the ECU's reply. ELM327s from v2.1 wait by themselves on
    /// KWP2000; clones and ddt4all don't. Gives up after `PENDING_TIMEOUT` of
    /// silence, counted again from each further "response pending".
    fn monitor_kline(&mut self) -> Result<Option<Vec<u8>>, Error> {
        let (sent_at, started) = (SystemTime::now(), Instant::now());
        self.write_command(command::MONITOR_ALL)?;
        let (mut text, mut heard, mut last_heard) = (String::new(), None, Instant::now());
        while let Some(wait) = PENDING_TIMEOUT.checked_sub(last_heard.elapsed()) {
            let line = self.transport.read_until(b'\r', wait)?;
            text.push_str(&String::from_utf8_lossy(&line));
            // Each message is a line; a read that ends without one timed out.
            let Some(message) = line.strip_suffix(b"\r") else {
                break;
            };
            let Some(message) =
                hex::parse(&String::from_utf8_lossy(message)).filter(|m| !m.is_empty())
            else {
                continue;
            };
            last_heard = Instant::now();
            if !is_pending(&message) {
                heard = Some(message);
                break;
            }
        }
        // Any character stops monitoring and is discarded; a carriage return would
        // repeat AT MA if monitoring had already stopped.
        text.push_str(&String::from_utf8_lossy(&self.stop_monitor()?));
        self.last_command = Instant::now();
        if let Some(log) = &mut self.log {
            log.exchange(sent_at, command::MONITOR_ALL, started.elapsed(), &text);
        }
        Ok(heard)
    }

    /// Sends flow control for the rest of a multi-frame reply, 7 frames at a time.
    fn request_consecutive_frames(
        &mut self,
        first: &[u8],
        received: &mut Reply,
    ) -> Result<(), Error> {
        if first.len() != 8 {
            return Err(Error::Frames(isotp::Error::BadReply(
                "incomplete first frame",
            )));
        }
        let len = first.get(1).map_or(0, |&low| {
            usize::from(first[0] & 0x0F) << 8 | usize::from(low)
        });
        let total = len.saturating_sub(6).div_ceil(7);
        let mut got = 0;
        while got < total {
            let ask = (total - got).min(7);
            // Flow control "30 <block size> 00", then how many frames to wait for.
            let reply = self.exchange(&format!("30{ask:02X}00{ask:X}"))?;
            let before = received.frames.len();
            received
                .frames
                .extend(reply.frames.into_iter().filter(|frame| frame[0] >> 4 == 2));
            received.notes.extend(reply.notes);
            let new = received.frames.len() - before;
            // NO DATA, or nothing usable: ddt4all would loop forever on the latter.
            if new == 0 {
                break;
            }
            got += new;
        }
        Ok(())
    }

    fn kline_request(&mut self, payload: &[u8]) -> Result<Vec<u8>, Error> {
        let reply = self.exchange(&hex::upper(payload))?;
        if reply.frames.is_empty() {
            return Err(reply.error());
        }
        select_reply(payload, reply.frames)
    }
}

/// A reply's lines without blanks, the prompt, and the echo of `command`.
fn reply_lines<'a>(text: &'a str, command: &str) -> impl Iterator<Item = &'a str> + use<'a> {
    let echo: String = command.split_whitespace().collect();
    text.split(['\r', '\n'])
        .map(|line| line.trim_matches(|c: char| c.is_whitespace() || c == '>'))
        .filter(move |line| !line.is_empty() && line.split_whitespace().collect::<String>() != echo)
}

fn elm_line(reply: &str, command: &str) -> Option<String> {
    reply_lines(reply, command)
        .find(|line| {
            let line = line.to_ascii_uppercase();
            line.contains("ELM") || line.contains("OBDII")
        })
        .map(str::to_owned)
}

/// The protocol (AT SP) for CAN at `rate` with 11-bit IDs, or 29-bit ones.
fn can_protocol(rate: CanBitRate, extended: bool) -> &'static str {
    match (rate, extended) {
        (CanBitRate::Kbps500, false) => command::CAN_500_KBIT_11_BIT,
        (CanBitRate::Kbps500, true) => command::CAN_500_KBIT_29_BIT,
        (CanBitRate::Kbps250, false) => command::CAN_250_KBIT_11_BIT,
        (CanBitRate::Kbps250, true) => command::CAN_250_KBIT_29_BIT,
    }
}

fn hex_argument(text: &str) -> Result<String, Error> {
    if !text.is_empty() && text.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(text.to_ascii_uppercase())
    } else {
        Err(Error::Invalid(format!("{text:?} is not a hex address")))
    }
}

/// Whether the adapter couldn't send: no one is on the bus, or it has another speed.
fn is_can_error(outcome: &Result<Vec<u8>, Error>) -> bool {
    matches!(outcome, Err(Error::Adapter(message)) if message.contains("CAN ERROR"))
}

fn is_pending(reply: &[u8]) -> bool {
    NegativeResponse::parse(reply).is_some_and(|negative| negative.is_pending())
}

/// A single frame answering a tester present: 7E, or 7F 3E from ECUs that don't
/// take "no reply wanted".
fn answers_tester_present(frame: &[u8]) -> bool {
    frame[0] >> 4 == 0 && matches!(frame.get(1..3), Some([0x7E, _] | [0x7F, 0x3E]))
}

/// Like ddt4all without STN extensions, reads faults with status mask AF: at
/// ELM serial speeds the full list doesn't come through (ddt4all `send_cmd`).
fn with_fault_mask(payload: &[u8]) -> Vec<u8> {
    match payload {
        [0x19, 0x02, _] => vec![0x19, 0x02, 0xAF],
        _ => payload.to_vec(),
    }
}

#[cfg(test)]
mod replay;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::ScriptedTransport;

    type Script = Vec<(String, String)>;

    /// The adapter echoes `command`, then answers `lines` and its prompt.
    fn says(command: &str, lines: &[&str]) -> (String, String) {
        let mut reply = format!("{command}\r");
        for line in lines {
            reply.push_str(line);
            reply.push('\r');
        }
        reply.push_str("\r>");
        (format!("{command}\r"), reply)
    }

    fn ok(command: &str) -> (String, String) {
        says(command, &["OK"])
    }

    fn oks(commands: &[&str]) -> Script {
        commands.iter().map(|command| ok(command)).collect()
    }

    /// Sends requests as ddt4all does: none are counted.
    fn elm(script: Script, bus: Bus) -> Elm<ScriptedTransport> {
        let mut elm = Elm::new(ScriptedTransport::new(&script));
        elm.counting = Counting::Off;
        elm.bus = bus;
        elm
    }

    fn counting(script: Script, counting: Counting) -> Elm<ScriptedTransport> {
        let mut elm = elm(script, can());
        elm.counting = counting;
        elm
    }

    fn can() -> Bus {
        Bus::Can {
            request_id: "745".into(),
            response_id: "765".into(),
            rate: Some(CanBitRate::Kbps500),
        }
    }

    fn at_the_cars_speed() -> Bus {
        Bus::Can {
            request_id: "745".into(),
            response_id: "765".into(),
            rate: None,
        }
    }

    /// Connecting to the ECU at 745 with this protocol.
    fn can_setup(protocol: &str) -> Script {
        oks(&[
            "AT WS",
            "AT E1",
            "AT S0",
            "AT H0",
            "AT L0",
            "AT AL",
            "AT CAF0",
            "AT CAF0",
            "AT CFC1",
            "AT SH 745",
            "AT FC SH 745",
            "AT FC SD 30 00 00",
            "AT FC SM 1",
            "AT ST FF",
            "AT AT 0",
            protocol,
            "AT CAF0",
            "AT S0",
            "AT AL",
            "AT AT 1",
            "AT CRA 765",
        ])
    }

    fn functional_setup() -> Script {
        oks(&[
            "AT WS",
            "AT E1",
            "AT S0",
            "AT H0",
            "AT L0",
            "AT AL",
            "AT CAF0",
            "AT CAF0",
            "AT CFC0",
            "AT SH 7DF",
            "AT ST FF",
            "AT AT 0",
            "AT SP 6",
            "AT CAF0",
            "AT S0",
            "AT AL",
            "AT AT 1",
            "AT CRA 7E8",
            "AT CFC0",
        ])
    }

    #[test]
    fn functional_reads_never_send_flow_control_or_follow_pending() {
        for (flow, stn) in [
            (Flow::Auto, None),
            (Flow::Manual, None),
            (Flow::Auto, Stn::parse("STN2255 v5.10.3")),
        ] {
            let mut script = functional_setup();
            script.extend([
                says("020100", &["100A410000180000"]),
                says("020100", &["037F0178"]),
                says("020100", &["06410000180000"]),
            ]);
            let mut adapter = elm(script, Bus::None);
            adapter.flow = flow;
            adapter.stn = stn;
            adapter
                .connect_can("7DF", "7E8", Some(CanBitRate::Kbps500))
                .unwrap();
            assert!(adapter.request(&[4]).is_err());
            assert!(adapter.request(&[1, 0, 1]).is_err());
            assert!(matches!(
                adapter.request(&[1, 0]),
                Err(Error::Frames(isotp::Error::BadReply(_)))
            ));
            assert!(matches!(
                adapter.request(&[1, 0]),
                Err(Error::PendingTimeout)
            ));
            assert_eq!(adapter.request(&[1, 0]).unwrap(), [0x41, 0, 0, 0x18, 0, 0]);
            adapter.transport.assert_finished();
        }
    }

    fn kline() -> Bus {
        Bus::KLine {
            address: "7A".into(),
            init: KLineInit::Fast,
        }
    }

    fn bytes(text: &str) -> Vec<u8> {
        hex::parse(text).unwrap()
    }

    #[test]
    fn refuses_invalid_can_addresses_before_setup() {
        for pair in [
            ("800", "765"),
            ("745", "18DA0100"),
            ("20000000", "18DA0100"),
        ] {
            let mut adapter = elm(vec![], can());
            assert!(adapter.connect_can(pair.0, pair.1, None).is_err());
            assert!(matches!(
                adapter.request(&[0x21, 1]),
                Err(Error::NotConnected)
            ));
        }
    }

    #[test]
    fn short_scan_sessions_restore_normal_timing_even_after_silence() {
        let mut adapter = elm(
            vec![
                ok("AT ST 20"),
                says("021003", &["NO DATA"]),
                ok("AT ST FF"),
                ok("AT ST 20"),
                says("0210C0", &["0250C0"]),
                ok("AT ST FF"),
                says("022180", &["03618001"]),
            ],
            at_the_cars_speed(),
        );
        adapter.confirm_rate(CanBitRate::Kbps500);
        assert!(adapter.quick_scan_session(&[0x10, 3]).is_err());
        assert_eq!(
            adapter.quick_scan_session(&[0x10, 0xc0]).unwrap(),
            [0x50, 0xc0]
        );
        assert_eq!(adapter.request(&[0x21, 0x80]).unwrap(), [0x61, 0x80, 1]);
        adapter.transport.assert_finished();
    }

    #[test]
    fn session_probes_respect_explicit_timing_and_unconfirmed_bus_speed() {
        let mut adapter = elm(vec![says("021003", &["NO DATA"]); 2], at_the_cars_speed());
        assert!(adapter.quick_scan_session(&[0x10, 3]).is_err());
        adapter.confirm_rate(CanBitRate::Kbps500);
        adapter.set_can_options(400, false).unwrap();
        assert!(adapter.quick_scan_session(&[0x10, 3]).is_err());
        adapter.transport.assert_finished();
    }

    #[test]
    fn explicit_speed_does_not_probe() {
        let mut script = can_setup("AT SP 8");
        script.push(says("021003", &["CAN ERROR"]));
        let mut adapter = elm(script, Bus::None);
        adapter.set_can_rate(Some(CanBitRate::Kbps250));
        adapter.connect_can("745", "765", None).unwrap();
        assert!(is_can_error(&adapter.start_session(&[0x10, 3])));
        adapter.transport.assert_finished();
    }

    #[test]
    fn waits_for_each_block_and_stops_on_overflow() {
        let write = bytes("2E0101AABBCCDDEEFF00112233445566");
        for (response, success) in [("320000", false), ("300101", true)] {
            let mut script = vec![
                says("10102E0101AABBCC", &["300101"]),
                says("21DDEEFF00112233", &[response]),
            ];
            if success {
                script.push(says("22445566", &["036E0101"]))
            }
            let mut adapter = elm(script, can());
            assert_eq!(adapter.request(&write).is_ok(), success);
            adapter.transport.assert_finished();
        }
    }

    #[test]
    fn stops_if_response_mode_cannot_be_restored() {
        let mut adapter = elm(
            vec![
                says("10102E0101AABBCC", &["300000"]),
                ok("AT R0"),
                says("21DDEEFF00112233", &[]),
                says("AT R1", &["?"]),
            ],
            can(),
        );
        assert!(matches!(
            adapter.request(&bytes("2E0101AABBCCDDEEFF00112233445566")),
            Err(Error::Configuration(_))
        ));
        assert!(matches!(
            adapter.request(&[0x21, 1]),
            Err(Error::NotConnected)
        ));
        adapter.transport.assert_finished();
    }

    #[test]
    fn gives_slow_resets_the_full_timeout_even_after_a_stale_speed() {
        struct SlowReset {
            inner: ScriptedTransport,
            resetting: bool,
        }
        impl Transport for SlowReset {
            fn write(&mut self, data: &[u8]) -> io::Result<()> {
                self.resetting = data == b"ATZ\r";
                self.inner.write(data)
            }
            fn read_until(&mut self, delim: u8, timeout: Duration) -> io::Result<Vec<u8>> {
                if self.resetting && timeout < Duration::from_secs(4) {
                    return Ok(vec![]);
                }
                self.inner.read_until(delim, timeout)
            }
        }
        let adapter = Elm::probe_serial(115200, None, |rate| {
            let script = if rate == 115200 {
                vec![("ATI\r".into(), String::new())]
            } else {
                vec![
                    says("ATI", &["?"]),
                    says("ATZ", &["ELM327 v1.5"]),
                    says("ATI", &["?"]),
                    says("STI", &["?"]),
                    says("STI", &["?"]),
                ]
            };
            Ok(SlowReset {
                inner: ScriptedTransport::new(&script),
                resetting: false,
            })
        })
        .unwrap();
        assert_eq!(adapter.baud, Some(38400));
        adapter.transport.inner.assert_finished();
    }

    #[test]
    fn rejects_uncertain_identity_before_any_diagnostic_traffic() {
        let clone = says("STI", &["STN2120 v2.0.1"]);
        for script in [
            vec![("STI\r".into(), "STN2120 v2.0.1".into())],
            vec![says("STI", &["STN2120 v2.0"]); 2],
            vec![says("STI", &["?"]), clone.clone()],
            vec![says("STI", &["STN2222 v2.0.1"]); 2],
            vec![clone.clone(), clone.clone(), says("STDI", &["unknown"])],
        ] {
            let mut adapter = elm(script, Bus::None);
            assert!(matches!(adapter.detect_stn(), Err(Error::Configuration(_))));
            adapter.transport.assert_finished();
        }
        let mut adapter = elm(
            vec![clone.clone(), clone, says("STDI", &["OBDLink SX r4.3.1"])],
            Bus::None,
        );
        adapter.detect_stn().unwrap();
        assert!(adapter.is_renolink());
        assert!(
            adapter
                .sniff("745", CanBitRate::Kbps500, &mut |_| ControlFlow::Break(()))
                .is_err()
        );
        adapter.transport.assert_finished();
    }

    #[test]
    fn never_consumes_a_late_bare_ack_as_setup() {
        struct LateAck {
            writes: usize,
            reads: usize,
        }
        impl Transport for LateAck {
            fn write(&mut self, _: &[u8]) -> io::Result<()> {
                self.writes += 1;
                Ok(())
            }
            fn read_until(&mut self, _: u8, _: Duration) -> io::Result<Vec<u8>> {
                self.reads += 1;
                if self.reads == 1 {
                    Ok(vec![])
                } else {
                    Ok(b"OK\r>".to_vec())
                }
            }
        }
        for (flow, hold) in [(Flow::Auto, true), (Flow::Counted, false)] {
            let mut adapter = Elm::new(LateAck {
                writes: 0,
                reads: 0,
            });
            adapter.bus = can();
            adapter.flow = flow;
            assert!(adapter.hold_flow_control(hold).is_err());
            assert!(matches!(
                adapter.connect_can("745", "765", None),
                Err(Error::Desynchronized)
            ));
            assert!(matches!(adapter.command("ATI"), Err(Error::Desynchronized)));
            assert_eq!((adapter.transport.writes, adapter.transport.reads), (1, 1));
        }
    }

    #[test]
    fn shares_250_kbit_confirmation_between_ecu_edit_and_obd() {
        for edit_first in [true, false] {
            let mut script = vec![];
            if edit_first {
                script.extend(vec![says("021003", &["CAN ERROR"]); 2]);
                script.extend(can_setup("AT SP 8"));
                script.push(says("021003", &["025003"]));
            }
            let setup = |protocol: &str, n: u8| {
                let replace = |s: String| {
                    s.replace("745", &format!("{:X}", 0x7e0 + u16::from(n)))
                        .replace("765", &format!("{:X}", 0x7e8 + u16::from(n)))
                };
                can_setup(protocol)
                    .into_iter()
                    .map(|(a, b)| (replace(a), replace(b)))
                    .collect::<Script>()
            };
            if !edit_first {
                script.extend(setup("AT SP 6", 0));
                script.push(ok("AT ST 20"));
                script.push(says("020100", &["CAN ERROR"]));
                script.push(ok("AT ST FF"));
            }
            for n in 0..8 {
                script.extend(setup("AT SP 8", n));
                script.push(ok("AT ST 20"));
                script.push(says(
                    "020100",
                    &[if n == 0 { "06410000180000" } else { "NO DATA" }],
                ));
                script.push(ok("AT ST FF"));
                if n != 0 {
                    script.push(ok("AT ST 20"));
                }
                script.push(says("0322F400", &["NO DATA"]));
                if n != 0 {
                    script.push(ok("AT ST FF"));
                    script.push(ok("AT ST 20"));
                    script.push(says("041800FF00", &["NO DATA"]));
                    script.push(ok("AT ST FF"));
                }
            }
            script.extend(can_setup("AT SP 8"));
            let mut adapter = elm(script, at_the_cars_speed());
            if edit_first {
                adapter.start_session(&[0x10, 3]).unwrap();
            }
            crate::obd::connect(&mut adapter, None).unwrap();
            assert_eq!(adapter.known_rate(), Some(CanBitRate::Kbps250));
            adapter.connect_can("745", "765", None).unwrap();
            adapter.transport.assert_finished();
        }
    }

    #[test]
    fn replays_a_normal_timing_discovery_after_short_probes_time_out() {
        let setup = |tx: &str, rx: &str| {
            let extended = tx.len() == 8;
            let mut script = Vec::new();
            for (cmd, reply) in can_setup(if extended { "AT SP 7" } else { "AT SP 6" }) {
                if extended && cmd == "AT SH 745\r" {
                    script.push(ok(&format!("AT CP {}", &tx[..2])));
                    script.push(ok(&format!("AT SH {}", &tx[2..])));
                } else {
                    script.push((
                        cmd.replace("745", tx).replace("765", rx),
                        reply.replace("745", tx).replace("765", rx),
                    ));
                }
            }
            script
        };
        let mut script = Vec::new();
        for n in 0..10 {
            let (tx, rx) = match n {
                8 => ("18DA10F1".to_owned(), "18DAF110".to_owned()),
                9 => ("18DA18F1".to_owned(), "18DAF118".to_owned()),
                _ => (format!("{:X}", 0x7e0 + n), format!("{:X}", 0x7e8 + n)),
            };
            script.extend(setup(&tx, &rx));
            for request in ["020100", "0322F400", "041800FF00"] {
                script.extend([ok("AT ST 20"), says(request, &["NO DATA"]), ok("AT ST FF")]);
            }
        }
        script.extend(functional_setup());
        script.extend([ok("AT ST 20"), says("020100", &["NO DATA"]), ok("AT ST FF")]);
        for n in 0..8 {
            script.extend(setup(
                &format!("{:X}", 0x7e0 + n),
                &format!("{:X}", 0x7e8 + n),
            ));
            script.push(says(
                "020100",
                &[if n == 0 { "06410000180000" } else { "NO DATA" }],
            ));
            script.push(says("0322F400", &["NO DATA"]));
            if n != 0 {
                script.push(says("041800FF00", &["NO DATA"]));
            }
        }
        let mut adapter = elm(script, Bus::None);
        let link = crate::obd::connect(&mut adapter, Some(CanBitRate::Kbps500)).unwrap();
        assert_eq!(link.supported, [0x0c, 0x0d]);
        adapter.transport.assert_finished();
    }

    #[test]
    fn missing_prompt_during_speed_probe_requires_reopening() {
        let mut script = vec![says("021003", &["CAN ERROR"]); 2];
        script.extend(can_setup("AT SP 8"));
        script.push(("021003\r".into(), String::new()));
        let mut adapter = elm(script, at_the_cars_speed());
        assert!(adapter.start_session(&[0x10, 3]).is_err());
        assert_eq!(adapter.car_rate, Rate::Unknown);
        assert!(matches!(
            adapter.connect_can("745", "765", None),
            Err(Error::Desynchronized)
        ));
        adapter.transport.assert_finished();
    }

    #[test]
    fn tries_the_next_target_at_the_provisional_speed() {
        let mut script = vec![says("021003", &["CAN ERROR"]); 2];
        script.extend(can_setup("AT SP 8"));
        script.push(says("021003", &["NO DATA"]));
        script.extend(can_setup("AT SP 8").into_iter().map(|(cmd, reply)| {
            (
                cmd.replace("745", "746").replace("765", "766"),
                reply.replace("745", "746").replace("765", "766"),
            )
        }));
        script.push(says("021003", &["025003"]));
        let mut adapter = elm(script, at_the_cars_speed());
        assert!(adapter.start_session(&[0x10, 3]).is_err());
        assert_eq!(adapter.car_rate, Rate::Probing);
        adapter.connect_can("746", "766", None).unwrap();
        adapter.start_session(&[0x10, 3]).unwrap();
        assert_eq!(adapter.car_rate, Rate::Confirmed(CanBitRate::Kbps250));
        adapter.transport.assert_finished();
    }

    #[test]
    fn does_not_keep_an_unaccepted_session_alive() {
        for response in ["037F1078", "037F1012", "025001"] {
            let mut adapter = elm(
                vec![says("021003", &[response]), says("022101", &["026101"])],
                can(),
            );
            adapter.pending_timeout = Duration::ZERO;
            let _ = adapter.start_session(&[0x10, 3]);
            assert!(adapter.session.is_none());
            adapter.keep_alive = Duration::ZERO;
            adapter.request(&[0x21, 1]).unwrap();
            adapter.transport.assert_finished();
        }
    }

    #[test]
    fn rejects_a_long_stpx_read_without_sending_any_frames() {
        let mut adapter = obdlink(vec![says("STPX L:300,R:1", &["?"])], can());
        let request = vec![0x22; 300];
        assert!(matches!(
            adapter.request(&request),
            Err(Error::Configuration(_))
        ));
        assert!(matches!(adapter.reconnect_can(), Err(Error::NotConnected)));
        assert!(matches!(
            adapter.request(&request),
            Err(Error::NotConnected)
        ));
        adapter.transport.assert_finished();
    }

    #[test]
    fn every_can_setting_must_be_acknowledged() {
        let setup = can_setup("AT SP 6");
        for index in 0..setup.len() {
            for bad in ["?\r>", "OK", "garbled\r>", ""] {
                let mut script = setup[..=index].to_vec();
                script[index].1 = bad.into();
                let mut adapter = elm(script, Bus::None);
                assert!(matches!(
                    adapter.connect_can("745", "765", None),
                    Err(Error::Configuration(_))
                ));
                assert!(matches!(
                    adapter.request(&[0x21, 1]),
                    Err(Error::NotConnected | Error::Desynchronized)
                ));
                adapter.transport.assert_finished();
            }
        }
    }

    #[test]
    fn stale_setup_replies_do_not_authorize_diagnostics() {
        let mut adapter = elm(
            vec![
                says("AT WS", &["ELM327 v1.5"]),
                says("AT E1", &["AT SH 745", "OK"]),
            ],
            Bus::None,
        );
        assert!(matches!(
            adapter.connect_can("745", "765", None),
            Err(Error::Configuration(_))
        ));
        assert!(matches!(
            adapter.request(&[0x21, 1]),
            Err(Error::NotConnected)
        ));
        adapter.transport.assert_finished();
    }

    #[test]
    fn failed_flow_changes_require_fresh_setup() {
        for (from, hold, command) in [
            (Flow::Auto, true, "AT CFC0"),
            (Flow::Counted, false, "AT CFC1"),
        ] {
            for bad in ["?\r>", "garbled\r>"] {
                let mut script = vec![(format!("{command}\r"), bad.into())];
                script.extend(can_setup("AT SP 6"));
                script.push(says("022101", &["026101"]));
                let mut adapter = elm(script, can());
                adapter.flow = from;
                assert!(matches!(
                    adapter.hold_flow_control(hold),
                    Err(Error::Configuration(_))
                ));
                assert_eq!(adapter.flow, Flow::Unknown);
                assert!(matches!(
                    adapter.request(&[0x21, 1]),
                    Err(Error::NotConnected)
                ));
                adapter.connect_can("745", "765", None).unwrap();
                assert_eq!(adapter.request(&[0x21, 1]).unwrap(), [0x61, 1]);
                adapter.transport.assert_finished();
            }
        }
    }

    #[test]
    fn confirmed_rate_survives_a_transient_error_on_another_target() {
        let mut script = vec![says("021003", &["025003"])];
        script.extend(can_setup("AT SP 6"));
        script.push(says("021003", &["CAN ERROR"]));
        let mut adapter = elm(script, at_the_cars_speed());
        adapter.start_session(&[0x10, 3]).unwrap();
        adapter.invalidate();
        adapter.connect_can("745", "765", None).unwrap();
        assert!(is_can_error(&adapter.start_session(&[0x10, 3])));
        assert_eq!(adapter.car_rate, Rate::Confirmed(CanBitRate::Kbps500));
        adapter.transport.assert_finished();
    }

    #[test]
    fn drops_a_provisional_speed_after_a_later_receive_error() {
        let mut script = vec![says("021003", &["CAN ERROR"]); 2];
        script.extend(can_setup("AT SP 8"));
        script.push(says("021003", &["NO DATA"]));
        script.push(says("021003", &["RX ERROR"]));
        script.extend(can_setup("AT SP 6"));
        let mut adapter = elm(script, at_the_cars_speed());
        assert!(adapter.start_session(&[0x10, 3]).is_err());
        assert_eq!(adapter.car_rate, Rate::Probing);
        assert!(adapter.start_session(&[0x10, 3]).is_err());
        assert_eq!(adapter.car_rate, Rate::Unknown);
        adapter.connect_can("745", "765", None).unwrap();
        adapter.transport.assert_finished();
    }

    #[test]
    fn discards_an_inconclusive_probe() {
        for bad in ["RX ERROR\r>", "026102\r>"] {
            let mut script = vec![says("021003", &["CAN ERROR"]); 2];
            script.extend(can_setup("AT SP 8"));
            script.push(("021003\r".into(), bad.into()));
            script.extend(can_setup("AT SP 6"));
            let mut adapter = elm(script, at_the_cars_speed());
            assert!(adapter.start_session(&[0x10, 3]).is_err());
            assert_eq!(adapter.car_rate, Rate::Unknown);
            adapter.connect_can("745", "765", None).unwrap();
            adapter.transport.assert_finished();
        }
    }

    #[test]
    fn keeps_counting_available_after_unrelated_traffic() {
        let mut script = vec![
            says("021003", &["025003"]),
            ok("AT CFC0"),
            says("0221011", &["026102"]),
            ok("AT CFC1"),
            says("022101", &["026102", "037F2231"]),
        ];
        script.extend(can_setup("AT SP 6"));
        script.extend([
            says("021003", &["025003"]),
            ok("AT CFC0"),
            says("0221011", &["026101"]),
        ]);
        let mut adapter = counting(script, Counting::Untried);
        adapter.request(&[0x10, 3]).unwrap();
        assert!(matches!(adapter.request(&[0x21, 1]), Err(Error::Mismatch)));
        adapter.connect_can("745", "765", None).unwrap();
        adapter.request(&[0x10, 3]).unwrap();
        adapter.request(&[0x21, 1]).unwrap();
        assert_eq!(adapter.counting, Counting::Works);
        adapter.transport.assert_finished();
    }

    #[test]
    fn pending_timeout_never_replays_the_request() {
        let mut adapter = counting(
            vec![ok("AT CFC0"), says("0221011", &["037F2178"]), ok("AT CFC1")],
            Counting::Works,
        );
        adapter.pending_timeout = Duration::ZERO;
        assert!(matches!(
            adapter.request(&[0x21, 1]),
            Err(Error::PendingTimeout)
        ));
        assert_eq!(adapter.activity.pending_timeouts, 1);
        adapter.transport.assert_finished();
    }

    #[test]
    fn empty_requests_never_reach_the_adapter() {
        let mut adapter = counting(
            vec![
                says("021003", &["025003"]),
                ok("AT CFC0"),
                says("0221011", &["026101"]),
            ],
            Counting::Untried,
        );
        assert!(matches!(
            adapter.request(&[]),
            Err(Error::Frames(isotp::Error::Empty))
        ));
        adapter.request(&[0x10, 3]).unwrap();
        adapter.request(&[0x21, 1]).unwrap();
        assert!(matches!(
            adapter.request(&[]),
            Err(Error::Frames(isotp::Error::Empty))
        ));
        adapter.transport.assert_finished();
    }

    #[test]
    fn a_write_is_never_replayed_after_losing_the_response() {
        for bad in ["BUFFER FULL", "10096E0100FFFFFF"] {
            let mut adapter = elm(vec![says("042E0100FF", &[bad])], can());
            assert!(adapter.request(&bytes("2E0100FF")).is_err());
            adapter.transport.assert_finished();
        }
        let mut adapter = elm(vec![("100A2EF190414243\r".into(), String::new())], can());
        assert!(adapter.request(&bytes("2EF19041424344454647")).is_err());
        assert!(matches!(
            adapter.request(&[0x21, 1]),
            Err(Error::Desynchronized)
        ));
        adapter.transport.assert_finished();
    }

    #[test]
    fn skips_unsupported_and_stale_speeds_but_stops_on_port_errors() {
        let mut tried = Vec::new();
        let adapter = Elm::probe_serial(2_000_000, None, |rate| {
            tried.push(rate);
            match rate {
                2_000_000 => Err(io::ErrorKind::InvalidInput.into()),
                38400 => Ok(ScriptedTransport::new(&[("ATI\r", "")])),
                _ => Ok(ScriptedTransport::new(&[
                    says("ATI", &["?"]),
                    says("ATZ", &["ELM327 v1.5"]),
                    says("ATI", &["ELM327 v1.5"]),
                    says("STI", &["?"]),
                    says("STI", &["?"]),
                ])),
            }
        })
        .unwrap();
        assert_eq!(tried, [2_000_000, 38400, 115200]);
        assert_eq!(adapter.baud, Some(115200));
        for kind in [io::ErrorKind::PermissionDenied, io::ErrorKind::NotFound] {
            let mut calls = 0;
            assert!(
                Elm::<ScriptedTransport>::probe_serial(38400, None, |_| {
                    calls += 1;
                    Err(kind.into())
                })
                .is_err()
            );
            assert_eq!(calls, 1);
        }
    }

    #[test]
    fn identifies_an_elm() {
        let script = vec![
            says("ATZ", &["", "ELM327 v1.5"]),
            says("ATI", &["ELM327 v1.5"]),
        ];
        let script = [script, vec![says("STI", &["?"]); 2]].concat();
        let elm = Elm::init(ScriptedTransport::new(&script)).unwrap();
        assert_eq!(elm.identity(), "ELM327 v1.5");
        elm.transport.assert_finished();
    }

    #[test]
    fn resets_the_adapter_when_closed() {
        let script = vec![
            says("ATZ", &["", "ELM327 v1.5"]),
            says("ATI", &["ELM327 v1.5"]),
            says("STI", &["?"]),
            says("STI", &["?"]),
            says("ATZ", &[]),
        ];
        let mut elm = Elm::init(ScriptedTransport::new(&script)).unwrap();
        elm.close();
        elm.transport.assert_finished();
    }

    #[test]
    fn logs_adapters_that_fail_to_start() {
        let init = |answer: &str, log: &mut Option<SessionLog>| {
            let script = ["ATZ", "ATI", "AT@1"].map(|command| says(command, &[answer]));
            Elm::init_within(ScriptedTransport::new(&script), None, log)
        };
        let exchanges = log::tests::Captured::default();
        let mut log = Some(SessionLog::new(exchanges.clone(), std::io::sink()));
        assert!(init("?", &mut log).is_err());
        // The log goes on with the next try.
        assert!(init("ELM327 v1.5", &mut log).unwrap().log.is_some());
        let text = exchanges.text();
        assert_eq!(text.matches("] Request: ATZ").count(), 2, "{text}");
    }

    #[test]
    fn probes_each_serial_speed_before_resetting_the_adapter() {
        let probe = |script: Script| {
            let elm = Elm::init_within(
                ScriptedTransport::new(&script),
                Some(PROBE_TIMEOUT),
                &mut None,
            );
            elm.map(|elm| elm.identity().to_owned())
        };
        // A wrong speed: garbage, no prompt, and no reset.
        let error = probe(vec![("ATI\r".into(), "\u{fe}\u{80}".into())]).unwrap_err();
        assert!(matches!(error, Error::NotElm(_)), "{error}");
        // The Renolink cable: "?" to the first line it gets, and to the first after a
        // reset.
        let identity = probe(vec![
            says("ATI", &["?"]),
            says("ATZ", &["", "ELM327 v1.4b"]),
            says("ATI", &["?"]),
        ]);
        assert_eq!(identity.unwrap(), "ELM327 v1.4b");
    }

    #[test]
    fn identifies_a_clone_by_its_description() {
        let script = vec![
            says("ATZ", &[]),
            says("ATI", &["v2.1"]),
            says("AT@1", &["OBDII to RS232 Interpreter"]),
        ];
        let script = [script, vec![says("STI", &["?"]); 2]].concat();
        let elm = Elm::init(ScriptedTransport::new(&script)).unwrap();
        assert_eq!(elm.identity(), "OBDII to RS232 Interpreter");
    }

    #[test]
    fn rejects_other_devices() {
        let script = vec![
            says("ATZ", &["?"]),
            says("ATI", &["?"]),
            says("AT@1", &["?"]),
        ];
        let error = Elm::init(ScriptedTransport::new(&script)).err().unwrap();
        assert!(matches!(error, Error::NotElm(said) if said == "? | ? | ?"));
    }

    #[test]
    fn connects_to_can_ecu_like_ddt4all() {
        let mut elm = elm(can_setup("AT SP 6"), Bus::None);
        elm.connect_can("745", "765", Some(CanBitRate::Kbps500))
            .unwrap();
        // The same ECU again needs no setup.
        elm.connect_can("745", "765", Some(CanBitRate::Kbps500))
            .unwrap();
        elm.transport.assert_finished();
    }

    #[test]
    fn connects_with_29_bit_ids_at_250k() {
        let script = oks(&[
            "AT WS",
            "AT E1",
            "AT S0",
            "AT H0",
            "AT L0",
            "AT AL",
            "AT CAF0",
            "AT CAF0",
            "AT CFC1",
            "AT CP 18",
            "AT SH DA26F1",
            "AT FC SH 18DA26F1",
            "AT FC SD 30 00 00",
            "AT FC SM 1",
            "AT ST FF",
            "AT AT 0",
            "AT SP 9",
            "AT CAF0",
            "AT S0",
            "AT AL",
            "AT AT 1",
            "AT CRA 18DAF126",
        ]);
        let mut elm = elm(script, Bus::None);
        elm.connect_can("18da26f1", "18DAF126", Some(CanBitRate::Kbps250))
            .unwrap();
        elm.transport.assert_finished();
    }

    #[test]
    fn sets_everything_again_after_a_command_line() {
        let mut script = vec![says("AT SH 69F", &["OK"])];
        script.extend(can_setup("AT SP 6"));
        let mut elm = elm(script, can());
        assert_eq!(elm.command("AT SH 69F").unwrap(), "OK");
        // The same ECU again: the header may have changed, so all of it is set.
        elm.connect_can("745", "765", Some(CanBitRate::Kbps500))
            .unwrap();
        elm.connect_can("745", "765", Some(CanBitRate::Kbps500))
            .unwrap();
        elm.transport.assert_finished();
    }

    #[test]
    fn finds_the_speed_of_a_250k_car() {
        let mut script = can_setup("AT SP 6");
        script.push(says("021003", &["CAN ERROR"]));
        script.push(says("021003", &["CAN ERROR"]));
        script.extend(can_setup("AT SP 8"));
        script.push(says("021003", &["0250030000000000"]));
        script.push(says("023E00", &["027E000000000000"]));
        script.extend(can_setup("AT SP 8"));
        let mut elm = elm(script, Bus::None);
        elm.connect_can("745", "765", None).unwrap();
        assert_eq!(elm.start_session(&[0x10, 0x03]).unwrap(), [0x50, 0x03]);
        assert_eq!(elm.session.as_deref(), Some([0x10, 0x03].as_slice()));
        assert_eq!(elm.request(&[0x3E, 0x00]).unwrap(), [0x7E, 0x00]);
        // The next ECU is reached at it straight away.
        elm.invalidate();
        elm.connect_can("745", "765", None).unwrap();
        elm.transport.assert_finished();
    }

    #[test]
    fn keeps_its_speed_on_a_bus_that_was_asleep() {
        let script = vec![
            says("021003", &["CAN ERROR"]),
            says("021003", &["NO DATA"]),
            says("0210C0", &["NO DATA"]),
        ];
        let mut elm = elm(script, at_the_cars_speed());
        assert!(elm.start_session(&[0x10, 0x03]).is_err());
        assert!(elm.start_session(&[0x10, 0xC0]).is_err());
        elm.transport.assert_finished();
    }

    #[test]
    fn looks_for_the_speed_of_a_dead_bus_only_now_and_then() {
        let mut look = vec![
            says("021003", &["CAN ERROR"]),
            says("021003", &["CAN ERROR"]),
        ];
        look.extend(can_setup("AT SP 8"));
        look.push(says("021003", &["CAN ERROR"]));
        look.extend(can_setup("AT SP 6"));
        let mut script = look.clone();
        script.push(says("021003", &["CAN ERROR"]));
        script.extend(look);
        let mut elm = elm(script, at_the_cars_speed());
        assert!(is_can_error(&elm.start_session(&[0x10, 0x03])));
        assert!(is_can_error(&elm.start_session(&[0x10, 0x03])));
        elm.looked = Instant::now().checked_sub(LOOK_AGAIN * 2);
        assert!(is_can_error(&elm.start_session(&[0x10, 0x03])));
        elm.transport.assert_finished();
    }

    #[test]
    fn keeps_the_speed_an_ecu_answered_at_or_a_macro_chose() {
        let script = vec![
            says("021003", &["0250030000000000"]),
            says("021003", &["CAN ERROR"]),
        ];
        let mut answered = elm(script, at_the_cars_speed());
        answered.start_session(&[0x10, 0x03]).unwrap();
        assert!(is_can_error(&answered.start_session(&[0x10, 0x03])));
        answered.transport.assert_finished();

        let mut chosen = elm(vec![says("021003", &["CAN ERROR"])], can());
        assert!(is_can_error(&chosen.start_session(&[0x10, 0x03])));
        chosen.transport.assert_finished();
    }

    #[test]
    fn rejects_ids_that_are_not_hex() {
        let mut elm = elm(vec![], Bus::None);
        assert!(matches!(
            elm.connect_can("7E0;", "7E8", Some(CanBitRate::Kbps500)),
            Err(Error::Invalid(_))
        ));
    }

    #[test]
    fn requests_over_can() {
        let script = vec![
            says(
                "0322F190",
                &["101462F190564631", "2152313233343536", "2237383930414243"],
            ),
            says("03222001", &["037F2231"]),
            says("0221A0", &["NO DATA"]),
        ];
        let mut elm = elm(script, can());
        assert_eq!(
            elm.request(&[0x22, 0xF1, 0x90]).unwrap(),
            bytes("62F1905646315231323334353637383930414243")
        );
        // A negative response is a reply like any other.
        assert_eq!(
            elm.request(&[0x22, 0x20, 0x01]).unwrap(),
            [0x7F, 0x22, 0x31]
        );
        assert!(matches!(elm.request(&[0x21, 0xA0]), Err(Error::Adapter(m)) if m == "NO DATA"));
        elm.transport.assert_finished();
    }

    #[test]
    fn counts_current_data_attempts_separately_from_identification() {
        let mut elm = elm(
            vec![
                says("02010D", &["NO DATA"]),
                says("0322F40D", &["0462F40D20"]),
                says("0322F194", &["037F2231"]),
            ],
            can(),
        );
        elm.request(&[1, 13]).unwrap_err();
        elm.request(&[0x22, 0xf4, 13]).unwrap();
        elm.request(&[0x22, 0xf1, 0x94]).unwrap();
        assert_eq!(elm.activity.mode_01, 1);
        assert_eq!(elm.activity.uds_f4, 1);
        elm.transport.assert_finished();
    }

    #[test]
    fn logs_the_session_like_ddt4all() {
        let script = vec![
            says("03222001", &["037F2231"]),
            says("0221A0", &["NO DATA"]),
        ];
        let mut elm = elm(script, can());
        let (exchanges, requests) = (
            log::tests::Captured::default(),
            log::tests::Captured::default(),
        );
        elm.log = Some(SessionLog::new(exchanges.clone(), requests.clone()));
        elm.request(&[0x22, 0x20, 0x01]).unwrap();
        elm.request(&[0x21, 0xA0]).unwrap_err();
        assert_eq!(elm.activity.requests, 2);
        assert_eq!(elm.activity.negative, 1);
        assert_eq!(elm.activity.no_data, 1);

        let exchanges = exchanges.text();
        assert!(
            exchanges.contains("] Request: 03222001\n< ["),
            "{exchanges}"
        );
        assert!(
            exchanges.contains("] Response: 03222001\n037F2231\n\n>\n"),
            "{exchanges}"
        );
        let requests = requests.text();
        assert!(requests.contains(";745;222001;7F 22 31 ;\n"), "{requests}");
        assert!(
            requests.contains(";745;21A0; ;the adapter reported NO DATA\n"),
            "{requests}"
        );
    }

    #[test]
    fn waits_for_the_reply_after_response_pending() {
        let script = vec![
            says("031902AF", &["037F1978AAAAAAAA"]),
            says("023E80", &["NO DATA"]),
            // An ECU that doesn't take "no reply wanted" says so; that isn't the reply.
            says("023E80", &["037F3E12"]),
            says("023E80", &["037F1978AAAAAAAA"]),
            says(
                "023E80",
                &["100F5902FFC10187", "212F026324680701", "2208AA0000000000"],
            ),
        ];
        let mut elm = elm(script, can());
        assert_eq!(
            elm.request(&[0x19, 0x02, 0xAF]).unwrap(),
            bytes("5902FFC101872F02632468070108AA")
        );
        elm.transport.assert_finished();
    }

    #[test]
    fn waits_for_a_multi_frame_reply_with_manual_flow_control() {
        let script = vec![
            says("031902AF1", &["037F1978AAAAAAAA"]),
            says("023E80", &["100F5902FFC10187"]),
            says("3002002", &["212F026324680701", "2208AA0000000000"]),
        ];
        let mut elm = elm(script, can());
        elm.flow = Flow::Manual;
        assert_eq!(
            elm.request(&[0x19, 0x02, 0xAF]).unwrap(),
            bytes("5902FFC101872F02632468070108AA")
        );
        elm.transport.assert_finished();
    }

    fn obdlink(script: Script, bus: Bus) -> Elm<ScriptedTransport> {
        let mut elm = elm(script, bus);
        elm.stn = Stn::parse("STN1110 v4.2.0");
        elm.mask_fault_reads = false;
        elm
    }

    #[test]
    fn detects_an_obdlink() {
        let script = vec![
            says("STI", &["STN1110 v4.2.0"]),
            says("STI", &["STN1110 v4.2.0"]),
            says("STDI", &["OBDLink SX r4.2"]),
        ];
        let mut elm = elm(script, Bus::None);
        elm.identity = "ELM327 v1.4b".into();
        elm.detect_stn().unwrap();
        assert_eq!(elm.identity(), "OBDLink SX r4.2 (STN1110 v4.2.0)");
        assert!(elm.stn_isotp());
        // The full fault list comes through.
        assert!(!elm.mask_fault_reads);
        elm.transport.assert_finished();
    }

    #[test]
    fn leaves_plain_elms_and_old_stn_firmware_as_they_are() {
        let mut clone = elm(vec![says("STI", &["?"]), says("STI", &["?"])], Bus::None);
        clone.identity = "ELM327 v1.5".into();
        clone.detect_stn().unwrap();
        assert_eq!(
            (clone.identity(), clone.stn.is_none()),
            ("ELM327 v1.5", true)
        );
        assert!(clone.mask_fault_reads);

        let script = vec![
            says("STI", &["STN1110 v3.3.1"]),
            says("STI", &["STN1110 v3.3.1"]),
            says("STDI", &["?"]),
        ];
        let mut old = elm(script, Bus::None);
        old.identity = "ELM327 v1.3a".into();
        old.detect_stn().unwrap();
        assert_eq!(old.identity(), "ELM327 v1.3a (STN1110 v3.3.1)");
        assert!(!old.stn_isotp());
        assert!(old.mask_fault_reads);
    }

    #[test]
    fn reads_stn_chips() {
        let stn2 = Stn::parse("STN2255 v5.10.3").unwrap();
        assert_eq!(stn2, Stn::parse("  STN2255 v5.10.3  ").unwrap());
        let kind = |sti| Stn::parse(sti).unwrap().kind;
        assert_eq!(kind("STN2255 v5.10.3"), Kind::IsoTp);
        assert_eq!(kind("STN2120 v4.5.0"), Kind::IsoTp);
        // An early OBDLink SX, then its Renolink copy.
        assert_eq!(kind("STN1110 v2.1.1"), Kind::Plain);
        assert_eq!(kind("STN2120 v2.0.1"), Kind::Renolink);
        assert!(Stn::parse("ELM327 v1.5").is_none());
        assert!(Stn::parse("STN1110").is_none());
    }

    fn stn_can_setup() -> Script {
        oks(&[
            "AT WS",
            "AT E1",
            "AT S0",
            "AT H0",
            "AT L0",
            "AT AL",
            "AT CAF0",
            "AT CAF1",
            "STCSEGR 1",
            "STCSEGT 1",
            "AT CFC1",
            "AT SH 745",
            "AT FC SH 745",
            "AT FC SD 30 00 00",
            "AT FC SM 1",
            "AT ST FF",
            "AT AT 0",
            "AT SP 6",
            "AT CAF1",
            "AT S0",
            "AT AL",
            "AT AT 1",
            "AT CRA 765",
            "STCFCPA 745, 765",
        ])
    }

    #[test]
    fn host_framed_stpx_waits_for_clearance_and_preserves_the_reply() {
        let mut script = can_setup("AT SP 6");
        script.extend([
            says("STPX D:022101", &["03610142"]),
            says("STPX D:10082E1234010203,R:1", &["300100"]),
            says("STPX D:210405", &["036E1234"]),
        ]);
        let mut elm = obdlink(script, Bus::None);
        elm.set_adapter_options(0, false, true).unwrap();
        elm.connect_can("745", "765", None).unwrap();
        assert_eq!(elm.request(&[0x21, 1]).unwrap(), [0x61, 1, 0x42]);
        assert_eq!(
            elm.request(&[0x2e, 0x12, 0x34, 1, 2, 3, 4, 5]).unwrap(),
            [0x6e, 0x12, 0x34]
        );
        elm.transport.assert_finished();
    }

    #[test]
    fn connects_an_obdlink_doing_iso_tp_itself() {
        let mut elm = obdlink(stn_can_setup(), Bus::None);
        elm.connect_can("745", "765", Some(CanBitRate::Kbps500))
            .unwrap();
        assert!(elm.stn_isotp());
        elm.transport.assert_finished();
    }

    /// The plain ELM327 CAN setup after the chip refused `refused`.
    fn plain_after(refused: &str) -> Script {
        let mut script = stn_can_setup();
        let at = script
            .iter()
            .position(|(sent, _)| sent.trim() == refused)
            .unwrap();
        script.truncate(at);
        script.push(says(refused, &["?"]));

        script.extend(can_setup("AT SP 6"));
        script
    }

    #[test]
    fn drives_an_obdlink_with_old_firmware_as_a_plain_elm() {
        let mut script = can_setup("AT SP 6");
        script.push(says("021003", &["065003003201F4"]));
        let mut elm = elm(script, Bus::None);
        elm.stn = Stn::parse("STN1110 v2.1.1");
        elm.connect_can("745", "765", Some(CanBitRate::Kbps500))
            .unwrap();
        assert_eq!(elm.request(&[0x10, 0x03]).unwrap(), bytes("5003003201F4"));
        elm.transport.assert_finished();
    }

    fn renolink(script: Script, bus: Bus) -> Elm<ScriptedTransport> {
        let mut elm = elm(script, bus);
        elm.stn = Stn::parse("STN2120 v2.0.1");
        elm
    }

    #[test]
    fn sets_the_protocol_before_the_header_on_the_renolink_cable() {
        let script = oks(&[
            "AT WS",
            "AT E1",
            "AT S0",
            "AT H0",
            "AT L0",
            "AT AL",
            "AT CAF0",
            "AT CAF0",
            "AT CFC1",
            "AT ST FF",
            "AT AT 0",
            "AT SP 6",
            "AT SH 745",
            "AT FC SH 745",
            "AT FC SD 30 00 00",
            "AT FC SM 1",
            "AT CAF0",
            "AT S0",
            "AT AL",
            "AT AT 1",
            "AT CRA 765",
            "STPTO 1020",
        ]);
        let mut bad = script.clone();
        *bad.last_mut().unwrap() = says("STPTO 1020", &["?"]);
        let mut failed = renolink(bad, Bus::None);
        assert!(matches!(
            failed.connect_can("745", "765", None),
            Err(Error::Configuration(_))
        ));
        assert!(matches!(
            failed.request(&[0x21, 1]),
            Err(Error::NotConnected)
        ));
        failed.transport.assert_finished();
        let mut elm = renolink(script, Bus::None);
        elm.connect_can("745", "765", Some(CanBitRate::Kbps500))
            .unwrap();
        elm.transport.assert_finished();
    }

    #[test]
    fn requests_without_the_length_byte_through_the_renolink_cable() {
        // Its replies: frames run together, the prompt straight after, no echo.
        let reply = |command: &str, frames: &str| (format!("{command}\r"), format!("{frames}>"));
        let script = vec![
            reply("1003", "037F1012"),
            reply("2180", "100A6180010203042105060708000000"),
            // "Response pending", then the reply while listening.
            reply("2181", "037F2178"),
            reply("3E80", "0361810A"),
        ];
        let mut elm = renolink(script, can());
        assert_eq!(elm.request(&[0x10, 0x03]).unwrap(), [0x7F, 0x10, 0x12]);
        assert_eq!(
            elm.request(&[0x21, 0x80]).unwrap(),
            bytes("61800102030405060708")
        );
        assert_eq!(elm.request(&[0x21, 0x81]).unwrap(), [0x61, 0x81, 0x0A]);
        // A request needing more than one frame isn't sent.
        assert!(matches!(
            elm.request(&[0x2E, 0x01, 0, 0, 0, 0, 0, 0]),
            Err(Error::Invalid(_))
        ));
        elm.transport.assert_finished();
    }

    #[test]
    fn connects_as_a_plain_elm_when_the_chip_refuses_iso_tp() {
        let mut elm = obdlink(plain_after("STCSEGR 1"), Bus::None);
        elm.connect_can("745", "765", Some(CanBitRate::Kbps500))
            .unwrap();
        assert!(!elm.stn_isotp());
        assert!(elm.mask_fault_reads);
        elm.transport.assert_finished();
    }

    #[test]
    fn requests_through_the_stn_chip() {
        let script = vec![
            says("STPX D:22F1A0,R:1", &["62F1A0A5"]),
            // A multi-frame reply comes joined, the full fault list unmasked.
            says("STPX D:1902FF,R:1", &["5902FFC10187"]),
            says("STPX D:2101,R:1", &["NO DATA"]),
        ];
        let mut elm = obdlink(script, can());
        assert_eq!(
            elm.request(&[0x22, 0xF1, 0xA0]).unwrap(),
            [0x62, 0xF1, 0xA0, 0xA5]
        );
        assert_eq!(
            elm.request(&[0x19, 0x02, 0xFF]).unwrap(),
            bytes("5902FFC10187")
        );
        assert!(matches!(elm.request(&[0x21, 0x01]), Err(Error::Adapter(m)) if m == "NO DATA"));
        elm.transport.assert_finished();
    }

    #[test]
    fn sends_long_requests_by_length_to_the_stn_chip() {
        let payload: Vec<u8> = [vec![0x2E, 0x01], vec![0xAB; 298]].concat();
        let data = hex::upper(&payload);
        let script = vec![
            ("STPX L:300,R:1\r".into(), "STPX L:300,R:1\rDATA>".into()),
            says(&data, &["6E01AB"]),
        ];
        let mut elm = obdlink(script, can());
        assert_eq!(elm.request(&payload).unwrap(), [0x6E, 0x01, 0xAB]);
        elm.transport.assert_finished();
    }

    #[test]
    fn waits_for_the_reply_after_response_pending_on_an_stn_chip() {
        let script = vec![
            says("STPX D:1902FF,R:1", &["7F1978"]),
            says("STPX D:3E80,R:1", &["NO DATA"]),
            says("STPX D:3E80,R:1", &["7F3E12"]),
            says("STPX D:3E80,R:1", &["5902FFC10187"]),
        ];
        let mut elm = obdlink(script, can());
        assert_eq!(
            elm.request(&[0x19, 0x02, 0xFF]).unwrap(),
            bytes("5902FFC10187")
        );
        elm.transport.assert_finished();
    }

    #[test]
    fn falls_back_to_plain_elm_requests_when_the_chip_refuses_stpx() {
        let mut script = vec![says("STPX D:22F1A0,R:1", &["?"])];
        // Reconnected without the chip's ISO-TP, the request goes again.
        script.extend(can_setup("AT SP 6"));
        script.push(says("0322F1A0", &["0462F1A0A5"]));
        let mut elm = obdlink(script, can());
        assert_eq!(
            elm.request(&[0x22, 0xF1, 0xA0]).unwrap(),
            [0x62, 0xF1, 0xA0, 0xA5]
        );
        assert!(!elm.stn_isotp());
        elm.transport.assert_finished();
    }

    #[test]
    fn waits_for_the_reply_after_response_pending_on_kline() {
        let script = vec![
            says("310100", &["7F 31 78"]),
            // Listening only: the ECU's reply comes between further notices.
            ("AT MA\r".into(), "AT MA\r7F 31 78\r71 01 00 2A\r".into()),
            (" ".into(), "STOPPED\r\r>".into()),
        ];
        let mut elm = elm(script, kline());
        assert_eq!(
            elm.request(&[0x31, 0x01, 0x00]).unwrap(),
            [0x71, 0x01, 0x00, 0x2A]
        );
        elm.transport.assert_finished();
    }

    #[test]
    fn gives_up_on_a_silent_kline_ecu() {
        let script = vec![
            says("310100", &["7F 31 78"]),
            ("AT MA\r".into(), "AT MA\r".into()),
            (" ".into(), "\rSTOPPED\r\r>".into()),
        ];
        let mut elm = elm(script, kline());
        assert!(matches!(
            elm.request(&[0x31, 1, 0]),
            Err(Error::PendingTimeout)
        ));
        elm.transport.assert_finished();
    }

    /// ddt4all's sniffer setup, filtering on `filter`.
    fn sniffer_setup(protocol: &str, filter: &str) -> Script {
        let filter = format!("AT CRA {filter}");
        let commands = [
            "AT WS", "AT E1", "AT L0", "AT H0", "AT D0", protocol, "AT S0", "AT AL", "AT CAF0",
            &filter,
        ];
        oks(&commands)
    }

    /// Sniffs `id` until `frames` frames came, or the bus is quiet.
    fn sniff(
        elm: &mut Elm<ScriptedTransport>,
        id: &str,
        rate: CanBitRate,
        frames: usize,
    ) -> Result<Vec<Vec<u8>>, Error> {
        let mut heard = Vec::new();
        elm.sniff(id, rate, &mut |frame| {
            if let Some(frame) = frame {
                heard.push(frame.to_vec());
            }
            if heard.len() == frames || (frames == 0 && frame.is_none()) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })?;
        Ok(heard)
    }

    #[test]
    fn listens_to_one_can_id() {
        let mut script = sniffer_setup("AT SP 6", "40F");
        script.push((
            "AT MA\r".into(),
            "AT MA\r123456789ABCDEF012\r0300000000400000\rDATA ERROR\r0102\r".into(),
        ));
        script.push((" ".into(), "STOPPED\r\r>".into()));
        let mut elm = elm(script, can());
        let heard = sniff(&mut elm, "040F", CanBitRate::Kbps500, 2).unwrap();
        assert_eq!(heard, [bytes("0300000000400000"), bytes("0102")]);
        elm.transport.assert_finished();
        assert_eq!(elm.bus, Bus::None);
    }

    #[test]
    fn listens_to_29_bit_ids() {
        let mut script = sniffer_setup("AT SP 9", "18DAF110");
        script.push(("AT MA\r".into(), "AT MA\r".into()));
        script.push((" ".into(), "STOPPED\r\r>".into()));
        let mut elm = elm(script, can());
        assert!(
            sniff(&mut elm, "18DAF110", CanBitRate::Kbps250, 0)
                .unwrap()
                .is_empty()
        );
        elm.transport.assert_finished();
    }

    #[test]
    fn listens_again_after_buffer_full() {
        let mut script = sniffer_setup("AT SP 6", "123");
        script.push(("AT MA\r".into(), "AT MA\r0102\rBUFFER FULL\r\r>".into()));
        script.push(("AT MA\r".into(), "0304\r".into()));
        script.push((" ".into(), "STOPPED\r\r>".into()));
        let mut elm = elm(script, can());
        let heard = sniff(&mut elm, "123", CanBitRate::Kbps500, 2).unwrap();
        assert_eq!(heard, [bytes("0102"), bytes("0304")]);
        elm.transport.assert_finished();
    }

    #[test]
    fn says_why_the_adapter_stopped_listening() {
        let mut script = sniffer_setup("AT SP 6", "123");
        script.push(("AT MA\r".into(), "AT MA\rCAN ERROR\r\r>".into()));
        let mut elm = elm(script, can());
        let error = sniff(&mut elm, "123", CanBitRate::Kbps500, 1).unwrap_err();
        assert!(matches!(error, Error::Adapter(said) if said == "CAN ERROR"));
        for id in ["0800", "2000000000", "7G"] {
            assert!(matches!(
                sniff(&mut elm, id, CanBitRate::Kbps500, 1),
                Err(Error::Invalid(_))
            ));
        }
    }

    #[test]
    fn sends_multi_frame_request_over_can() {
        let script = vec![
            says("100A2EF190414243", &["310000", "300000"]),
            says("2144454647", &["036EF190"]),
        ];
        let mut elm = elm(script, can());
        let write = bytes("2EF19041424344454647");
        assert_eq!(elm.request(&write).unwrap(), [0x6E, 0xF1, 0x90]);
        elm.transport.assert_finished();
    }

    fn long_reply_cfs() -> [&'static str; 4] {
        [
            "2105060708090A0B",
            "220C0D0E0F101112",
            "2313141516171819",
            "241A1B1C1D1E1F20",
        ]
    }

    fn long_reply() -> Vec<u8> {
        [vec![0x61, 0xA0], (1..=30).collect()].concat()
    }

    #[test]
    fn counts_reads_once_an_ecu_has_answered() {
        let mut script = vec![
            says("021003", &["065003003201F4AA"]),
            ok("AT CFC0"),
            says("0322F1A01", &["0462F1A0A5AAAAAA"]),
            says("0221141", &["1010611400000000"]),
            says("3002002", &["2100000000000000", "2200000000AAAAAA"]),
            // Writes go out as before, so a late reply isn't missed.
            ok("AT CFC1"),
            says("042E420001", &["037F2E78AAAAAAAA", "036E4200AAAAAAAA"]),
        ];
        // The next ECU's are counted from the start, and its silence is believed.
        script.extend(can_setup("AT SP 6"));
        script.push(ok("AT CFC0"));
        script.push(says("0210031", &["NO DATA"]));
        let mut elm = counting(script, Counting::Untried);
        elm.start_session(&[0x10, 0x03]).unwrap();
        assert_eq!(elm.request(&bytes("22F1A0")).unwrap(), bytes("62F1A0A5"));
        assert_eq!(elm.request(&[0x21, 0x14]).unwrap().len(), 16);
        assert_eq!(elm.request(&bytes("2E420001")).unwrap(), bytes("6E4200"));
        elm.connect_can("745", "765", None).unwrap();
        assert!(matches!(
            elm.start_session(&[0x10, 0x03]),
            Err(Error::Adapter(note)) if note == "NO DATA"
        ));
        elm.transport.assert_finished();
    }

    #[test]
    fn stops_counting_with_an_adapter_that_cant() {
        for failure in ["?", "NO DATA"] {
            let script = vec![
                says("021003", &["065003003201F4AA"]),
                ok("AT CFC0"),
                says("0322F1A01", &[failure]),
                ok("AT CFC1"),
                says("0322F1A0", &["0462F1A0A5AAAAAA"]),
                says("0322F1A0", &["0462F1A0A5AAAAAA"]),
            ];
            let mut elm = counting(script, Counting::Untried);
            elm.start_session(&[0x10, 0x03]).unwrap();
            assert_eq!(elm.request(&bytes("22F1A0")).unwrap(), bytes("62F1A0A5"));
            assert_eq!(elm.request(&bytes("22F1A0")).unwrap(), bytes("62F1A0A5"));
            elm.transport.assert_finished();
        }
    }

    #[test]
    fn asks_again_uncounted_when_the_ecu_also_broadcasts() {
        let script = vec![
            ok("AT CFC0"),
            says("0221011", &["03610240AAAAAAAA"]),
            ok("AT CFC1"),
            says("022101", &["03610240AAAAAAAA", "03610140AAAAAAAA"]),
            says("022101", &["03610240AAAAAAAA", "03610140AAAAAAAA"]),
        ];
        let mut elm = counting(script, Counting::Works);
        assert_eq!(elm.request(&[0x21, 0x01]).unwrap(), bytes("610140"));
        assert_eq!(elm.request(&[0x21, 0x01]).unwrap(), bytes("610140"));
        elm.transport.assert_finished();
    }

    #[test]
    fn waits_for_a_counted_reply_after_response_pending() {
        let script = vec![
            ok("AT CFC0"),
            says("0322F1941", &["037F2278AAAAAAAA"]),
            // The adapter asks for the rest of a long reply itself again.
            ok("AT CFC1"),
            says("023E80", &["100862F194323835", "21303433AAAAAAAA"]),
        ];
        let mut elm = counting(script, Counting::Works);
        assert_eq!(
            elm.request(&bytes("22F194")).unwrap(),
            bytes("62F1943238353034")
        );
        elm.transport.assert_finished();
    }

    #[test]
    fn paces_long_requests_when_reads_are_counted() {
        let script = vec![
            ok("AT CFC0"),
            says("023E001", &["027E00AAAAAAAAAA"]),
            ok("AT CFC1"),
            says("10142EF190000102", &["300000AAAAAAAAAA"]),
            ok("AT R0"),
            says("2103040506070809", &[]),
            ok("AT R1"),
            says(
                "220A0B0C0D0E0F10",
                &["037F2E78AAAAAAAA", "036EF190AAAAAAAA"],
            ),
        ];
        let mut elm = counting(script, Counting::Works);
        elm.request(&[0x3E, 0x00]).unwrap();
        let write: Vec<u8> = bytes("2EF190").into_iter().chain(0..17).collect();
        assert_eq!(elm.request(&write).unwrap(), bytes("6EF190"));
        elm.transport.assert_finished();
    }

    #[test]
    fn macros_can_query_the_adapter_between_reads_but_must_reinit_after_changes() {
        use crate::macros::{self, Console, Definitions};
        struct Output;
        impl Console for Output {
            fn print(&mut self, _: &str) {}
            fn take_key(&mut self, _: &str) -> bool {
                false
            }
            fn stopped(&self) -> bool {
                false
            }
        }
        let mut script = can_setup("AT SP 6");
        script.extend([
            says("022101", &["026101"]),
            says("ATI", &["ELM327 v1.5"]),
            says("022101", &["026101"]),
            ok("AT SH 746"),
        ]);
        let mut adapter = elm(script, Bus::None);
        let lines = [
            "$addr = 26",
            "can500",
            "2101",
            "ATI",
            "2101",
            "AT SH 746",
            "2101",
            "ATI",
        ]
        .map(String::from);
        assert!(matches!(
            macros::run(&mut adapter, &Definitions::default(), &lines, &mut Output),
            Err(macros::Error::Adapter(Error::NotConnected))
        ));
        adapter.transport.assert_finished();
        let mut adapter = elm(vec![says("AT WS", &["?"])], Bus::None);
        assert!(matches!(
            macros::run(&mut adapter, &Definitions::default(), &lines, &mut Output),
            Err(macros::Error::Adapter(Error::Configuration(_)))
        ));
        adapter.transport.assert_finished();
    }

    #[test]
    fn a_command_line_finds_flow_control_on() {
        let script = vec![
            ok("AT CFC0"),
            says("023E001", &["027E00AAAAAAAAAA"]),
            ok("AT CFC1"),
            ok("AT SH 7E0"),
        ];
        let mut elm = counting(script, Counting::Works);
        elm.request(&[0x3E, 0x00]).unwrap();
        elm.command("AT SH 7E0").unwrap();
        assert!(matches!(elm.request(&[0x3E, 0]), Err(Error::NotConnected)));
        elm.transport.assert_finished();
    }

    #[test]
    fn tells_replies_to_a_read_from_others() {
        let answered = |request: &str, reply: &str| answers(&bytes(request), &bytes(reply));
        assert!(answered("22F190", "62F19041"));
        assert!(answered("22F1", "7F2231"));
        assert!(answered("2101", "6101"));
        assert!(answered("10C0", "50"));
        assert!(!answered("22F190", "62F18A41"), "another identifier");
        assert!(!answered("222098", "5902FFC1"), "a late fault list");
        assert!(!answered("2101", "7F2231"), "another request refused");
        assert!(!answered("2101", "7F2178"), "pending");
    }

    #[test]
    fn falls_back_to_manual_flow_control_on_frame_errors() {
        let script = vec![
            says(
                "0221A0",
                &["102061A001020304", "2105060708090A0B", "230C0D0E0F101112"],
            ),
            ok("AT CFC0"),
            says("0221A01", &["102061A001020304"]),
            says("3004004", &long_reply_cfs()),
            // Manual flow control stays on.
            says("0221A01", &["102061A001020304"]),
            says("3004004", &long_reply_cfs()),
        ];
        let mut elm = elm(script, can());
        assert_eq!(elm.request(&[0x21, 0xA0]).unwrap(), long_reply());
        assert_eq!(elm.request(&[0x21, 0xA0]).unwrap(), long_reply());
        elm.transport.assert_finished();
    }

    #[test]
    fn falls_back_on_buffer_full() {
        let script = vec![
            says("0221A0", &["102061A001020304", "BUFFER FULL"]),
            ok("AT CFC0"),
            says("0221A01", &["102061A001020304"]),
            says("3004004", &long_reply_cfs()[..2]),
            says("3002002", &long_reply_cfs()[2..]),
        ];
        let mut elm = elm(script, can());
        assert_eq!(elm.request(&[0x21, 0xA0]).unwrap(), long_reply());
        elm.transport.assert_finished();
    }

    #[test]
    fn manual_flow_control_paces_multi_frame_requests() {
        // 18 bytes: a first frame and two consecutive frames.
        let write = bytes("2E0101AABBCCDDEEFF00112233445566");
        let frames = ["10102E0101AABBCC", "21DDEEFF00112233", "22445566"];
        let script = vec![
            says(frames[0], &["300800"]),
            // Block size 8: the next frame goes without waiting...
            ok("AT R0"),
            (format!("{}\r", frames[1]), format!("{}\r>", frames[1])),
            // ...and the last waits for the reply.
            ok("AT R1"),
            says(&format!("{}1", frames[2]), &["036E0101"]),
        ];
        let mut elm = elm(script, can());
        elm.flow = Flow::Manual;
        assert_eq!(elm.request(&write).unwrap(), [0x6E, 0x01, 0x01]);
        elm.transport.assert_finished();
    }

    #[test]
    fn stops_asking_for_frames_that_never_come() {
        let script = vec![
            says("0221A01", &["102061A001020304"]),
            says("3004004", &["CAN ERROR"]),
        ];
        let mut elm = elm(script, can());
        elm.flow = Flow::Manual;
        assert!(matches!(elm.request(&[0x21, 0xA0]), Err(Error::Frames(_))));
    }

    #[test]
    fn reads_faults_with_mask_af() {
        let script = vec![says("031902AF", &["035902AF"])];
        let mut elm = elm(script, can());
        elm.request(&[0x19, 0x02, 0xFF]).unwrap();
        elm.transport.assert_finished();
    }

    #[test]
    fn a_fresh_link_requires_reopening_the_target() {
        use crate::{
            db::EcuFile,
            session::{Error as SessionError, Session},
        };
        let file=EcuFile::from_json(br#"{"ecuname":"Example","obd":{"protocol":"CAN","send_id":"745","recv_id":"765","funcaddr":"26"},"requests":[],"devices":[],"data":{}}"#).unwrap();
        let mut script = can_setup("AT SP 6");
        script.push(says("0210C0", &["0250C0"]));
        let mut lost = script.clone();
        lost.push(("022101\r".into(), "026101\r".into()));
        let mut session = Session::new(elm(lost, Bus::None));
        session.open(file).unwrap();
        assert!(matches!(
            session.send_command(&[0x21, 1]),
            Err(SessionError::Adapter(Error::Desynchronized))
        ));
        let mut resumed = session.release_adapter()(elm(vec![], Bus::None)).unwrap();
        assert!(resumed.ecu().is_none());
        assert!(resumed.send_command(&[0x21, 1]).is_err());
    }

    #[test]
    fn keeps_the_session_alive() {
        let script = vec![
            says("0210C0", &["0250C0"]),
            says("0210C0", &["0250C0"]),
            says("022101", &["0461010203"]),
        ];
        let mut elm = elm(script, can());
        assert_eq!(elm.start_session(&[0x10, 0xC0]).unwrap(), [0x50, 0xC0]);
        elm.keep_alive = Duration::ZERO;
        thread::sleep(Duration::from_millis(2));
        assert_eq!(
            elm.request(&[0x21, 0x01]).unwrap(),
            [0x61, 0x01, 0x02, 0x03]
        );
        elm.transport.assert_finished();
    }

    #[test]
    fn needs_a_connection_and_a_prompt() {
        let mut idle = elm(vec![], Bus::None);
        assert!(matches!(
            idle.request(&[0x3E, 0x00]),
            Err(Error::NotConnected)
        ));
        let script = vec![("023E00\r".to_owned(), "023E00\r".to_owned())];
        let mut silent = elm(script, can());
        assert!(matches!(
            silent.request(&[0x3E, 0x00]),
            Err(Error::Timeout(_))
        ));
    }

    fn kline_setup() -> Script {
        oks(&[
            "AT WS",
            "AT E1",
            "AT S1",
            "AT L1",
            "AT D1",
            "AT SH 81 7A F1",
            "AT SW 96",
            "AT WM 81 7A F1 3E",
            "AT IB10",
            "AT ST FF",
        ])
    }

    #[test]
    fn never_starts_kline_after_failed_setup() {
        let mut setup = kline_setup();
        setup.extend(oks(&["AT AT 0", "AT SP 5"]));
        for i in 0..setup.len() {
            let mut script = setup[..=i].to_vec();
            script[i].1 = "?\r>".into();
            let mut adapter = elm(script, can());
            assert!(matches!(
                adapter.connect_kline("7A", KLineInit::Fast),
                Err(Error::Configuration(_))
            ));
            assert!(matches!(
                adapter.request(&[0x21, 1]),
                Err(Error::NotConnected)
            ));
            adapter.transport.assert_finished();
        }
        for (reply, configuration) in [("NO DATA", false), ("NOT OK", true)] {
            let mut script = setup.clone();
            script.push(says("AT FI", &[reply]));
            let mut adapter = elm(script, Bus::None);
            let error = adapter.connect_kline("7A", KLineInit::Fast).unwrap_err();
            assert_eq!(error.requires_reconnect(), configuration);
            adapter.transport.assert_finished();
        }
        let mut clone = renolink(vec![], can());
        assert!(clone.connect_kline("7A", KLineInit::Slow).is_err());
        assert_eq!(clone.bus, Bus::None);
    }
    #[test]
    fn connects_to_kline_ecu_with_fast_init() {
        let mut script = kline_setup();
        script.extend(oks(&["AT AT 0", "AT SP 5"]));
        script.extend([
            says("AT FI", &["BUS INIT: OK"]),
            ok("AT AT 1"),
            says("81", &["C1 EF 8F"]),
        ]);
        let mut elm = elm(script, Bus::None);
        elm.connect_kline("7a", KLineInit::Fast).unwrap();
        elm.transport.assert_finished();
    }

    #[test]
    fn slow_init_falls_back_to_fast_init() {
        let mut ok_script = kline_setup();
        ok_script.extend([
            ok("AT AT 0"),
            ok("AT SP 4"),
            ok("AT IIA 7A"),
            says("AT SI", &["BUS INIT: ...OK"]),
        ]);
        ok_script.extend([ok("AT AT 1"), says("81", &["C1 EF 8F"])]);
        let mut slow = elm(ok_script, Bus::None);
        slow.connect_kline("7A", KLineInit::Slow).unwrap();
        slow.transport.assert_finished();

        let mut fallback = kline_setup();
        fallback.extend([
            ok("AT AT 0"),
            ok("AT SP 4"),
            ok("AT IIA 7A"),
            says("AT SI", &["BUS INIT: ...ERROR"]),
        ]);
        fallback.extend([
            ok("AT SP 5"),
            says("AT FI", &["BUS INIT: OK"]),
            ok("AT AT 1"),
        ]);
        fallback.push(says("81", &["C1 EF 8F"]));
        let mut slow = elm(fallback, Bus::None);
        slow.connect_kline("7A", KLineInit::Slow).unwrap();
        slow.transport.assert_finished();
    }

    #[test]
    fn retries_a_failed_fast_init_only_once_after_slow_init() {
        for (slow, success) in [(true, true), (false, true), (false, false)] {
            let mut script = kline_setup();
            script.extend(oks(&["AT AT 0", "AT SP 5"]));
            script.push(says("AT FI", &["BUS INIT: FB ERROR"]));
            script.extend(oks(&["AT SP 4", "AT IIA 7A"]));
            script.push(says(
                "AT SI",
                &[if slow {
                    "BUS INIT: OK"
                } else {
                    "BUS INIT: ...ERROR"
                }],
            ));
            if !slow {
                script.push(ok("AT SP 5"));
                script.push(says(
                    "AT FI",
                    &[if success {
                        "BUS INIT: OK"
                    } else {
                        "BUS INIT: FB ERROR"
                    }],
                ));
            }
            if success {
                script.extend([ok("AT AT 1"), says("81", &["C1 EF 8F"])]);
            }
            let mut adapter = elm(script, Bus::None);
            assert_eq!(
                adapter.connect_kline("7A", KLineInit::Fast).is_ok(),
                success
            );
            adapter.transport.assert_finished();
        }
    }

    #[test]
    fn iso8_uses_its_wake_address_and_reinitializes_after_failure() {
        let mut script = vec![];
        for response in ["BUS INIT: ...ERROR", "BUS INIT: OK"] {
            script.extend(kline_setup());
            script.extend(oks(&[
                "AT SP 3",
                "AT AT 0",
                "AT H0",
                "AT AL",
                "AT KW0",
                "AT IIA 12",
            ]));
            script.extend([says("AT SI", &[response]), ok("AT AT 1")]);
        }
        let mut adapter = elm(script, Bus::None);
        let init = KLineInit::Iso9141At(0x12);
        assert!(adapter.connect_kline("7A", init).is_err());
        assert_eq!(adapter.bus, Bus::None);
        adapter.connect_kline("7A", init).unwrap();
        adapter.connect_kline("7A", init).unwrap();
        adapter.transport.assert_finished();
    }

    #[test]
    fn connects_to_iso9141_ecu() {
        let mut script = kline_setup();
        script.extend(oks(&[
            "AT SP 3",
            "AT AT 0",
            "AT H0",
            "AT AL",
            "AT KW0",
            "AT IIA 7A",
        ]));
        script.extend([says("AT SI", &["BUS INIT: ...OK"]), ok("AT AT 1")]);
        let mut elm = elm(script, Bus::None);
        elm.connect_kline("7A", KLineInit::Iso9141).unwrap();
        elm.transport.assert_finished();
    }

    #[test]
    fn requests_over_kline() {
        let script = vec![
            says("21A0", &["BUS INIT: ...OK", "61 A0 01 02"]),
            says("3101", &["7F 31 78", "71 01 00"]),
            says("21A1", &["NO DATA"]),
        ];
        let mut elm = elm(script, kline());
        assert_eq!(
            elm.request(&[0x21, 0xA0]).unwrap(),
            [0x61, 0xA0, 0x01, 0x02]
        );
        assert_eq!(elm.request(&[0x31, 0x01]).unwrap(), [0x71, 0x01, 0x00]);
        assert!(matches!(elm.request(&[0x21, 0xA1]), Err(Error::Adapter(m)) if m == "NO DATA"));
        elm.transport.assert_finished();
    }

    #[test]
    fn opens_a_wifi_adapter() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let adapter = thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            // ATZ, ATI, then the STN probe a plain ELM327 doesn't know.
            for answer in [
                "\r\rELM327 v2.1\r\r>",
                "\rELM327 v2.1\r\r>",
                "\r?\r\r>",
                "\r?\r\r>",
            ] {
                let mut command = Vec::new();
                let mut byte = [0];
                while connection.read(&mut byte).unwrap() == 1 && byte[0] != b'\r' {
                    command.push(byte[0]);
                }
                connection.write_all(&command).unwrap();
                connection.write_all(answer.as_bytes()).unwrap();
            }
        });
        let elm = Elm::open_tcp(&address, None).unwrap();
        assert_eq!(elm.identity(), "ELM327 v2.1");
        adapter.join().unwrap();
    }

    #[test]
    fn missing_serial_port_fails_at_once() {
        let started = Instant::now();
        let result = Elm::open_serial("diagally-no-such-port", 38400, None);
        assert!(matches!(result, Err(Error::Io(_))));
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn refuses_to_continue_without_clearance() {
        for note in [
            "NO DATA",
            "310000",
            "320000",
            "3000",
            "310000\r310000\r310000\r310000\r300000",
        ] {
            let mut elm = elm(vec![says("100A2EF190414243", &[note])], can());
            assert!(elm.request(&bytes("2EF19041424344454647")).is_err());
            elm.transport.assert_finished();
        }
    }
}
