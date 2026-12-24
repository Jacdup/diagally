//! Diagnostics over IP (ISO 13400-2): a car's ECUs through its Ethernet
//! diagnostic gateway, with no adapter between. Port of ddt4all's `core/doip`.
//!
//! On the cars whose DoIP gateways DDT2000's `vehicles/projects.xml` lists, ECUs
//! on Ethernet answer at their diagnostic address, and CAN ECUs at 0x1000 + it,
//! through the gateway.

use std::collections::BTreeMap;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::ops::ControlFlow;
use std::time::{Duration, Instant};

use crate::elm::{CanBitRate, Error, KLineInit, SessionLog};
use crate::proto::NegativeResponse;
use crate::session::Adapter;

/// The port gateways listen on, for TCP and discovery alike.
pub const PORT: u16 = 13400;
/// diagally's logical address: the first for external test equipment.
const TESTER: u16 = 0x0E00;
/// Where CAN ECUs' logical addresses start, behind the gateway.
const CAN_ECUS: u16 = 0x1000;
/// ISO 13400-2:2012's protocol version. Gateways that want another say so.
const VERSION: u8 = 0x02;
/// The version vehicle identification requests carry, which any gateway answers.
const ANY_VERSION: u8 = 0xFF;
/// Longest message taken: far more than any diagnostic reply.
const MAX_PAYLOAD: usize = 1 << 20;
/// How long the gateway has to answer it, and cars to answer discovery (A_DoIP_Ctrl).
const CONTROL_TIMEOUT: Duration = Duration::from_secs(2);
/// How long an ECU has to answer once the gateway passed the request on.
const REPLY_TIMEOUT: Duration = Duration::from_secs(1);
/// How long it has after saying the reply will take longer (P2*).
const PENDING_TIMEOUT: Duration = Duration::from_secs(5);
/// Sessions lapse after 5 s without requests (S3): past this, the session start
/// goes out again before the next request, as on CAN.
const KEEP_ALIVE: Duration = Duration::from_secs(4);

// Payload types.
const GENERIC_NACK: u16 = 0x0000;
const VEHICLE_IDENTIFICATION_REQUEST: u16 = 0x0001;
const VEHICLE_IDENTIFICATION: u16 = 0x0004;
const ROUTING_ACTIVATION_REQUEST: u16 = 0x0005;
const ROUTING_ACTIVATION: u16 = 0x0006;
const ALIVE_CHECK_REQUEST: u16 = 0x0007;
const ALIVE_CHECK: u16 = 0x0008;
const DIAGNOSTIC_MESSAGE: u16 = 0x8001;
const DIAGNOSTIC_ACK: u16 = 0x8002;
const DIAGNOSTIC_NACK: u16 = 0x8003;

/// A car that answered on Ethernet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vehicle {
    pub ip: IpAddr,
    /// Empty if the car doesn't know it yet.
    pub vin: String,
    /// The gateway's logical address.
    pub gateway: u16,
}

/// Cars that answer on the system's networks within `timeout`.
pub fn discover(timeout: Duration) -> io::Result<Vec<Vehicle>> {
    // shortcut: reaches the network the system prefers for broadcasts, and
    // link-local ones (a cable straight to the car); list the system's networks
    // if a car on another one goes unseen.
    let everywhere = [Ipv4Addr::BROADCAST, Ipv4Addr::new(169, 254, 255, 255)];
    discover_at(&everywhere.map(|ip| SocketAddr::from((ip, PORT))), timeout)
}

/// Cars that answer a vehicle identification request sent to each of `targets`
/// within `timeout`, once each.
fn discover_at(targets: &[SocketAddr], timeout: Duration) -> io::Result<Vec<Vehicle>> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_broadcast(true)?;
    let request = message(ANY_VERSION, VEHICLE_IDENTIFICATION_REQUEST, &[]);
    for target in targets {
        // A network that isn't there is no reason to miss the others.
        let _ = socket.send_to(&request, target);
    }
    let deadline = Instant::now() + timeout;
    let mut found = BTreeMap::new();
    let mut packet = [0; 512];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        socket.set_read_timeout(Some(left))?;
        let (read, from) = match socket.recv_from(&mut packet) {
            Ok(received) => received,
            Err(e) if is_timeout(&e) => break,
            // Windows reports an unreachable target of an earlier send here.
            Err(e) if e.kind() == ErrorKind::ConnectionReset => continue,
            Err(e) => return Err(e),
        };
        if let Some(vehicle) = vehicle(&packet[..read], from.ip()) {
            found.insert(vehicle.ip, vehicle);
        }
    }
    Ok(found.into_values().collect())
}

/// The car a vehicle identification reply from `ip` describes.
fn vehicle(packet: &[u8], ip: IpAddr) -> Option<Vehicle> {
    let (_, kind, length) = header(packet.get(..8)?.try_into().ok()?).ok()?;
    let payload = packet.get(8..)?;
    if kind != VEHICLE_IDENTIFICATION || payload.len() != length || length < 19 {
        return None;
    }
    // Cars that don't know their VIN yet send zeros or FFs.
    let vin = payload[..17]
        .iter()
        .filter(|b| b.is_ascii_alphanumeric())
        .map(|&b| char::from(b))
        .collect();
    Some(Vehicle {
        ip,
        vin,
        gateway: u16::from_be_bytes([payload[17], payload[18]]),
    })
}

/// Query both optional UDP services independently. A gateway may support only one.
#[derive(Default, Debug, serde::Serialize)]
pub struct Status {
    pub sockets: Option<(u8, u8)>,
    pub max_bytes: Option<u32>,
    pub node: Option<u8>,
    pub power: Option<u8>,
}

pub fn status(address: &str, timeout: Duration) -> Result<Status, Error> {
    let target = socket_address(address)?;
    let socket = UdpSocket::bind(if target.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    })?;
    socket.connect(target)?;
    socket.send(&message(VERSION, 0x4001, &[]))?;
    socket.send(&message(VERSION, 0x4003, &[]))?;
    let mut status = Status::default();
    let deadline = Instant::now() + timeout;
    let mut packet = [0; 64];
    while status.sockets.is_none() || status.power.is_none() {
        let wait = deadline.saturating_duration_since(Instant::now());
        if wait.is_zero() {
            break;
        }
        socket.set_read_timeout(Some(wait))?;
        let n = match socket.recv(&mut packet) {
            Ok(n) if n >= 8 => n,
            Ok(_) => continue,
            Err(e) if is_timeout(&e) => break,
            Err(e) => return Err(e.into()),
        };
        let Ok((_, kind, len)) = header(packet[..8].try_into().unwrap()) else {
            continue;
        };
        if n != len + 8 {
            continue;
        }
        match (kind, &packet[8..n]) {
            (0x4002, [node, max, active, extra @ ..]) if matches!(extra.len(), 0 | 4) => {
                status.node = Some(*node);
                status.sockets = Some((*active, *max));
                status.max_bytes = extra.try_into().ok().map(u32::from_be_bytes);
            }
            (0x4004, [power]) => status.power = Some(*power),
            _ => {}
        }
    }
    Ok(status)
}

enum Channel {
    Plain(TcpStream),
    Secure(Box<native_tls::TlsStream<TcpStream>>),
}

/// A connection to a car's diagnostic gateway.
pub struct Doip {
    stream: Channel,
    version: u8,
    /// The gateway's logical address.
    gateway: u16,
    /// The ECU requests go to.
    target: Option<u16>,
    /// The session last started, kept alive.
    session: Option<Vec<u8>>,
    last_request: Instant,
    /// [`REPLY_TIMEOUT`]; shorter in tests.
    control_timeout: Duration,
    reply_timeout: Duration,
    log: Option<SessionLog>,
}

impl Doip {
    /// Connects to the gateway at `address` ("<ip>" or "<ip>:<port>") and asks it
    /// to pass diagnostics on to the car's ECUs.
    pub fn connect(address: &str) -> Result<Self, Error> {
        Self::connect_with_timeout(address, None)
    }

    pub fn connect_with_timeout(address: &str, timeout: Option<Duration>) -> Result<Self, Error> {
        Self::open(address, timeout, false)
    }

    /// TLS uses the system trust store and verifies the name the user supplied.
    /// Version negotiation must never downgrade to an unauthenticated socket.
    pub fn open(address: &str, timeout: Option<Duration>, secure: bool) -> Result<Self, Error> {
        let gateway = socket_address(address)?;
        let host = address
            .trim()
            .rsplit_once(':')
            .map_or(address.trim(), |(hostname, _)| hostname);
        let tls = secure.then_some(host.trim_matches(['[', ']']));
        match Self::activate(gateway, VERSION, timeout, tls) {
            // A gateway refuses another version than its own, saying which.
            Err(Activation::Version(version)) => {
                Self::activate(gateway, version, timeout, tls).map_err(Activation::into_error)
            }
            result => result.map_err(Activation::into_error),
        }
    }

    fn activate(
        address: SocketAddr,
        version: u8,
        timeout: Option<Duration>,
        tls: Option<&str>,
    ) -> Result<Self, Activation> {
        let control_timeout = timeout.unwrap_or(CONTROL_TIMEOUT);
        let stream = TcpStream::connect_timeout(&address, control_timeout)?;
        stream.set_write_timeout(Some(control_timeout))?;
        stream.set_nodelay(true)?;
        let stream = if let Some(host) = tls {
            stream.set_read_timeout(Some(control_timeout))?;
            let connector = native_tls::TlsConnector::new().map_err(io::Error::other)?;
            let channel = connector
                .connect(host, stream)
                .map_err(|err| io::Error::other(err.to_string()))?;
            Channel::Secure(Box::new(channel))
        } else {
            Channel::Plain(stream)
        };
        let mut doip = Self {
            stream,
            version,
            gateway: 0,
            target: None,
            session: None,
            last_request: Instant::now(),
            control_timeout,
            reply_timeout: timeout.unwrap_or(REPLY_TIMEOUT),
            log: None,
        };
        // Default activation; four reserved bytes.
        let request = [&TESTER.to_be_bytes()[..], &[0x00, 0, 0, 0, 0]].concat();
        doip.send(ROUTING_ACTIVATION_REQUEST, &request)?;
        let deadline = Instant::now() + control_timeout;
        loop {
            let Some((version, kind, payload)) = doip.receive(deadline)? else {
                let silent = Error::Invalid("the car's gateway didn't answer".into());
                return Err(Activation::Error(silent));
            };
            match kind {
                GENERIC_NACK if version != doip.version => {
                    return Err(Activation::Version(version));
                }
                GENERIC_NACK => {
                    let code = payload.first().copied().unwrap_or_default();
                    return Err(Activation::Refused(format!("code {code:02X}")));
                }
                ROUTING_ACTIVATION => {
                    // Tester address, gateway address, response code, reserved.
                    let [_, _, high, low, code, ..] = payload[..] else {
                        return Err(Activation::Error(garbled()));
                    };
                    if code != 0x10 {
                        return Err(Activation::Refused(refusal(code)));
                    }
                    doip.gateway = u16::from_be_bytes([high, low]);
                    return Ok(doip);
                }
                _ => {}
            }
        }
    }

    /// The gateway's logical address.
    pub fn gateway(&self) -> u16 {
        self.gateway
    }

    /// Records the session's requests from here on, in ddt4all's format.
    pub fn log_to(&mut self, log: SessionLog) {
        self.log = Some(log);
    }

    /// Sends requests to the ECU at diagnostic address `address` (hex), plus
    /// `offset`, from now on.
    fn reach(&mut self, address: &str, offset: u16) -> Result<(), Error> {
        let target = u16::from_str_radix(address, 16)
            .ok()
            .and_then(|address| address.checked_add(offset))
            .ok_or_else(|| Error::Invalid(format!("{address:?} isn't an ECU address")))?;
        self.target = Some(target);
        self.session = None;
        Ok(())
    }

    /// Sends the session start again if the session may have lapsed.
    fn keep_session_alive(&mut self, target: u16) -> Result<(), Error> {
        let Some(session) = self.session.clone() else {
            return Ok(());
        };
        if self.last_request.elapsed() <= KEEP_ALIVE {
            return Ok(());
        }
        let result = self.exchange(target, &session);
        if !result.as_ref().is_ok_and(|r| r.first() == Some(&0x50)) {
            self.session = None;
        }
        match result {
            Err(Error::Io(e)) => Err(Error::Io(e)),
            // As on CAN, a failed keep-alive doesn't stop the request.
            _ => Ok(()),
        }
    }

    /// Sends `payload` to `target` and waits for the ECU's reply, through
    /// "response pending" notices.
    fn exchange(&mut self, target: u16, payload: &[u8]) -> Result<Vec<u8>, Error> {
        let &[service, ..] = payload else {
            return Err(Error::Invalid("no request bytes".into()));
        };
        let addresses = [TESTER.to_be_bytes(), target.to_be_bytes()].concat();
        self.send(DIAGNOSTIC_MESSAGE, &[&addresses, payload].concat())?;
        // What the gateway's and the ECU's messages start with: from, to.
        let answering = [target.to_be_bytes(), TESTER.to_be_bytes()].concat();
        self.last_request = Instant::now();
        let mut deadline = Instant::now() + self.control_timeout;
        let mut acknowledged = false;
        loop {
            let Some((_, kind, message)) = self.receive(deadline)? else {
                return Err(if acknowledged {
                    Error::Adapter("NO DATA".into())
                } else {
                    Error::Invalid("the car's gateway didn't answer".into())
                });
            };
            if !matches!(kind, DIAGNOSTIC_MESSAGE | DIAGNOSTIC_ACK | DIAGNOSTIC_NACK)
                || message.get(..4) != Some(answering.as_slice())
            {
                continue;
            }
            let data = &message[4..];
            match kind {
                DIAGNOSTIC_ACK => {
                    acknowledged = true;
                    deadline = Instant::now() + self.reply_timeout;
                    // Tester presents that ask for no reply (3E 80) get none.
                    if payload == [0x3E, 0x80] {
                        return Ok(Vec::new());
                    }
                }
                DIAGNOSTIC_NACK => {
                    let code = data.first().copied().unwrap_or_default();
                    return Err(Error::Invalid(format!(
                        "the car's gateway refused the request: {}",
                        nack(code)
                    )));
                }
                _ if NegativeResponse::parse(data)
                    .is_some_and(|n| n.service == service && n.is_pending()) =>
                {
                    deadline = Instant::now() + PENDING_TIMEOUT;
                }
                _ if crate::elm::answers(payload, data) => return Ok(data.to_vec()),
                _ => continue,
            }
        }
    }

    fn send(&mut self, kind: u16, payload: &[u8]) -> io::Result<()> {
        let bytes = message(self.version, kind, payload);
        match &mut self.stream {
            Channel::Plain(s) => s.write_all(&bytes),
            Channel::Secure(s) => {
                s.write_all(&bytes)?;
                s.flush()
            }
        }
    }

    /// The next message by `deadline`, as (version, type, payload), answering
    /// the gateway's alive checks on the way. `None` if none came.
    fn receive(&mut self, deadline: Instant) -> Result<Option<(u8, u16, Vec<u8>)>, Error> {
        loop {
            let mut start = [0; 8];
            if !self.read_exact(&mut start, deadline, true)? {
                return Ok(None);
            }
            let (version, kind, length) = header(&start)?;
            let mut payload = vec![0; length];
            self.read_exact(&mut payload, deadline, false)?;
            if kind == ALIVE_CHECK_REQUEST {
                self.send(ALIVE_CHECK, &TESTER.to_be_bytes())?;
                continue;
            }
            return Ok(Some((version, kind, payload)));
        }
    }

    /// Fills `buf` by `deadline`. False if nothing came and `may_time_out`;
    /// running out of time with part of a message loses track of the stream.
    fn read_exact(
        &mut self,
        buf: &mut [u8],
        deadline: Instant,
        may_time_out: bool,
    ) -> Result<bool, Error> {
        let mut filled = 0;
        while filled < buf.len() {
            let left = deadline.saturating_duration_since(Instant::now());
            let read = if left.is_zero() {
                Err(ErrorKind::TimedOut.into())
            } else {
                match &mut self.stream {
                    Channel::Plain(s) => {
                        s.set_read_timeout(Some(left))?;
                        s.read(&mut buf[filled..])
                    }
                    Channel::Secure(s) => {
                        s.get_ref().set_read_timeout(Some(left))?;
                        s.read(&mut buf[filled..])
                    }
                }
            };
            match read {
                Ok(0) => return Err(Error::Io(ErrorKind::UnexpectedEof.into())),
                Ok(read) => filled += read,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if is_timeout(&e) && filled == 0 && may_time_out => return Ok(false),
                Err(e) => return Err(Error::Io(e)),
            }
        }
        Ok(true)
    }
}

impl Adapter for Doip {
    fn connect_can(
        &mut self,
        address: &str,
        _: &str,
        _: &str,
        _: Option<CanBitRate>,
    ) -> Result<(), Error> {
        self.reach(address, CAN_ECUS)
    }

    fn connect_kline(&mut self, _: &str, _: KLineInit) -> Result<(), Error> {
        Err(Error::Invalid("K-line ECUs need an OBD adapter".into()))
    }

    fn connect_doip(&mut self, address: &str) -> Result<(), Error> {
        self.reach(address, 0)
    }

    fn doip_gateway(&self) -> Option<u16> {
        Some(self.gateway())
    }

    fn start_session(&mut self, request: &[u8]) -> Result<Vec<u8>, Error> {
        self.session = None;
        let reply = self.request(request)?;
        if request.first() == Some(&0x10) && reply.first() == Some(&0x50) {
            self.session = Some(request.to_vec());
        }
        Ok(reply)
    }

    fn request(&mut self, payload: &[u8]) -> Result<Vec<u8>, Error> {
        let target = self.target.ok_or(Error::NotConnected)?;
        let outcome = self
            .keep_session_alive(target)
            .and_then(|()| self.exchange(target, payload));
        if let Some(log) = &mut self.log {
            log.request(&format!("{target:04X}"), payload, &outcome);
        }
        outcome
    }

    fn sniff(
        &mut self,
        _: &str,
        _: CanBitRate,
        _: &mut dyn FnMut(Option<&[u8]>) -> ControlFlow<()>,
    ) -> Result<(), Error> {
        Err(Error::Invalid(
            "listening to the bus needs an OBD adapter".into(),
        ))
    }
}

/// Why a gateway wasn't ready for diagnostics.
enum Activation {
    /// It wants this protocol version.
    Version(u8),
    Refused(String),
    Error(Error),
}

impl Activation {
    fn into_error(self) -> Error {
        match self {
            Self::Version(version) => {
                Error::Invalid(format!("the car wants DoIP version {version}"))
            }
            Self::Refused(why) => Error::Invalid(format!("the car refused diagnostics: {why}")),
            Self::Error(e) => e,
        }
    }
}

impl From<Error> for Activation {
    fn from(e: Error) -> Self {
        Self::Error(e)
    }
}

impl From<io::Error> for Activation {
    fn from(e: io::Error) -> Self {
        Self::Error(Error::Io(e))
    }
}

/// `address` ("<ip>" or "<ip>:<port>") as a socket address, port 13400 unless
/// given.
fn socket_address(address: &str) -> Result<SocketAddr, Error> {
    let address = address.trim();
    let with_port = if address.contains(':') {
        address.to_owned()
    } else {
        format!("{address}:{PORT}")
    };
    with_port
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| Error::Invalid(format!("{address:?} isn't an address")))
}

/// A message: header, then payload.
fn message(version: u8, kind: u16, payload: &[u8]) -> Vec<u8> {
    let length = u32::try_from(payload.len()).expect("requests are short");
    [
        &[version, !version][..],
        &kind.to_be_bytes(),
        &length.to_be_bytes(),
        payload,
    ]
    .concat()
}

/// A header's protocol version, payload type and payload length.
fn header(bytes: &[u8; 8]) -> Result<(u8, u16, usize), Error> {
    let [version, inverse, kind @ .., l0, l1, l2, l3] = *bytes;
    let length = u32::from_be_bytes([l0, l1, l2, l3]) as usize;
    if inverse != !version || length > MAX_PAYLOAD {
        return Err(garbled());
    }
    Ok((version, u16::from_be_bytes(kind), length))
}

/// The car sent something that isn't DoIP: the connection can't be trusted, so
/// it is made again.
fn garbled() -> Error {
    Error::Io(io::Error::new(ErrorKind::InvalidData, "not a DoIP message"))
}

fn is_timeout(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

/// A routing activation refusal's meaning (ISO 13400-2, table 25).
fn refusal(code: u8) -> String {
    match code {
        0x00 => "unknown tester".into(),
        0x01 => "no connection free".into(),
        0x02 | 0x03 => "another tester is connected".into(),
        0x04 => "authentication needed".into(),
        0x05 | 0x11 => "confirmation needed in the car".into(),
        0x06 => "unsupported activation".into(),
        0x07 => "secure connection needed".into(),
        _ => format!("code {code:02X}"),
    }
}

/// A diagnostic message refusal's meaning (ISO 13400-2, table 30).
fn nack(code: u8) -> String {
    match code {
        0x02 => "unknown tester".into(),
        0x03 => "no such ECU".into(),
        0x04 => "request too long".into(),
        0x05 => "out of memory".into(),
        0x06 => "ECU unreachable".into(),
        0x07 => "unknown network".into(),
        0x08 => "transport error".into(),
        _ => format!("code {code:02X}"),
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};

    use super::*;

    /// The car's side of one connection: reads what diagally sends, says what
    /// the test wants.
    struct Car(TcpStream);

    impl Car {
        fn expect(&mut self, kind: u16, payload: &[u8]) {
            let mut start = [0; 8];
            self.0.read_exact(&mut start).unwrap();
            let (version, got, length) = header(&start).unwrap();
            let mut body = vec![0; length];
            self.0.read_exact(&mut body).unwrap();
            assert_eq!((version, got, body.as_slice()), (VERSION, kind, payload));
        }

        fn say(&mut self, kind: u16, payload: &[u8]) {
            self.0.write_all(&message(VERSION, kind, payload)).unwrap();
        }

        fn activates(&mut self) {
            self.expect(ROUTING_ACTIVATION_REQUEST, &[0x0E, 0x00, 0, 0, 0, 0, 0]);
            self.say(
                ROUTING_ACTIVATION,
                &[0x0E, 0x00, 0x00, 0xD4, 0x10, 0, 0, 0, 0],
            );
        }

        /// Expects `request` for ECU `ecu`, and acknowledges it.
        fn takes(&mut self, ecu: u16, request: &[u8]) {
            let [high, low] = ecu.to_be_bytes();
            self.expect(
                DIAGNOSTIC_MESSAGE,
                &[&[0x0E, 0x00, high, low], request].concat(),
            );
            self.say(DIAGNOSTIC_ACK, &[high, low, 0x0E, 0x00, 0x00]);
        }

        /// Waits until diagally closes the connection.
        fn waits(&mut self) {
            let _ = self.0.read(&mut [0; 1]);
        }

        fn replies(&mut self, ecu: u16, reply: &[u8]) {
            let [high, low] = ecu.to_be_bytes();
            self.say(
                DIAGNOSTIC_MESSAGE,
                &[&[high, low, 0x0E, 0x00], reply].concat(),
            );
        }
    }

    /// A gateway on this machine, playing `script` with each connection in turn.
    fn gateway(scripts: Vec<fn(Car)>) -> (String, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let car = thread::spawn(move || {
            for script in scripts {
                script(Car(listener.accept().unwrap().0));
            }
        });
        (address, car)
    }

    #[test]
    fn reads_vin_from_the_gateway_on_the_open_connection() {
        let (address, car) = gateway(vec![|mut car| {
            car.activates();
            car.takes(0x00D4, &[0x22, 0xF1, 0x90]);
            car.replies(0x00D4, b"\x62\xf1\x90ZZZTEST0000000001");
        }]);
        let adapter: Box<dyn Adapter> = Box::new(Doip::connect(&address).unwrap());
        let mut session = crate::session::Session::new(adapter);
        let identification = session
            .vehicle_information(Instant::now() + crate::identification::READ_BUDGET)
            .unwrap();
        assert_eq!(
            identification.gateway_vin.as_deref(),
            Some("ZZZTEST0000000001")
        );
        car.join().unwrap();
    }

    #[test]
    fn reaches_can_ecus_through_the_gateway() {
        let (address, car) = gateway(vec![|mut car| {
            car.activates();
            car.takes(0x1026, &[0x22, 0xF1, 0x90]);
            // An alive check in between, then a late reply to an earlier request.
            car.say(ALIVE_CHECK_REQUEST, &[]);
            car.expect(ALIVE_CHECK, &[0x0E, 0x00]);
            car.replies(0x1026, &[0x61, 0x80]);
            car.replies(0x1026, &[0x62, 0xf1, 0x91, 0xaa]);
            car.replies(0x1026, &[0x7F, 0x22, 0x78]);
            car.replies(0x1026, &[0x62, 0xF1, 0x90, 0x41]);
        }]);
        let mut doip = Doip::connect(&address).unwrap();
        assert_eq!(doip.gateway(), 0x00D4);
        doip.connect_can("26", "745", "765", None).unwrap();
        assert_eq!(
            doip.request(&[0x22, 0xF1, 0x90]).unwrap(),
            [0x62, 0xF1, 0x90, 0x41]
        );
        car.join().unwrap();
    }

    #[test]
    fn session_accepts_gateway_ack_for_suppressed_tester_present() {
        use crate::{db::EcuFile, session::Session};
        let (address, car) = gateway(vec![|mut car| {
            car.activates();
            car.takes(0x1026, &[0x10, 0xc0]);
            car.replies(0x1026, &[0x50, 0xc0]);
            car.takes(0x1026, &[0x3e, 0x80]);
        }]);
        let file=EcuFile::from_json(br#"{"ecuname":"Example","obd":{"protocol":"CAN","send_id":"745","recv_id":"765","funcaddr":"26"},"requests":[{"name":"Tester Present","sentbytes":"3E80"}],"devices":[],"data":{}}"#).unwrap();
        let mut session = Session::new(Doip::connect(&address).unwrap());
        session.open(file).unwrap();
        session.tester_present().unwrap();
        car.join().unwrap();
    }

    #[test]
    fn reaches_ethernet_ecus_at_their_address() {
        let (address, car) = gateway(vec![|mut car| {
            car.activates();
            car.takes(0x0520, &[0x10, 0x03]);
            car.replies(0x0520, &[0x50, 0x03]);
            car.takes(0x0520, &[0x3E, 0x80]);
            car.takes(0x0520, &[0x22, 0xF1, 0x8A]);
            car.replies(0x0520, &[0x7F, 0x22, 0x31]);
        }]);
        let mut doip = Doip::connect(&address).unwrap();
        doip.connect_doip("520").unwrap();
        assert_eq!(doip.start_session(&[0x10, 0x03]).unwrap(), [0x50, 0x03]);
        assert!(doip.request(&[0x3E, 0x80]).unwrap().is_empty());
        assert_eq!(
            doip.request(&[0x22, 0xF1, 0x8A]).unwrap(),
            [0x7F, 0x22, 0x31]
        );
        car.join().unwrap();
    }

    #[test]
    fn says_why_requests_fail() {
        let (address, car) = gateway(vec![|mut car| {
            car.activates();
            car.expect(DIAGNOSTIC_MESSAGE, &[0x0E, 0x00, 0x10, 0x99, 0x10, 0x03]);
            car.say(DIAGNOSTIC_NACK, &[0x10, 0x99, 0x0E, 0x00, 0x03]);
            car.takes(0x1026, &[0x10, 0x03]);
            car.waits();
        }]);
        let mut doip = Doip::connect(&address).unwrap();
        doip.reply_timeout = Duration::from_millis(50);
        doip.connect_can("99", "", "", None).unwrap();
        let refused = doip.request(&[0x10, 0x03]).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "the car's gateway refused the request: no such ECU"
        );
        doip.connect_can("26", "", "", None).unwrap();
        assert!(matches!(doip.request(&[0x10, 0x03]), Err(Error::Adapter(m)) if m == "NO DATA"));
        assert!(matches!(
            doip.connect_kline("7A", KLineInit::Slow),
            Err(Error::Invalid(_))
        ));
        drop(doip);
        car.join().unwrap();
    }

    #[test]
    fn says_why_the_car_refused() {
        let (address, car) = gateway(vec![|mut car| {
            car.expect(ROUTING_ACTIVATION_REQUEST, &[0x0E, 0x00, 0, 0, 0, 0, 0]);
            car.say(
                ROUTING_ACTIVATION,
                &[0x0E, 0x00, 0x00, 0xD4, 0x04, 0, 0, 0, 0],
            );
        }]);
        let refused = Doip::connect(&address).err().unwrap();
        assert_eq!(
            refused.to_string(),
            "the car refused diagnostics: authentication needed"
        );
        car.join().unwrap();
    }

    #[test]
    fn speaks_the_gateways_version() {
        let (address, car) = gateway(vec![
            |mut car| {
                car.expect(ROUTING_ACTIVATION_REQUEST, &[0x0E, 0x00, 0, 0, 0, 0, 0]);
                car.0
                    .write_all(&message(0x03, GENERIC_NACK, &[0x00]))
                    .unwrap();
            },
            |mut car| {
                let mut request = [0; 15];
                car.0.read_exact(&mut request).unwrap();
                assert_eq!(
                    request,
                    *message(
                        0x03,
                        ROUTING_ACTIVATION_REQUEST,
                        &[0x0E, 0x00, 0, 0, 0, 0, 0]
                    )
                );
                let reply = [0x0E, 0x00, 0x00, 0xD4, 0x10, 0, 0, 0, 0];
                car.0
                    .write_all(&message(0x03, ROUTING_ACTIVATION, &reply))
                    .unwrap();
            },
        ]);
        assert_eq!(Doip::connect(&address).unwrap().version, 0x03);
        car.join().unwrap();
    }

    #[test]
    fn secure_connections_never_send_activation_to_a_plain_gateway() {
        let (addr, peer) = gateway(vec![|mut car| {
            car.0
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut first = [0; 1];
            car.0.read_exact(&mut first).unwrap();
            assert_eq!(first, [0x16]);
        }]);
        assert!(Doip::open(&addr, None, true).is_err());
        peer.join().unwrap();
    }

    #[test]
    fn reports_gateway_capacity_and_power_even_out_of_order() {
        let peer = UdpSocket::bind("127.0.0.1:0").unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let address = peer.local_addr().unwrap().to_string();
        let task = std::thread::spawn(move || {
            let mut buf = [0; 64];
            for kind in [0x4001, 0x4003] {
                let (n, addr) = peer.recv_from(&mut buf).unwrap();
                assert_eq!(&buf[..n], message(VERSION, kind, &[]));
                if kind == 0x4003 {
                    for (k, p) in [
                        (0x4002, &[1, 2][..]),
                        (0x4004, &[1]),
                        (0x4002, &[0, 4, 2, 0, 0, 1, 0]),
                    ] {
                        peer.send_to(&message(VERSION, k, p), addr).unwrap();
                    }
                }
            }
        });
        let found = status(&address, Duration::from_secs(1)).unwrap();
        task.join().unwrap();
        assert_eq!(found.sockets, Some((2, 4)));
        assert_eq!(found.power, Some(1));
        assert_eq!(found.max_bytes, Some(256));
    }

    #[test]
    fn finds_cars() {
        let car = UdpSocket::bind("127.0.0.1:0").unwrap();
        let address = car.local_addr().unwrap();
        let answering = thread::spawn(move || {
            let mut request = [0; 64];
            let (read, from) = car.recv_from(&mut request).unwrap();
            assert_eq!(
                &request[..read],
                message(ANY_VERSION, VEHICLE_IDENTIFICATION_REQUEST, &[])
            );
            let mut identity = b"TESTVIN0000000001".to_vec();
            identity.extend([0x00, 0xD4]);
            identity.extend([0; 13]);
            car.send_to(&message(VERSION, VEHICLE_IDENTIFICATION, &identity), from)
                .unwrap();
        });
        let found = discover_at(&[address], Duration::from_millis(300)).unwrap();
        answering.join().unwrap();
        assert_eq!(
            found,
            [Vehicle {
                ip: address.ip(),
                vin: "TESTVIN0000000001".into(),
                gateway: 0x00D4
            }]
        );
    }

    #[test]
    fn reads_headers() {
        let sent = message(VERSION, DIAGNOSTIC_MESSAGE, &[1, 2, 3]);
        assert_eq!(sent[..8], [0x02, 0xFD, 0x80, 0x01, 0, 0, 0, 3]);
        assert_eq!(
            header(sent[..8].try_into().unwrap()).unwrap(),
            (VERSION, DIAGNOSTIC_MESSAGE, 3)
        );
        assert!(header(&[0x02, 0x02, 0x80, 0x01, 0, 0, 0, 3]).is_err());
        assert!(header(&[0x02, 0xFD, 0x80, 0x01, 0xFF, 0, 0, 0]).is_err());
        let answers = |reply: &[u8]| crate::elm::answers(&[0x22, 0xf1, 0x90], reply);
        assert!(answers(&[0x62, 0xf1, 0x90]) && answers(&[0x7f, 0x22, 0x31]));
        assert!(!answers(&[0x61]) && !answers(&[]));
    }
}
