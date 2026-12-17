//! OBD-II, the emissions diagnostics every recent car answers whatever its make,
//! of ISO 15031-5 (SAE J1979) over CAN as ISO 15765-4 sets it up: service 01's
//! current data, which dashboards show and the app's history adds up, and the
//! emissions ECUs' fault codes and readiness.
//!
//! Some engines answer service 01 for PID 00 alone and serve the rest through
//! UDS (ISO 14229), as SAE J1979-2 and ISO 27145 map it: those are read that way.

use std::collections::BTreeMap;
use std::iter;

use serde::Serialize;

use crate::elm::{self, CanBitRate};
use crate::hex;
use crate::session::Adapter;

/// Service 01: current data.
const CURRENT_DATA: u8 = 0x01;
/// PID 01: the fault lamp, and the readiness monitors.
pub(crate) const MONITOR_STATUS: u8 = 0x01;
/// Services 03, 07 and 0A: the stored, pending and permanent fault codes.
pub(crate) const STORED: u8 = 0x03;
pub(crate) const PENDING: u8 = 0x07;
pub(crate) const PERMANENT: u8 = 0x0A;
/// Service 04: clears the fault codes, which sets the monitors back to not ready.
pub const CLEAR: u8 = 0x04;
/// What a positive reply's first byte adds to the service.
pub(crate) const REPLY: u8 = 0x40;
/// ISO 15031-5 allows up to 6 PIDs a request: with the service, one CAN frame.
const PIDS_PER_REQUEST: usize = 6;

/// UDS's read by data identifier, through which PID xx is identifier F4xx.
const READ_DATA: u8 = 0x22;
const PID_IDENTIFIER: u8 = 0xF4;
/// 3 identifiers keep a UDS request in one CAN frame, which some adapters need.
const UDS_PIDS_PER_REQUEST: usize = 3;
/// UDS's fault list by status: those confirmed (stored) or pending.
const READ_FAULTS: [u8; 3] = [0x19, 0x02, 0x0C];
/// UDS's clear, of the emissions-related faults (group FFFF33).
const CLEAR_EMISSIONS: [u8; 4] = [0x14, 0xFF, 0xFF, 0x33];

/// ISO 15765-4's buses in the order an ELM327 searches them, with where
/// emissions ECUs answer on each, the engine first.
const BUSES: [(CanBitRate, &[Ecu]); 4] = [
    (CanBitRate::Kbps500, &ELEVEN_BIT),
    (CanBitRate::Kbps500, &TWENTY_NINE_BIT),
    (CanBitRate::Kbps250, &ELEVEN_BIT),
    (CanBitRate::Kbps250, &TWENTY_NINE_BIT),
];
/// With 11-bit IDs, emissions ECUs are asked on 7E0 to 7E7 and answer 8 above.
const ELEVEN_BIT: [Ecu; 8] = [
    ecu("7E0", "7E8"),
    ecu("7E1", "7E9"),
    ecu("7E2", "7EA"),
    ecu("7E3", "7EB"),
    ecu("7E4", "7EC"),
    ecu("7E5", "7ED"),
    ecu("7E6", "7EE"),
    ecu("7E7", "7EF"),
];
/// With 29-bit IDs an ECU's address is its own: the engine's is usually 10, the
/// gearbox's 18.
// shortcut: other 29-bit addresses go unasked; a request to all (18DB33F1)
// would find them, once the adapter can take several replies.
const TWENTY_NINE_BIT: [Ecu; 2] = [ecu("18DA10F1", "18DAF110"), ecu("18DA18F1", "18DAF118")];

/// An emissions ECU: the IDs it is asked and answers on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ecu {
    pub request_id: &'static str,
    response_id: &'static str,
}

const fn ecu(request_id: &'static str, response_id: &'static str) -> Ecu {
    Ecu {
        request_id,
        response_id,
    }
}

/// The fuel the engine runs on: a code (1 petrol, 4 diesel…), not a measure,
/// so no gauge shows it.
pub const FUEL_TYPE: u8 = 0x51;

/// A value of service 01, linear in its data bytes read as one big-endian number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pid {
    pub id: u8,
    pub unit: &'static str,
    /// Data bytes in a reply.
    len: usize,
    scale: f64,
    offset: f64,
    /// The range a gauge shows.
    pub min: f64,
    pub max: f64,
}

const fn pid(
    id: u8,
    unit: &'static str,
    len: usize,
    scale: f64,
    offset: f64,
    range: (f64, f64),
) -> Pid {
    Pid {
        id,
        unit,
        len,
        scale,
        offset,
        min: range.0,
        max: range.1,
    }
}

/// The values diagally reads, with ISO 15031-5's formulas. Another is one more row.
pub const PIDS: [Pid; 17] = [
    // Calculated engine load.
    pid(0x04, "%", 1, 100.0 / 255.0, 0.0, (0.0, 100.0)),
    // Coolant temperature.
    pid(0x05, "°C", 1, 1.0, -40.0, (-40.0, 130.0)),
    // Short and long term fuel trims, bank 1.
    pid(0x06, "%", 1, 100.0 / 128.0, -100.0, (-25.0, 25.0)),
    pid(0x07, "%", 1, 100.0 / 128.0, -100.0, (-25.0, 25.0)),
    // Intake manifold pressure.
    pid(0x0B, "kPa", 1, 1.0, 0.0, (0.0, 255.0)),
    // Engine speed.
    pid(0x0C, "rpm", 2, 0.25, 0.0, (0.0, 7000.0)),
    // Vehicle speed.
    pid(0x0D, "km/h", 1, 1.0, 0.0, (0.0, 220.0)),
    // Intake air temperature.
    pid(0x0F, "°C", 1, 1.0, -40.0, (-40.0, 80.0)),
    // Mass air flow.
    pid(0x10, "g/s", 2, 0.01, 0.0, (0.0, 200.0)),
    // Throttle position.
    pid(0x11, "%", 1, 100.0 / 255.0, 0.0, (0.0, 100.0)),
    // Fuel level.
    pid(0x2F, "%", 1, 100.0 / 255.0, 0.0, (0.0, 100.0)),
    // Barometric pressure.
    pid(0x33, "kPa", 1, 1.0, 0.0, (70.0, 110.0)),
    // Control module voltage: the battery's, as the engine ECU sees it.
    pid(0x42, "V", 2, 0.001, 0.0, (8.0, 16.0)),
    // Ambient air temperature.
    pid(0x46, "°C", 1, 1.0, -40.0, (-40.0, 50.0)),
    pid(FUEL_TYPE, "", 1, 1.0, 0.0, (0.0, 255.0)),
    // Engine oil temperature.
    pid(0x5C, "°C", 1, 1.0, -40.0, (-40.0, 150.0)),
    // Engine fuel rate.
    pid(0x5E, "L/h", 2, 0.05, 0.0, (0.0, 30.0)),
];

impl Pid {
    pub fn decode(&self, data: &[u8]) -> f64 {
        let raw = data.iter().fold(0u64, |n, &byte| n << 8 | u64::from(byte));
        raw as f64 * self.scale + self.offset
    }

    /// The data bytes for `value`, within what they can hold: the simulator's replies.
    pub(crate) fn encode(&self, value: f64) -> Vec<u8> {
        let most = (1u64 << (8 * self.len)) - 1;
        let raw = ((value - self.offset) / self.scale)
            .round()
            .clamp(0.0, most as f64) as u64;
        raw.to_be_bytes()[8 - self.len..].to_vec()
    }
}

pub fn find(id: u8) -> Option<&'static Pid> {
    PIDS.iter().find(|pid| pid.id == id)
}

/// The bus the engine ECU answered on, and the PIDs it supports.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    rate: CanBitRate,
    /// Where emissions ECUs answer on this bus, the engine first.
    ecus: &'static [Ecu],
    /// The engine serves OBD through UDS: see the module's doc.
    uds: bool,
    pub supported: Vec<u8>,
}

/// Finds the bus the engine ECU answers OBD requests on, trying each in turn,
/// or only those at the speed `fixed`, and asks it which values it supports.
pub fn connect<A: Adapter + ?Sized>(
    adapter: &mut A,
    fixed: Option<CanBitRate>,
) -> Result<Link, elm::Error> {
    for (rate, ecus) in BUSES {
        if fixed.is_some_and(|fixed| fixed != rate) {
            continue;
        }
        reach(adapter, rate, ecus[0])?;
        // UDS first: an engine that has it may answer 01 00 and no more.
        for uds in [true, false] {
            match supported(adapter, uds) {
                Ok(supported) => {
                    return Ok(Link {
                        rate,
                        ecus,
                        uds,
                        supported,
                    });
                }
                Err(e) if e.requires_reconnect() => return Err(e),
                Err(_) => {}
            }
        }
    }
    Err(elm::Error::Invalid(
        "no answer to OBD requests: is the ignition on?".into(),
    ))
}

/// The PIDs the connected ECU supports. Each 01 xx (xx = 00, 20, 40…) answers
/// with a bitmap of the next 32, whose last says whether the next block exists.
fn supported<A: Adapter + ?Sized>(adapter: &mut A, uds: bool) -> Result<Vec<u8>, elm::Error> {
    let mut supported = Vec::new();
    for block in (0..=0xE0u8).step_by(0x20) {
        let bits = match support_bitmap(adapter, uds, block) {
            Ok(bits) => bits,
            Err(e) if e.requires_reconnect() => return Err(e),
            // Some engines flag a next block, then leave it unanswered: keep what they said.
            Err(_) if block > 0 => break,
            Err(e) => return Err(e),
        };
        supported.extend(
            (1..=32u8)
                .filter(|i| bits & (1 << (32 - i)) != 0)
                .filter_map(|i| block.checked_add(i)),
        );
        if bits & 1 == 0 {
            break;
        }
    }
    Ok(supported)
}

/// Which of the 32 PIDs after `block` the ECU supports, a bit each.
fn support_bitmap<A: Adapter + ?Sized>(
    adapter: &mut A,
    uds: bool,
    block: u8,
) -> Result<u32, elm::Error> {
    match ask(adapter, uds, block)?[..] {
        [a, b, c, d] => Ok(u32::from_be_bytes([a, b, c, d])),
        ref other => Err(unexpected(other)),
    }
}

/// What the connected ECU answers for `pid`, without the echo of the request.
fn ask<A: Adapter + ?Sized>(adapter: &mut A, uds: bool, pid: u8) -> Result<Vec<u8>, elm::Error> {
    let request = pid_request(uds, &[pid]);
    let reply = adapter.request(&request)?;
    let echo: Vec<u8> = iter::once(request[0] + REPLY)
        .chain(request[1..].iter().copied())
        .collect();
    match reply.strip_prefix(&echo[..]) {
        Some(data) => Ok(data.to_vec()),
        None => Err(unexpected(&reply)),
    }
}

/// Service 01 for `pids`, or UDS's read of their identifiers.
fn pid_request(uds: bool, pids: &[u8]) -> Vec<u8> {
    if uds {
        iter::once(READ_DATA)
            .chain(pids.iter().flat_map(|&pid| [PID_IDENTIFIER, pid]))
            .collect()
    } else {
        [&[CURRENT_DATA], pids].concat()
    }
}

/// Connects to `ecu` on a bus at `rate`, as the adapter may have talked to
/// another ECU since.
fn reach<A: Adapter + ?Sized>(
    adapter: &mut A,
    rate: CanBitRate,
    ecu: Ecu,
) -> Result<(), elm::Error> {
    adapter.connect_can(ecu.request_id, ecu.request_id, ecu.response_id, Some(rate))
}

/// Reads those of `pids` that the ECU supports, several to a request.
pub fn read<A: Adapter + ?Sized>(
    adapter: &mut A,
    link: &Link,
    pids: &[u8],
) -> Result<BTreeMap<u8, f64>, elm::Error> {
    reach(adapter, link.rate, link.ecus[0])?;
    let mut wanted: Vec<u8> = pids
        .iter()
        .copied()
        .filter(|id| link.supported.contains(id) && find(*id).is_some())
        .collect();
    wanted.sort_unstable();
    wanted.dedup();
    let per_request = if link.uds {
        UDS_PIDS_PER_REQUEST
    } else {
        PIDS_PER_REQUEST
    };
    let mut values = BTreeMap::new();
    for chunk in wanted.chunks(per_request) {
        let reply = adapter.request(&pid_request(link.uds, chunk))?;
        values.extend(parse(&reply, link.uds)?);
    }
    Ok(values)
}

/// The values in a reply to [`pid_request`]: 41 (or 62), then each PID (after
/// F4) followed by its data.
fn parse(reply: &[u8], uds: bool) -> Result<BTreeMap<u8, f64>, elm::Error> {
    let (answer, before_id): (u8, &[u8]) = if uds {
        (READ_DATA + REPLY, &[PID_IDENTIFIER])
    } else {
        (CURRENT_DATA + REPLY, &[])
    };
    let Some(mut rest) = reply.strip_prefix(&[answer]) else {
        return Err(unexpected(reply));
    };
    let mut values = BTreeMap::new();
    while !rest.is_empty() {
        let (&id, data) = rest
            .strip_prefix(before_id)
            .and_then(<[u8]>::split_first)
            .ok_or_else(|| unexpected(reply))?;
        let pid = find(id)
            .filter(|pid| data.len() >= pid.len)
            .ok_or_else(|| unexpected(reply))?;
        values.insert(id, pid.decode(&data[..pid.len]));
        rest = &data[pid.len..];
    }
    Ok(values)
}

/// The emissions ECUs' fault codes, and whether the engine's monitors have run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Faults {
    /// The engine's fault lamp ("check engine") is on.
    pub lamp: bool,
    /// By ECU, in the order they were asked.
    pub codes: Vec<Code>,
    /// The monitors the engine has, in ISO 15031-5's order.
    pub monitors: Vec<Monitor>,
}

/// A fault code an ECU reports, and how.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Code {
    /// As written, e.g. "P0420".
    pub code: String,
    /// The ECU reporting it, by the ID it is asked on: "7E0" is the engine.
    pub ecu: &'static str,
    /// Confirmed, and kept until cleared.
    pub stored: bool,
    /// Seen once: the next drive may confirm it.
    pub pending: bool,
    /// Kept until its test passes, whatever clears the others. Only some
    /// markets require ECUs to keep these.
    pub permanent: bool,
}

/// An emissions self-test, e.g. "catalyst". Ready once it has run since the
/// faults were last cleared, as an emissions inspection wants.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Monitor {
    pub name: &'static str,
    pub ready: bool,
}

/// The monitors that run all the time, in bits 0 to 2 of PID 01's byte B.
const CONTINUOUS: [&str; 3] = ["misfire", "fuelSystem", "components"];
/// The others, in bits 0 to 7 of bytes C and D, for a spark or compression
/// ignition engine. Unnamed bits are reserved.
const SPARK: [&str; 8] = [
    "catalyst",
    "heatedCatalyst",
    "evaporativeSystem",
    "secondaryAir",
    "acRefrigerant",
    "oxygenSensor",
    "oxygenSensorHeater",
    "egr",
];
const COMPRESSION: [&str; 8] = [
    "nmhcCatalyst",
    "noxAftertreatment",
    "",
    "boostPressure",
    "",
    "exhaustGasSensor",
    "particulateFilter",
    "egr",
];

/// The emissions ECUs answering on the engine's bus, the engine first: those
/// of the others that answer 01 00. Asking where none is costs the adapter's
/// wait for a reply, so the answer is worth keeping.
pub fn ecus<A: Adapter + ?Sized>(adapter: &mut A, link: &Link) -> Result<Vec<Ecu>, elm::Error> {
    let mut answering = vec![link.ecus[0]];
    for &ecu in &link.ecus[1..] {
        reach(adapter, link.rate, ecu)?;
        match ask(adapter, link.uds, 0x00) {
            Ok(_) => answering.push(ecu),
            Err(e) if e.requires_reconnect() => return Err(e),
            Err(_) => {}
        }
    }
    Ok(answering)
}

/// Reads the fault codes of `ecus` (from [`ecus`]), and the engine's fault lamp
/// and monitors.
pub fn faults<A: Adapter + ?Sized>(
    adapter: &mut A,
    link: &Link,
    ecus: &[Ecu],
) -> Result<Faults, elm::Error> {
    reach(adapter, link.rate, link.ecus[0])?;
    let status = ask(adapter, link.uds, MONITOR_STATUS)?;
    let [a, b, c, d] = status[..] else {
        return Err(unexpected(&status));
    };
    let mut found: Vec<Code> = Vec::new();
    for &ecu in ecus {
        reach(adapter, link.rate, ecu)?;
        let listed = if link.uds {
            uds_codes(adapter)?
        } else {
            obd_codes(adapter)?
        };
        for (code, service) in listed {
            let at = match found
                .iter()
                .position(|c| c.ecu == ecu.request_id && c.code == code)
            {
                Some(at) => at,
                None => {
                    found.push(Code {
                        code,
                        ecu: ecu.request_id,
                        stored: false,
                        pending: false,
                        permanent: false,
                    });
                    found.len() - 1
                }
            };
            let kind = &mut found[at];
            match service {
                STORED => kind.stored = true,
                PENDING => kind.pending = true,
                _ => kind.permanent = true,
            }
        }
    }
    Ok(Faults {
        lamp: a & 0x80 != 0,
        codes: found,
        monitors: monitors(b, c, d),
    })
}

/// The monitors PID 01's bytes B, C and D say the engine has: B's bits 0 to 2
/// are the continuous ones it has and bits 4 to 6 those not ready; bit 3 is set
/// for compression ignition. C and D are the same for the others.
fn monitors(b: u8, c: u8, d: u8) -> Vec<Monitor> {
    let others = if b & 0x08 == 0 { SPARK } else { COMPRESSION };
    let continuous = CONTINUOUS.iter().enumerate().map(|(i, name)| {
        let has = b & 1 << i != 0;
        (has, *name, b & 0x10 << i == 0)
    });
    let periodic = others
        .iter()
        .enumerate()
        .map(|(i, name)| (c & 1 << i != 0 && !name.is_empty(), *name, d & 1 << i == 0));
    continuous
        .chain(periodic)
        .filter(|(has, ..)| *has)
        .map(|(_, name, ready)| Monitor { name, ready })
        .collect()
}

/// The connected ECU's stored, pending and permanent codes, each with the
/// service (03, 07 or 0A) that listed it.
fn obd_codes<A: Adapter + ?Sized>(adapter: &mut A) -> Result<Vec<(String, u8)>, elm::Error> {
    let mut listed = Vec::new();
    for service in [STORED, PENDING, PERMANENT] {
        let codes = match codes(adapter, service) {
            // Not kept: refused, or left unanswered.
            Err(e) if service == PERMANENT && !e.requires_reconnect() => continue,
            codes => codes?,
        };
        listed.extend(codes.into_iter().map(|code| (code, service)));
    }
    Ok(listed)
}

/// The connected ECU's codes from UDS's fault list, as stored (03), pending (07)
/// or both. Each fault is the code's two bytes, a failure type, and a status
/// whose bit 3 is confirmed and bit 2 pending.
// shortcut: lists all of the engine's faults, not only those of emissions;
// 19 42 33 would, once an engine is seen answering it.
fn uds_codes<A: Adapter + ?Sized>(adapter: &mut A) -> Result<Vec<(String, u8)>, elm::Error> {
    let reply = adapter.request(&READ_FAULTS)?;
    let [0x59, 0x02, _, ref faults @ ..] = reply[..] else {
        return Err(unexpected(&reply));
    };
    let (faults, []) = faults.as_chunks::<4>() else {
        return Err(unexpected(&reply));
    };
    Ok(faults
        .iter()
        .flat_map(|&[high, low, _, status]| {
            [(0x08, STORED), (0x04, PENDING)]
                .into_iter()
                .filter(move |(bit, _)| status & bit != 0)
                .map(move |(_, service)| (fault_code(high, low), service))
        })
        .collect())
}

/// The fault codes a reply to `service` (03, 07 or 0A) holds: on CAN, their
/// count, then two bytes each.
fn codes<A: Adapter + ?Sized>(adapter: &mut A, service: u8) -> Result<Vec<String>, elm::Error> {
    let reply = adapter.request(&[service])?;
    match reply[..] {
        [answer, count, ref rest @ ..]
            if answer == service + REPLY && rest.len() >= 2 * usize::from(count) =>
        {
            Ok(rest.as_chunks::<2>().0[..count.into()]
                .iter()
                .map(|&[high, low]| fault_code(high, low))
                .collect())
        }
        _ => Err(unexpected(&reply)),
    }
}

/// A fault code as written: the top two bits pick the system (Powertrain,
/// Chassis, Body or network, U), the rest are its digits. 04 20 is P0420.
fn fault_code(high: u8, low: u8) -> String {
    let system = ['P', 'C', 'B', 'U'][usize::from(high >> 6)];
    format!("{system}{}{:X}{low:02X}", high >> 4 & 0x3, high & 0xF)
}

/// Clears the fault codes of `ecus`. The monitors go back to not ready, and
/// the permanent codes stay until their tests pass.
pub fn clear<A: Adapter + ?Sized>(
    adapter: &mut A,
    link: &Link,
    ecus: &[Ecu],
) -> Result<(), elm::Error> {
    let request: &[u8] = if link.uds { &CLEAR_EMISSIONS } else { &[CLEAR] };
    for &ecu in ecus {
        reach(adapter, link.rate, ecu)?;
        match adapter.request(request)?[..] {
            [answer] if answer == request[0] + REPLY => {}
            // Conditions not correct: ECUs clear only with the engine stopped.
            [0x7F, service, 0x22] if service == request[0] => {
                return Err(elm::Error::Invalid(
                    "stop the engine, leaving the ignition on, to clear its codes".into(),
                ));
            }
            ref other => return Err(unexpected(other)),
        }
    }
    Ok(())
}

fn unexpected(reply: &[u8]) -> elm::Error {
    elm::Error::Invalid(format!("unexpected OBD reply {}", hex::upper(reply)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elm::KLineInit;

    type Replies = BTreeMap<&'static str, &'static str>;

    /// ECUs answering on one bus only, each by the ID it is asked on; logs what
    /// they are sent.
    struct Car {
        rate: CanBitRate,
        ecus: BTreeMap<&'static str, Replies>,
        on: Option<(CanBitRate, String)>,
        log: Vec<String>,
    }

    impl Car {
        /// An engine on `bus`.
        fn on(bus: (CanBitRate, &'static str), replies: &[(&'static str, &'static str)]) -> Self {
            Self {
                rate: bus.0,
                ecus: BTreeMap::from([(bus.1, replies.iter().copied().collect())]),
                on: None,
                log: Vec::new(),
            }
        }

        /// Another ECU on the bus, asked on `id`.
        fn with(mut self, id: &'static str, replies: &[(&'static str, &'static str)]) -> Self {
            self.ecus.insert(id, replies.iter().copied().collect());
            self
        }
    }

    impl Adapter for Car {
        fn connect_can(
            &mut self,
            _: &str,
            request_id: &str,
            _: &str,
            rate: Option<CanBitRate>,
        ) -> Result<(), elm::Error> {
            self.log.push(format!("can {request_id} {rate:?}"));
            self.on = rate.map(|rate| (rate, request_id.to_owned()));
            Ok(())
        }

        fn connect_kline(&mut self, _: &str, _: KLineInit) -> Result<(), elm::Error> {
            unreachable!("OBD here is CAN only")
        }

        fn start_session(&mut self, _: &[u8]) -> Result<Vec<u8>, elm::Error> {
            unreachable!("OBD needs no session")
        }

        fn request(&mut self, payload: &[u8]) -> Result<Vec<u8>, elm::Error> {
            let request = hex::upper(payload);
            self.log.push(request.clone());
            let Some((rate, id)) = &self.on else {
                return Err(elm::Error::NotConnected);
            };
            if *rate != self.rate {
                return Err(elm::Error::Adapter("CAN ERROR".into()));
            }
            let reply = self
                .ecus
                .get(id.as_str())
                .and_then(|ecu| ecu.get(request.as_str()));
            match reply {
                Some(&"?") => Err(elm::Error::Configuration("AT SH".into())),
                Some(reply) => Ok(hex::parse(reply).unwrap()),
                None => Err(elm::Error::Adapter("NO DATA".into())),
            }
        }
    }

    const ENGINE: (CanBitRate, &str) = (CanBitRate::Kbps500, "7E0");

    fn link(supported: &[u8]) -> Link {
        Link {
            rate: CanBitRate::Kbps500,
            ecus: &ELEVEN_BIT,
            uds: false,
            supported: supported.to_vec(),
        }
    }

    #[test]
    fn decodes_with_the_standard_formulas() {
        let value = |id, data: &[u8]| find(id).unwrap().decode(data);
        assert_eq!(value(0x0C, &[0x1A, 0xF8]), 1726.0);
        assert_eq!(value(0x05, &[0x7B]), 83.0);
        assert_eq!(value(0x42, &[0x37, 0x6E]), 14.19);
        assert_eq!(value(0x06, &[0x80]), 0.0);
        assert_eq!(value(0x5E, &[0x00, 0x50]), 4.0);
    }

    #[test]
    fn encodes_what_it_decodes() {
        for pid in PIDS {
            let middle = (pid.min + pid.max) / 2.0;
            let back = pid.decode(&pid.encode(middle));
            assert!(
                (back - middle).abs() <= pid.scale,
                "{:02X}: {back} for {middle}",
                pid.id
            );
        }
        assert_eq!(
            find(0x05).unwrap().encode(-100.0),
            [0],
            "clamped to what fits"
        );
    }

    #[test]
    fn reads_the_support_bitmaps_until_the_last_block() {
        let mut car = Car::on(
            ENGINE,
            &[("0100", "4100BE1FA813"), ("0120", "412080000000")],
        );
        let link = connect(&mut car, None).unwrap();
        let mut expected = vec![0x01, 0x03, 0x04, 0x05, 0x06, 0x07, 0x0C, 0x0D, 0x0E, 0x0F];
        expected.extend([0x10, 0x11, 0x13, 0x15, 0x1C, 0x1F, 0x20, 0x21]);
        assert_eq!(link.supported, expected);
        assert!(!car.log.contains(&"0140".to_owned()), "{:?}", car.log);
    }

    #[test]
    fn keeps_the_first_block_when_the_next_goes_unanswered() {
        // PIDs 01 and 20, which says 01 20 answers; it doesn't.
        let mut car = Car::on(ENGINE, &[("0100", "410080000001")]);
        let link = connect(&mut car, None).unwrap();
        assert_eq!(
            (link.rate, link.supported),
            (CanBitRate::Kbps500, vec![0x01, 0x20])
        );
    }

    #[test]
    fn finds_the_bus_the_engine_answers_on() {
        let mut car = Car::on(
            (CanBitRate::Kbps250, "18DA10F1"),
            &[("0100", "410000180000")],
        );
        let link = connect(&mut car, None).unwrap();
        assert_eq!(
            (link.rate, link.ecus[0]),
            (CanBitRate::Kbps250, ecu("18DA10F1", "18DAF110"))
        );
        assert_eq!(link.supported, [0x0C, 0x0D]);
        let tried: Vec<&str> = car
            .log
            .iter()
            .filter(|line| line.starts_with("can"))
            .map(String::as_str)
            .collect();
        assert_eq!(
            tried,
            [
                "can 7E0 Some(Kbps500)",
                "can 18DA10F1 Some(Kbps500)",
                "can 7E0 Some(Kbps250)",
                "can 18DA10F1 Some(Kbps250)"
            ]
        );
    }

    #[test]
    fn tries_only_the_speed_chosen() {
        let replies = [("0100", "410000180000")];
        let mut car = Car::on((CanBitRate::Kbps250, "7E0"), &replies);
        connect(&mut car, Some(CanBitRate::Kbps250)).unwrap();
        assert_eq!(car.log[0], "can 7E0 Some(Kbps250)");
        assert!(connect(&mut car, Some(CanBitRate::Kbps500)).is_err());
    }

    #[test]
    fn does_not_take_a_failed_set_up_for_silence() {
        // Else the engine would pass for one without UDS, until disconnecting.
        let replies = [("22F400", "?"), ("0100", "410000180000")];
        let error = connect(&mut Car::on(ENGINE, &replies), None).unwrap_err();
        assert!(matches!(error, elm::Error::Configuration(_)), "{error}");
        let mut car = Car::on(ENGINE, &[]).with("7E1", &[("0100", "?")]);
        assert!(ecus(&mut car, &link(&[])).is_err());
    }

    #[test]
    fn says_so_when_no_bus_answers() {
        let mut car = Car::on(ENGINE, &[]);
        let error = connect(&mut car, None).unwrap_err();
        assert!(error.to_string().contains("ignition"), "{error}");
    }

    #[test]
    fn reads_up_to_six_supported_values_a_request() {
        let replies = [
            ("01040506070B0C", "4104330546067F07800B640C1AF8"),
            ("010D", "410D32"),
        ];
        let mut car = Car::on(ENGINE, &replies);
        let supported = [0x04, 0x05, 0x06, 0x07, 0x0B, 0x0C, 0x0D];
        // Twice 0D, and 2F, which this car doesn't support.
        let asked = [0x0D, 0x0C, 0x0B, 0x07, 0x06, 0x05, 0x04, 0x2F, 0x0D];
        let values = read(&mut car, &link(&supported), &asked).unwrap();
        assert_eq!(car.log, ["can 7E0 Some(Kbps500)", "01040506070B0C", "010D"]);
        assert_eq!(values[&0x0C], 1726.0);
        assert_eq!(values[&0x0D], 50.0);
        assert_eq!(values.len(), 7, "{values:?}");
    }

    #[test]
    fn writes_fault_codes_as_on_the_car() {
        assert_eq!(fault_code(0x04, 0x20), "P0420");
        assert_eq!(fault_code(0x41, 0x23), "C0123");
        assert_eq!(fault_code(0x9A, 0xBC), "B1ABC");
        assert_eq!(fault_code(0xC1, 0x00), "U0100");
    }

    #[test]
    fn finds_the_emissions_ecus_on_the_engines_bus() {
        let mut car = Car::on(ENGINE, &[]).with("7E1", &[("0100", "410080000000")]);
        let ecus = ecus(&mut car, &link(&[])).unwrap();
        assert_eq!(ecus, [ELEVEN_BIT[0], ELEVEN_BIT[1]]);
        let asked = car
            .log
            .iter()
            .filter(|line| line.starts_with("can"))
            .count();
        assert_eq!(asked, 7, "the engine is known: {:?}", car.log);
    }

    #[test]
    fn reads_every_ecus_codes_and_which_monitors_have_run() {
        let engine = [
            // Lamp on, 1 code. Spark ignition, with misfire and fuel system
            // monitors, fuel system not ready; catalyst and EGR, EGR not ready.
            ("0101", "410181238180"),
            // One code, then padding.
            ("03", "430104200000"),
            ("07", "4700"),
            ("0A", "4A010420"),
        ];
        // Keeps no permanent codes, so leaves 0A unanswered.
        let gearbox = [("03", "4300"), ("07", "47010715")];
        let mut car = Car::on(ENGINE, &engine).with("7E1", &gearbox);
        let faults = faults(&mut car, &link(&[0x01]), &ELEVEN_BIT[..2]).unwrap();
        let monitor = |name, ready| Monitor { name, ready };
        let code = |code: &str, ecu, [stored, pending, permanent]: [bool; 3]| Code {
            code: code.into(),
            ecu,
            stored,
            pending,
            permanent,
        };
        assert_eq!(
            faults,
            Faults {
                lamp: true,
                codes: vec![
                    code("P0420", "7E0", [true, false, true]),
                    code("P0715", "7E1", [false, true, false]),
                ],
                monitors: vec![
                    monitor("misfire", true),
                    monitor("fuelSystem", false),
                    monitor("catalyst", true),
                    monitor("egr", false),
                ],
            }
        );
    }

    #[test]
    fn names_a_compression_engines_monitors() {
        // Reserved bit 2 is set too.
        let names: Vec<_> = monitors(0x08, 0x46, 0x40)
            .into_iter()
            .map(|m| (m.name, m.ready))
            .collect();
        assert_eq!(
            names,
            [("noxAftertreatment", true), ("particulateFilter", false)]
        );
    }

    #[test]
    fn clears_every_ecus_codes_with_the_engine_stopped() {
        let both = &ELEVEN_BIT[..2];
        let mut stopped = Car::on(ENGINE, &[("04", "44")]).with("7E1", &[("04", "44")]);
        clear(&mut stopped, &link(&[]), both).unwrap();
        assert_eq!(stopped.log.iter().filter(|line| *line == "04").count(), 2);
        let mut running = Car::on(ENGINE, &[("04", "7F0422")]);
        let error = clear(&mut running, &link(&[]), both).unwrap_err();
        assert!(error.to_string().contains("stop the engine"), "{error}");
    }

    #[test]
    fn refuses_a_reply_it_cannot_split() {
        assert!(parse(&[0x41, 0x0C, 0x1A], false).is_err());
        assert!(parse(&[0x41, 0x99, 0x00], false).is_err());
        assert!(parse(&[0x7F, 0x01, 0x12], false).is_err());
        assert_eq!(parse(&[0x41], false).unwrap(), BTreeMap::new());
        assert!(parse(&[0x62, 0x0D, 0x32], true).is_err(), "no F4");
        assert!(parse(&[0x41, 0x0D, 0x32], true).is_err());
    }

    #[test]
    fn reads_through_uds_where_the_engine_serves_obd_that_way() {
        let replies = [
            // PIDs 04, 05, 0C and 0D; 01 00 answers too, alone of service 01.
            ("22F400", "62F40018180000"),
            ("0100", "410018180000"),
            ("22F404F405F40C", "62F40433F40546F40C1AF8"),
            ("22F40D", "62F40D32"),
        ];
        let mut car = Car::on(ENGINE, &replies);
        let link = connect(&mut car, None).unwrap();
        assert!(link.uds);
        assert_eq!(link.supported, [0x04, 0x05, 0x0C, 0x0D]);
        let values = read(&mut car, &link, &[0x0D, 0x0C, 0x05, 0x04]).unwrap();
        assert_eq!(
            (values[&0x04], values[&0x05], values[&0x0C], values[&0x0D]),
            (20.0, 30.0, 1726.0, 50.0)
        );
        assert!(!car.log.contains(&"0100".to_owned()), "{:?}", car.log);
    }

    #[test]
    fn reads_codes_and_monitors_through_uds() {
        let engine = [
            // As 01 01 in the test above.
            ("22F401", "62F40181238180"),
            // P0420 confirmed, then with another failure type pending; U0100 both.
            ("19020C", "5902FF0420000804201104C100870C"),
        ];
        let mut car = Car::on(ENGINE, &engine);
        let link = Link {
            uds: true,
            ..link(&[0x01])
        };
        let faults = faults(&mut car, &link, &ELEVEN_BIT[..1]).unwrap();
        let codes: Vec<_> = faults
            .codes
            .iter()
            .map(|c| (c.code.as_str(), c.stored, c.pending, c.permanent))
            .collect();
        assert_eq!(
            codes,
            [("P0420", true, true, false), ("U0100", true, true, false)]
        );
        assert!(faults.lamp);
        assert_eq!(faults.monitors.len(), 4);
        assert!(uds_codes(&mut Car::on(ENGINE, &[("19020C", "5902FF0420")])).is_err());
    }

    #[test]
    fn clears_emissions_codes_through_uds() {
        let link = Link {
            uds: true,
            ..link(&[])
        };
        let mut stopped = Car::on(ENGINE, &[("14FFFF33", "54")]);
        clear(&mut stopped, &link, &ELEVEN_BIT[..1]).unwrap();
        let mut running = Car::on(ENGINE, &[("14FFFF33", "7F1422")]);
        let error = clear(&mut running, &link, &ELEVEN_BIT[..1]).unwrap_err();
        assert!(error.to_string().contains("stop the engine"), "{error}");
    }
}
