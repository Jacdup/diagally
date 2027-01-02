//! Generic CAN diagnostics, including KWP2000 fault reads (ISO 14230-3)
//! and OBD-II per ISO 15031-5 (SAE J1979) over CAN as ISO 15765-4 sets it up: service 01's
//! current data, which dashboards show and the app's history adds up, and the
//! emissions ECUs' fault codes and readiness.
//!
//! Some engines answer service 01 for PID 00 alone and serve the rest through
//! UDS (ISO 14229), as SAE J1979-2 and ISO 27145 map it: those are read that way.

use std::collections::{BTreeMap, BTreeSet};
use std::iter;
use std::time::Instant;

use serde::Serialize;

use crate::elm::{self, CanBitRate};
use crate::hex;
use crate::identification::{self, VehicleInformation};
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
/// ISO 14230 ReadDTCByStatus, all DTCs. The status byte is manufacturer-specific.
const KWP_FAULTS: [u8; 4] = [0x18, 0x00, 0xff, 0x00];
/// ISO 15765-4's buses in the order an ELM327 searches them, with where
/// emissions ECUs answer on each, the engine first.
const CAN_RATES: [CanBitRate; 2] = [CanBitRate::Kbps500, CanBitRate::Kbps250];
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

pub(crate) fn physical_route(tx: &str, rx: &str) -> bool {
    ELEVEN_BIT.iter().chain(&TWENTY_NINE_BIT).any(|ecu| {
        ecu.request_id.eq_ignore_ascii_case(tx) && ecu.response_id.eq_ignore_ascii_case(rx)
    })
}

/// An emissions ECU: the IDs it is asked and answers on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ecu {
    pub request_id: &'static str,
    pub(crate) response_id: &'static str,
}

const fn ecu(request_id: &'static str, response_id: &'static str) -> Ecu {
    Ecu {
        request_id,
        response_id,
    }
}

// Keep the receive filter on the engine. This address is never added to
// ecus or profiles, which also drive identification, diagnostics and clears.
const FUNCTIONAL_ENGINE: Ecu = ecu("7DF", "7E8");

mod catalog;
mod field;
mod suzuki;
pub use field::{Pid, find, signal};
use field::{field, record};

pub const FUEL_TYPE: u8 = 0x51;
pub const TRIP_COUNTERS: [u16; 3] = [0x1f, 0x31, 0xa6];

fn is_dashboard_pid(id: u8) -> bool {
    id != MONITOR_STATUS && find(id).is_some()
}

/// Evidence is scoped to this connection. A PID bitmap does not imply
/// support for any of the fault services.
#[derive(Debug, Clone, Default, PartialEq)]
struct Capabilities {
    pids: [Vec<u8>; 2],
    /// Overlapping PIDs for which only the UDS read succeeded.
    prefer_uds: BTreeSet<u8>,
    single_only: [bool; 2],
    lengths: [BTreeMap<u8, usize>; 2],
    services: BTreeMap<u8, Availability>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Link {
    rate: CanBitRate,
    ecus: Vec<Ecu>,
    source: Ecu,
    functional: bool,
    dashboard: Option<suzuki::Layout>,
    profiles: BTreeMap<&'static str, Capabilities>,
    pub supported: Vec<u8>,
    fields: BTreeMap<u8, Vec<u16>>,
}

fn unavailable(error: &elm::Error) -> bool {
    matches!(error,elm::Error::Adapter(note) if note=="NO DATA")
        || matches!(
            error,
            elm::Error::Frames(crate::proto::isotp::Error::NoReply)
                | elm::Error::UnsupportedService
        )
}

pub(crate) fn connect<A: Adapter + ?Sized>(
    adapter: &mut A,
    fixed: Option<CanBitRate>,
) -> Result<Link, elm::Error> {
    discover(adapter, fixed, false).map(|(link, _)| link)
}

#[derive(Clone, Copy)]
enum ProbeTiming {
    Short,
    Normal,
}

type Discovery = (Link, Option<Faults>);

/// Fault discovery also admits vehicles that answer no PID bitmap at all.
/// Return the first report so we never repeat a discovery pass immediately.
pub(crate) fn discover<A: Adapter + ?Sized>(
    adapter: &mut A,
    fixed: Option<CanBitRate>,
    include_faults: bool,
) -> Result<Discovery, elm::Error> {
    let mut known = adapter.obd_rate()?.or(fixed);
    // Only repeat discovery when the short pass found no usable protocol.
    // Do not retry a bitrate that the adapter already rejected.
    let mut rejected = Vec::new();
    if adapter.short_obd_probe()
        && let Some(discovery) = discover_pass(
            adapter,
            &mut known,
            &mut rejected,
            include_faults,
            ProbeTiming::Short,
        )?
    {
        return Ok(discovery);
    }
    if let Some(discovery) = discover_pass(
        adapter,
        &mut known,
        &mut rejected,
        include_faults,
        ProbeTiming::Normal,
    )? {
        return Ok(discovery);
    }
    if known.is_some() && fixed.is_none() {
        return Err(elm::Error::UnsupportedService);
    }
    Err(elm::Error::Invalid(
        "No OBD response. Check the ignition and connection.".into(),
    ))
}

fn discover_pass<A: Adapter + ?Sized>(
    adapter: &mut A,
    known: &mut Option<CanBitRate>,
    rejected: &mut Vec<CanBitRate>,
    include_faults: bool,
    timing: ProbeTiming,
) -> Result<Option<Discovery>, elm::Error> {
    for rate in CAN_RATES {
        if known.is_some_and(|r| r != rate) || rejected.contains(&rate) {
            continue;
        }
        let mut profiles = BTreeMap::new();
        let mut initial_kwp = BTreeMap::new();
        let mut source = None;
        let mut best = 0;
        let mut ecus = Vec::new();
        for addresses in [ELEVEN_BIT.as_slice(), TWENTY_NINE_BIT.as_slice()] {
            ecus.extend_from_slice(addresses);
            for &ecu in addresses {
                reach(adapter, rate, ecu)?;
                let mut profile = Capabilities::default();
                let mut bitmaps = Vec::new();
                for uds in [false, true] {
                    let service = if uds { READ_DATA } else { CURRENT_DATA };
                    match support_bitmap(adapter, uds, 0, timing) {
                        Ok(bits) => {
                            profile.services.insert(service, Availability::Available);
                            adapter.confirm_obd_rate(rate);
                            bitmaps.push((uds, bits));
                        }
                        Err(elm::Error::Adapter(note))
                            if note == "CAN ERROR" && bitmaps.is_empty() && profiles.is_empty() =>
                        {
                            rejected.push(rate);
                            break;
                        }
                        Err(e) => {
                            if matches!(
                                e,
                                elm::Error::UnsupportedService | elm::Error::NegativeReply(_)
                            ) {
                                *known = Some(rate);
                                adapter.confirm_obd_rate(rate);
                            }
                            profile.services.insert(service, availability(e)?);
                        }
                    }
                }
                if rejected.contains(&rate) {
                    break;
                }
                // KWP has no standard PID bitmap. A validated read proves the
                // service is usable and doubles as this scan's fault report.
                if bitmaps.is_empty() {
                    match kwp_codes(adapter, ecu.request_id, timing) {
                        Ok(codes) => {
                            adapter.confirm_obd_rate(rate);
                            profile
                                .services
                                .insert(KWP_FAULTS[0], Availability::Available);
                            initial_kwp.insert(ecu.request_id, codes);
                        }
                        Err(error) => {
                            if matches!(
                                error,
                                elm::Error::UnsupportedService | elm::Error::NegativeReply(_)
                            ) {
                                *known = Some(rate);
                                adapter.confirm_obd_rate(rate);
                            }
                            availability(error)?;
                            continue;
                        }
                    }
                }
                for (uds, first) in bitmaps {
                    profile.pids[usize::from(uds)] = supported(adapter, uds, first)?;
                }
                let mut ids: Vec<_> = profile.pids.iter().flatten().copied().collect();
                ids.sort_unstable();
                ids.dedup();
                let score = ids.iter().filter(|&&id| is_dashboard_pid(id)).count() * 2
                    + usize::from(ids.contains(&0x0c)) * 512
                    + usize::from(ids.contains(&MONITOR_STATUS));
                if source.is_none() || score > best {
                    source = Some(ecu);
                    best = score;
                }
                profiles.insert(ecu.request_id, profile);
            }
            // Fault-only responders remain available to Diagnostics. Check
            // the other address format when this pass found no usable gauges.
            if best >= 2 || rejected.contains(&rate) {
                break;
            }
        }
        if rejected.contains(&rate) {
            continue;
        }
        let mut supported: Vec<_> = profiles
            .values()
            .flat_map(|p| p.pids.iter().flatten().copied())
            .collect();
        supported.sort_unstable();
        supported.dedup();
        let mut functional = false;
        if best < 2 {
            reach(adapter, rate, FUNCTIONAL_ENGINE)?;
            match support_bitmap(adapter, false, 0, timing) {
                Ok(bits) => {
                    adapter.confirm_obd_rate(rate);
                    let ids = supported_functional(adapter, bits)?;
                    if !ids.is_empty() {
                        functional = true;
                        source = Some(ELEVEN_BIT[0]);
                        supported = ids;
                    }
                }
                Err(error) => {
                    availability(error)?;
                }
            }
        }
        if source.is_none() && !include_faults {
            continue;
        }
        let source_ecu = source.unwrap_or(ecus[0]);
        let mut link = Link {
            rate,
            ecus,
            functional,
            dashboard: None,
            fields: BTreeMap::new(),
            source: source_ecu,
            profiles,
            supported,
        };
        if !include_faults {
            return Ok(Some((link, None)));
        }
        let report = read_faults(adapter, &mut link, Some(initial_kwp), timing)?;
        if source.is_some() {
            return Ok(Some((link, Some(report))));
        }
        if report.services.iter().any(|s| {
            matches!(
                s.status,
                Availability::Available | Availability::Unsupported
            )
        }) {
            *known = Some(rate);
            adapter.confirm_obd_rate(rate);
        }
        if report
            .services
            .iter()
            .any(|s| s.status == Availability::Available)
        {
            return Ok(Some((link, Some(report))));
        }
    }
    Ok(None)
}

fn supported_functional<A: Adapter + ?Sized>(
    adapter: &mut A,
    bits: u32,
) -> Result<Vec<u8>, elm::Error> {
    // A functional request cannot send flow control to a specific responder.
    // Allow only one PID at a time with room for the service and PID echo.
    let mut ids = supported(adapter, false, bits)?;
    ids.retain(|&id| is_dashboard_pid(id) && record(id).is_some_and(|(len, _)| len <= 5));
    Ok(ids)
}

fn supported<A: Adapter + ?Sized>(
    adapter: &mut A,
    uds: bool,
    mut bits: u32,
) -> Result<Vec<u8>, elm::Error> {
    let mut supported = Vec::new();
    for block in (0..=0xE0u8).step_by(0x20) {
        supported.extend(
            (1..=32u8)
                .filter(|i| bits & (1 << (32 - i)) != 0)
                .filter_map(|i| block.checked_add(i)),
        );
        if bits & 1 == 0 || block == 0xe0 {
            break;
        }
        bits = match support_bitmap(adapter, uds, block + 0x20, ProbeTiming::Normal) {
            Ok(next) => next,
            Err(error) if error.requires_reconnect() => return Err(error),
            // Some ECUs advertise another bitmap and leave it unanswered.
            Err(_) => break,
        };
    }
    Ok(supported)
}

/// Which of the 32 PIDs after `block` the ECU supports, a bit each.
fn support_bitmap<A: Adapter + ?Sized>(
    adapter: &mut A,
    uds: bool,
    block: u8,
    timing: ProbeTiming,
) -> Result<u32, elm::Error> {
    match ask(adapter, uds, block, timing)?[..] {
        [a, b, c, d] => Ok(u32::from_be_bytes([a, b, c, d])),
        ref other => Err(unexpected(other)),
    }
}

fn query<A: Adapter + ?Sized>(adapter: &mut A, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
    query_at(adapter, request, ProbeTiming::Normal)
}

fn query_at<A: Adapter + ?Sized>(
    adapter: &mut A,
    request: &[u8],
    timing: ProbeTiming,
) -> Result<Vec<u8>, elm::Error> {
    let reply = match timing {
        ProbeTiming::Short => adapter.probe_obd(request)?,
        ProbeTiming::Normal => adapter.request(request)?,
    };
    match reply.as_slice() {
        [0x7f, sid, 0x11 | 0x12 | 0x31] if *sid == request[0] => {
            Err(elm::Error::UnsupportedService)
        }
        [0x7f, sid, code] if *sid == request[0] => Err(elm::Error::NegativeReply(*code)),
        _ => Ok(reply),
    }
}

/// What the connected ECU answers for a PID, without the request echo.
fn ask<A: Adapter + ?Sized>(
    adapter: &mut A,
    uds: bool,
    pid: u8,
    timing: ProbeTiming,
) -> Result<Vec<u8>, elm::Error> {
    let request = pid_request(uds, &[pid]);
    let reply = query_at(adapter, &request, timing)?;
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

/// Prioritize VINs from the confirmed source and other known responders
/// before collecting additional identification.
pub(crate) fn vehicle_information<A: Adapter>(
    adapter: &mut A,
    link: &Link,
    deadline: Instant,
    progress: &mut impl FnMut(&VehicleInformation),
) -> Result<(VehicleInformation, Vec<Ecu>), elm::Error> {
    let mut information = VehicleInformation::default();
    let mut responders = Vec::new();
    let mut vins = Vec::new();
    let prioritized = std::iter::once(link.source)
        .chain(link.ecus.iter().copied().filter(|&ecu| ecu != link.source));
    for ecu in prioritized {
        let Some(profile) = link.profiles.get(ecu.request_id) else {
            continue;
        };
        let available = |service| profile.services.get(&service) == Some(&Availability::Available);
        let conventional = [CURRENT_DATA, STORED, PENDING, PERMANENT]
            .into_iter()
            .any(available);
        if !(conventional || available(READ_DATA) || available(READ_FAULTS[0])) {
            continue;
        }
        responders.push(ecu);
        if Instant::now() >= deadline {
            continue;
        }
        reach(adapter, link.rate, ecu)?;
        let obd_vin = if conventional {
            identification::obd_vin(adapter, deadline)?
        } else {
            None
        };
        let uds_vin = if obd_vin.is_none() {
            identification::uds_vin(adapter, deadline)?
        } else {
            None
        };
        let obd = identification::ObdInformation {
            ecu: ecu.request_id,
            vin: obd_vin,
            ..Default::default()
        };
        let uds = identification::UdsInformation {
            ecu: ecu.request_id.into(),
            bus: crate::db::Protocol::Can,
            vin: uds_vin,
            ..Default::default()
        };
        if obd.vin.is_some() {
            information.update_obd(&obd);
            progress(&information);
        } else if uds.vin.is_some() {
            information.update_uds(&uds);
            progress(&information);
        }
        vins.push((ecu, conventional, obd, uds));
    }
    for (ecu, conventional, obd, uds) in vins {
        if Instant::now() >= deadline {
            break;
        }
        reach(adapter, link.rate, ecu)?;
        if conventional {
            identification::obd(adapter, obd, deadline, |row| {
                information.update_obd(row);
                progress(&information);
            })?;
        }
        identification::uds(adapter, uds, deadline, |row| {
            information.update_uds(row);
            progress(&information);
        })?;
    }
    Ok((information, responders))
}

// A local identifier is specific to the manufacturer and the ECU.
const SUZUKI_BLOCK: [u8; 2] = [0x21, 0];

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize, Serialize)]
pub enum Manufacturer {
    Suzuki,
}

/// The unit is saved alongside each daily reading for offline history.
pub fn unit(id: u16) -> &'static str {
    signal(id)
        .or_else(|| suzuki::extra(id))
        .map_or("", |p| p.unit)
}

impl Link {
    pub(crate) fn dashboard_manufacturers(&self) -> &'static [Manufacturer] {
        if self.dashboard.is_none()
            && self.rate == CanBitRate::Kbps500
            && !self.supported.iter().any(|&id| is_dashboard_pid(id))
            && self
                .profiles
                .get(ELEVEN_BIT[0].request_id)
                .is_some_and(|p| p.supports(KWP_FAULTS[0]))
        {
            &[Manufacturer::Suzuki]
        } else {
            &[]
        }
    }

    pub(crate) fn dashboard_ids<A: Adapter + ?Sized>(
        &mut self,
        adapter: &mut A,
        manufacturer: Option<Manufacturer>,
    ) -> Result<Vec<u8>, elm::Error> {
        let choices = self.dashboard_manufacturers();
        if manufacturer.is_some_and(|m| !choices.contains(&m)) {
            return Err(elm::Error::UnsupportedService);
        }
        if !choices.is_empty() {
            self.detect_dashboard(adapter, manufacturer)?;
        }
        Ok(self
            .supported
            .iter()
            .copied()
            .filter(|&id| self.dashboard.is_some() || find(id).is_some())
            .collect())
    }

    fn detect_dashboard<A: Adapter + ?Sized>(
        &mut self,
        adapter: &mut A,
        selection: Option<Manufacturer>,
    ) -> Result<(), elm::Error> {
        let engine = ELEVEN_BIT[0];
        reach(adapter, self.rate, engine)?;
        let reply = match query(adapter, &SUZUKI_BLOCK) {
            Ok(reply) => reply,
            Err(error) if error.requires_reconnect() => return Err(error),
            Err(_) if selection.is_some() => Vec::new(),
            Err(_) => return Ok(()),
        };
        if let Some(layout) = suzuki::Layout::discover(adapter, &reply, selection.is_some())? {
            self.supported = layout.ids();
            self.dashboard = Some(layout);
        } else if selection.is_some() {
            return Err(elm::Error::Invalid("Unrecognized live data layout".into()));
        } else {
            return Ok(());
        }
        self.source = engine;
        Ok(())
    }
}

#[derive(Debug, Serialize)]
pub struct Counter<T> {
    pub ecu: &'static str,
    pub value: T,
}

#[derive(Debug, Serialize)]
pub struct InspectionCounters {
    pub odometer_km: Option<f64>,
    pub odometers: BTreeMap<&'static str, f64>,
    pub engine_hours: Option<Counter<f64>>,
    pub warmups: Option<f64>,
    pub voltage: Option<f64>,
    pub regen_km: Option<f64>,
    pub regen_minutes: Option<f64>,
    pub traction_health: Option<f64>,
    pub cell_spread_mv: Option<f64>,
    pub since_programming_km: Option<f64>,
    pub frames: Vec<FreezeFrame>,
    pub ignition_cycles: Option<Counter<u16>>,
    pub distance_since_clear_km: Option<f64>,
    pub trips_since_clear: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct FreezeFrame {
    ecu: &'static str,
    code: String,
    rpm: Option<f64>,
    speed_kmh: Option<f64>,
    coolant_c: Option<f64>,
    load_percent: Option<f64>,
}

fn optional_read<T>(result: Result<T, elm::Error>) -> Result<Option<T>, elm::Error> {
    match result {
        Err(error) if error.requires_reconnect() => Err(error),
        other => Ok(other.ok()),
    }
}

/// ISO 15031-5 frame zero. Each reply must identify both the PID and
/// the frame. A valid frame has its own DTC, even if the code list failed.
fn freeze_frame(adapter: &mut impl Adapter, ecu: Ecu) -> Result<Option<FreezeFrame>, elm::Error> {
    let mut read = |id| {
        let reply = optional_read(query(adapter, &[2, id, 0]))?;
        Ok::<_, elm::Error>(reply.and_then(|r| r.strip_prefix(&[0x42, id, 0]).map(<[u8]>::to_vec)))
    };
    let dtc = read(2)?;
    let Some(&[hi, lo]) = dtc.as_deref() else {
        return Ok(None);
    };
    if [hi, lo] == [0, 0] {
        return Ok(None);
    }
    let mut value = |id| {
        Ok::<_, elm::Error>(read(id)?.and_then(|bytes| {
            let pid = find(id)?;
            (pid.len() == bytes.len()).then(|| pid.decode(&bytes))?
        }))
    };
    Ok(Some(FreezeFrame {
        ecu: ecu.request_id,
        code: fault_code(hi, lo),
        rpm: value(0x0c)?,
        speed_kmh: value(0x0d)?,
        coolant_c: value(5)?,
        load_percent: value(4)?,
    }))
}

/// Each responder can have a different fault-clear date. Only pair counters
/// from one responder, and never mix them with the lifetime odometer.
pub(crate) fn inspection_counters(
    adapter: &mut impl Adapter,
    link: &mut Link,
) -> Result<InspectionCounters, elm::Error> {
    let mut ids = vec![0x30, 0x31, 0x42, 0x7f, 0x8b, 0xa6, 0xb2, 0xb9, 0xbe, 0xc7];
    // Functional reads are filtered to the engine response ID. Otherwise
    // the two counters must have the same physical owner.
    if link.functional || (link.owner(0x31).is_some() && link.owner(0x31) == link.owner(0xd6)) {
        ids.push(0xd6);
    }
    let data = records(adapter, link, &ids)?;
    let value = |id: u16| signal(id)?.decode(data.get(&(id as u8))?);
    let counter = |id| {
        let n = value(id)?;
        (n < signal(id)?.max).then_some(n)
    };
    let mut odometers = BTreeMap::new();
    let owner = |id| {
        if link.functional {
            Some(link.source)
        } else {
            link.owner(id)
        }
    };
    if let (Some(ecu), Some(km)) = (owner(0xa6), counter(0xa6)) {
        odometers.insert(ecu.request_id, km);
    }
    let mut frames = Vec::new();
    for &ecu in &link.ecus {
        let Some(profile) = link.profiles.get(ecu.request_id) else {
            continue;
        };
        let another_meter = !odometers.contains_key(ecu.request_id)
            && profile.pids.iter().any(|ids| ids.contains(&0xa6));
        let conventional = !profile.pids[0].is_empty() || profile.supports(STORED);
        if !(another_meter || conventional)
            || optional_read(reach(adapter, link.rate, ecu))?.is_none()
        {
            continue;
        }
        if another_meter {
            for (i, ids) in profile.pids.iter().enumerate() {
                if ids.contains(&0xa6)
                    && let Some(bytes) =
                        optional_read(ask(adapter, i == 1, 0xa6, ProbeTiming::Normal))?
                    && bytes.len() == 4
                    && bytes != [0xff; 4]
                    && let Some(km) = find(0xa6).and_then(|pid| pid.decode(&bytes))
                {
                    odometers.insert(ecu.request_id, km);
                    break;
                }
            }
        }
        if conventional && let Some(frame) = freeze_frame(adapter, ecu)? {
            frames.push(frame);
        }
    }
    let cell_spread_mv = counter(0xb9)
        .zip(counter(0x1b9))
        .filter(|(low, high)| *low > 0.0 && low <= high)
        .map(|(low, high)| ((high - low) * 1000.0).round());
    Ok(InspectionCounters {
        odometer_km: counter(0xa6),
        odometers,
        frames,
        cell_spread_mv,
        engine_hours: counter(0x7f)
            .zip(owner(0x7f))
            .map(|(seconds, ecu)| Counter {
                ecu: ecu.request_id,
                value: seconds / 3600.0,
            }),
        warmups: counter(0x30),
        voltage: value(0x42).filter(|v| *v > 0.0 && *v < 65.535),
        regen_km: counter(0x58b),
        regen_minutes: counter(0x48b),
        traction_health: value(0xbe).filter(|v| *v <= 100.0).or_else(|| value(0xb2)),
        since_programming_km: counter(0xc7),
        ignition_cycles: ignition_cycles(adapter, link)?.map(|value| Counter {
            ecu: link.source.request_id,
            value,
        }),
        distance_since_clear_km: counter(0x31),
        trips_since_clear: counter(0xd6),
    })
}

/// ISO 15031-5 in-use performance tracking. The second two-byte item
/// is the ignition counter on both spark and compression ignition engines.
fn ignition_cycles(adapter: &mut impl Adapter, link: &Link) -> Result<Option<u16>, elm::Error> {
    if let Err(error) = reach(adapter, link.rate, link.source) {
        return if error.requires_reconnect() {
            Err(error)
        } else {
            Ok(None)
        };
    }
    let support = optional_read(query(adapter, &[9, 0]))?;
    let Some([0x49, 0, a, b, _, _]) = support.as_deref() else {
        return Ok(None);
    };
    for (kind, supported) in [(8, a & 1 != 0), (11, b & 0x20 != 0)] {
        if supported
            && let Some(reply) = optional_read(query(adapter, &[9, kind]))?
            && let [0x49, echo, count, _, _, hi, lo, ..] = reply.as_slice()
            && *echo == kind
            && reply.len() == 3 + usize::from(*count) * 2
        {
            let cycles = u16::from_be_bytes([*hi, *lo]);
            if cycles != u16::MAX && cycles != 0 {
                return Ok(Some(cycles));
            }
        }
    }
    Ok(None)
}

/// Collect complete records before decoding. An absent optional sensor does
/// not mean the ECU failed the batch or that another route should be tried.
fn records<A: Adapter + ?Sized>(
    adapter: &mut A,
    link: &mut Link,
    ids: &[u8],
) -> Result<BTreeMap<u8, Vec<u8>>, elm::Error> {
    let mut values = BTreeMap::new();
    if link.functional {
        if !ids.is_empty() {
            reach(adapter, link.rate, FUNCTIONAL_ENGINE)?;
        }
        for &id in ids {
            if !link.supported.contains(&id) || values.contains_key(&id) {
                continue;
            }
            match query(adapter, &[CURRENT_DATA, id]).and_then(|reply| parse(&reply, false, &[id]))
            {
                Ok(item) => values.extend(item),
                Err(error) => {
                    availability(error)?;
                }
            }
        }
        return Ok(values);
    }
    // Keep overlapping counters on the same ECU even across a failed read.
    for ecu in
        iter::once(link.source).chain(link.ecus.iter().copied().filter(|e| *e != link.source))
    {
        let wanted: Vec<_> = ids
            .iter()
            .copied()
            .filter(|&id| link.owner(id) == Some(ecu))
            .collect();
        if wanted.is_empty() {
            continue;
        }
        if let Err(error) = reach(adapter, link.rate, ecu) {
            if error.requires_reconnect() {
                return Err(error);
            }
            // The adapter may still be addressing the previous responder.
            continue;
        }
        let profile = link
            .profiles
            .get_mut(ecu.request_id)
            .expect("discovered source");
        // Some ECUs advertise service 01 but answer only the bitmap. Batch all
        // UDS reads together, then retry 01 only for previously learned PIDs
        // that UDS missed this time. Never carry readings between samples.
        let (deferred, first): (Vec<_>, Vec<_>) = wanted
            .iter()
            .copied()
            .partition(|id| profile.prefer_uds.contains(id));
        for (uds, candidates) in [(false, &first), (true, &wanted), (false, &deferred)] {
            let i = usize::from(uds);
            let mut route: Vec<_> = candidates
                .iter()
                .copied()
                .filter(|id| profile.pids[i].contains(id) && !values.contains_key(id))
                .collect();
            route.sort_unstable();
            route.dedup();
            let limit = if uds {
                UDS_PIDS_PER_REQUEST
            } else {
                PIDS_PER_REQUEST
            };
            for chunk in route.chunks(limit) {
                if chunk.len() > 1 && !profile.single_only[i] {
                    match query(adapter, &pid_request(uds, chunk)).and_then(|reply| {
                        parse_with_lengths(&reply, uds, chunk, &profile.lengths[i])
                    }) {
                        Ok(items) => values.extend(items),
                        Err(e) if e.requires_reconnect() => return Err(e),
                        Err(_) => {}
                    }
                    if chunk.iter().any(|id| !values.contains_key(id)) {
                        profile.single_only[i] = true;
                    }
                }
                for &id in chunk {
                    if values.contains_key(&id) {
                        continue;
                    }
                    match query(adapter, &pid_request(uds, &[id]))
                        .and_then(|r| parse(&r, uds, &[id]))
                    {
                        Ok(item) => {
                            if variable(id) {
                                profile.lengths[i].insert(id, item[&id].len());
                            }
                            values.extend(item);
                        }
                        Err(e) if e.requires_reconnect() => return Err(e),
                        Err(_) => {}
                    }
                }
            }
            for id in route {
                if values.contains_key(&id) {
                    if uds && profile.pids[0].contains(&id) {
                        profile.prefer_uds.insert(id);
                    } else if !uds {
                        profile.prefer_uds.remove(&id);
                    }
                }
            }
        }
    }
    Ok(values)
}

impl Link {
    fn owner(&self, id: u8) -> Option<Ecu> {
        iter::once(self.source)
            .chain(self.ecus.iter().copied())
            .find(|ecu| {
                self.profiles
                    .get(ecu.request_id)
                    .is_some_and(|p| p.pids.iter().any(|route| route.contains(&id)))
            })
    }

    pub(crate) fn signals<A: Adapter + ?Sized>(
        &mut self,
        adapter: &mut A,
        ids: &[u8],
    ) -> Result<Vec<Pid>, elm::Error> {
        if let Some(layout) = &self.dashboard {
            return Ok(ids.iter().filter_map(|&id| layout.gauge(id)).collect());
        }
        // Probe only records with a field mask or optional banks. Remember
        // support for this connection, never the actual sensor readings.
        let optional: Vec<_> = ids
            .iter()
            .copied()
            .filter(|id| {
                !self.fields.contains_key(id)
                    && record(*id).is_some_and(|(_, fields)| {
                        fields.iter().any(Pid::optional) || variable(*id)
                    })
            })
            .collect();
        // Learn the wire length of optional banks before batching their reads.
        let (variable, fixed): (Vec<_>, Vec<_>) =
            optional.into_iter().partition(|&id| variable(id));
        let mut replies = records(adapter, self, &fixed)?;
        for id in variable {
            replies.extend(records(adapter, self, &[id])?);
        }
        for (id, data) in replies {
            let (_, fields) = record(id).expect("validated record");
            self.fields.insert(
                id,
                fields
                    .iter()
                    .filter(|f| f.present(&data))
                    .map(|f| f.id)
                    .collect(),
            );
        }
        Ok(ids
            .iter()
            .filter_map(|&id| record(id))
            .flat_map(|(_, fields)| fields)
            .filter(|f| {
                self.fields
                    .get(&(f.id as u8))
                    .is_none_or(|known| known.contains(&f.id))
            })
            .copied()
            .collect())
    }
}

pub(crate) fn read<A: Adapter + ?Sized>(
    adapter: &mut A,
    link: &mut Link,
    pids: &[u16],
) -> Result<BTreeMap<u16, f64>, elm::Error> {
    if link.supported.is_empty() {
        return Err(elm::Error::UnsupportedService);
    }
    if let Some(dashboard) = &link.dashboard {
        reach(adapter, link.rate, link.source)?;
        return dashboard.read(adapter, pids);
    }
    let fields: Vec<_> = pids
        .iter()
        .filter_map(|&id| signal(id))
        .filter(|p| link.supported.contains(&(p.id as u8)))
        .collect();
    let wanted: Vec<_> = fields.iter().map(|p| p.id as u8).collect();
    let data = records(adapter, link, &wanted)?;
    if data.is_empty() && !wanted.is_empty() {
        return Err(elm::Error::Adapter("NO DATA".into()));
    }
    Ok(fields
        .into_iter()
        .filter_map(|p| Some((p.id, p.decode(data.get(&(p.id as u8))?)?)))
        .collect())
}

fn variable(id: u8) -> bool {
    matches!(id, 6..=9 | 0x55..=0x58 | 0xa9)
}

fn parse(reply: &[u8], uds: bool, wanted: &[u8]) -> Result<BTreeMap<u8, Vec<u8>>, elm::Error> {
    parse_with_lengths(reply, uds, wanted, &BTreeMap::new())
}

fn parse_with_lengths(
    reply: &[u8],
    uds: bool,
    wanted: &[u8],
    lengths: &BTreeMap<u8, usize>,
) -> Result<BTreeMap<u8, Vec<u8>>, elm::Error> {
    let (answer, before_id): (u8, &[u8]) = if uds {
        (READ_DATA + REPLY, &[PID_IDENTIFIER])
    } else {
        (CURRENT_DATA + REPLY, &[])
    };
    let Some(mut rest) = reply.strip_prefix(&[answer]) else {
        return Err(unexpected(reply));
    };
    let mut values = BTreeMap::new();
    if rest.is_empty() {
        return Err(unexpected(reply));
    }
    while !rest.is_empty() {
        let (&id, data) = rest
            .strip_prefix(before_id)
            .and_then(<[u8]>::split_first)
            .ok_or_else(|| unexpected(reply))?;
        if !wanted.contains(&id) || values.contains_key(&id) {
            return Err(unexpected(reply));
        }
        let (len, _) = record(id).ok_or_else(|| unexpected(reply))?;
        // Older cars omit the second trim bank. Only accept a short form
        // when the record boundary is known, otherwise retry individually.
        let len = match (id, data.len(), wanted.len()) {
            (6..=9 | 0x55..=0x58, 1, 1) => 1,
            (0xa9, 2, 1) => 2,
            (_, _, 2..) if lengths.contains_key(&id) => lengths[&id],
            (6..=9, _, 2..) => 1,
            _ => len,
        };
        let (bytes, tail) = data
            .split_at_checked(len)
            .ok_or_else(|| unexpected(reply))?;
        values.insert(id, bytes.to_vec());
        rest = tail;
    }
    Ok(values)
}

/// The emissions ECUs' fault codes, and whether the engine's monitors have run.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum Availability {
    Available,
    Unsupported,
    Silent,
    Malformed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Service {
    pub ecu: &'static str,
    pub service: u8,
    pub status: Availability,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Protocol {
    Obd,
    Uds,
    Kwp2000,
}

impl Capabilities {
    fn supports(&self, service: u8) -> bool {
        self.services.get(&service) == Some(&Availability::Available)
    }

    fn protocols(&self) -> Vec<Protocol> {
        let mut protocols = vec![];
        if [CURRENT_DATA, STORED, PENDING, PERMANENT]
            .iter()
            .any(|&service| self.supports(service))
        {
            protocols.push(Protocol::Obd);
        }
        if self.supports(READ_DATA) || self.supports(READ_FAULTS[0]) {
            protocols.push(Protocol::Uds);
        }
        if self.supports(KWP_FAULTS[0]) {
            protocols.push(Protocol::Kwp2000);
        }
        protocols
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Readiness {
    pub second_line: bool,
    pub protocols: Vec<Protocol>,
    pub lamp: Option<bool>,
    pub monitors: Vec<Monitor>,
    pub ecu: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Faults {
    pub second_line: bool,
    pub readiness: Vec<Readiness>,
    pub codes: Vec<Code>,
    pub kwp_codes: Vec<KwpCode>,
    pub services: Vec<Service>,
    pub targets: Vec<&'static str>,
    pub confirmation: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Code {
    /// Raw UDS status. A missing format identifier precludes SAE lookup.
    pub uds_status: Option<u8>,
    /// Only meaningful when the ECU supports the testFailed status bit.
    pub test_failed: Option<bool>,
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

pub(crate) fn readiness<A: Adapter + ?Sized>(
    adapter: &mut A,
    link: &Link,
) -> Result<Vec<Readiness>, elm::Error> {
    let mut rows = vec![];
    for &ecu in &link.ecus {
        let Some(profile) = link.profiles.get(ecu.request_id) else {
            continue;
        };
        let mut row = Readiness {
            second_line: adapter.can_line() == Some(true),
            protocols: profile.protocols(),
            ecu: ecu.request_id,
            lamp: None,
            monitors: vec![],
        };
        for uds in [false, true] {
            if !profile.pids[usize::from(uds)].contains(&MONITOR_STATUS) {
                continue;
            }
            reach(adapter, link.rate, ecu)?;
            match ask(adapter, uds, MONITOR_STATUS, ProbeTiming::Normal) {
                Ok(data) => {
                    let [a, b, c, d] = data[..] else { continue };
                    row.lamp = Some(a & 0x80 != 0);
                    row.monitors = monitors(b, c, d);
                    break;
                }
                Err(e) if e.requires_reconnect() => return Err(e),
                Err(_) => continue,
            }
        }
        rows.push(row);
    }
    Ok(rows)
}

fn availability(error: elm::Error) -> Result<Availability, elm::Error> {
    if error.requires_reconnect() {
        return Err(error);
    }
    Ok(match error {
        elm::Error::UnsupportedService => Availability::Unsupported,
        e if unavailable(&e) => Availability::Silent,
        elm::Error::Invalid(_) | elm::Error::Frames(_) | elm::Error::Mismatch => {
            Availability::Malformed
        }
        _ => Availability::Failed,
    })
}

impl Faults {
    fn record_kwp(
        &mut self,
        result: Result<Vec<KwpCode>, elm::Error>,
    ) -> Result<Availability, elm::Error> {
        match result {
            Ok(codes) => {
                self.kwp_codes.extend(codes);
                Ok(Availability::Available)
            }
            Err(error) => availability(error),
        }
    }
}

pub(crate) fn faults<A: Adapter + ?Sized>(
    adapter: &mut A,
    link: &mut Link,
) -> Result<Faults, elm::Error> {
    read_faults(adapter, link, None, ProbeTiming::Short)
}

fn read_faults<A: Adapter + ?Sized>(
    adapter: &mut A,
    link: &mut Link,
    mut initial_kwp: Option<BTreeMap<&'static str, Vec<KwpCode>>>,
    timing: ProbeTiming,
) -> Result<Faults, elm::Error> {
    let mut report = Faults {
        second_line: adapter.can_line() == Some(true),
        kwp_codes: vec![],
        readiness: vec![],
        codes: vec![],
        services: vec![],
        targets: vec![],
        confirmation: String::new(),
    };
    // A manual read must include ECUs that woke since the previous pass.
    for &ecu in &link.ecus {
        let id = ecu.request_id;
        let mut states = BTreeMap::new();
        if link
            .profiles
            .get(id)
            .is_some_and(|p| p.supports(KWP_FAULTS[0]))
        {
            let result = match initial_kwp.as_mut().and_then(|reports| reports.remove(id)) {
                Some(codes) => Ok(codes),
                None => {
                    reach(adapter, link.rate, ecu)?;
                    kwp_codes(adapter, id, ProbeTiming::Normal)
                }
            };
            let status = report.record_kwp(result)?;
            if status == Availability::Available {
                report.services.push(Service {
                    ecu: id,
                    service: KWP_FAULTS[0],
                    status,
                });
                continue;
            }
            // The cached route no longer answers. Keep its status in the
            // report and check the other fault services at this address.
            states.insert(KWP_FAULTS[0], status);
        }
        if !states.contains_key(&KWP_FAULTS[0]) {
            reach(adapter, link.rate, ecu)?;
        }
        for service in [STORED, PENDING, PERMANENT] {
            let status = match codes(adapter, service, timing) {
                Ok(items) => {
                    if service != PERMANENT && !report.targets.contains(&id) {
                        report.targets.push(id);
                    }
                    for code in items {
                        let index = report
                            .codes
                            .iter()
                            .position(|c| c.ecu == id && c.code == code)
                            .unwrap_or_else(|| {
                                report.codes.push(Code {
                                    ecu: id,
                                    code,
                                    stored: false,
                                    pending: false,
                                    permanent: false,
                                    uds_status: None,
                                    test_failed: None,
                                });
                                report.codes.len() - 1
                            });
                        let item = &mut report.codes[index];
                        match service {
                            STORED => item.stored = true,
                            PENDING => item.pending = true,
                            _ => item.permanent = true,
                        }
                    }
                    Availability::Available
                }
                Err(e) => availability(e)?,
            };
            states.insert(service, status);
        }
        if [STORED, PENDING].iter().any(|service| {
            matches!(
                states[service],
                Availability::Silent | Availability::Unsupported
            )
        }) {
            let status = match uds_codes(adapter, id, timing) {
                Ok(items) => {
                    report.codes.extend(items);
                    Availability::Available
                }
                Err(e) => availability(e)?,
            };
            states.insert(0x19, status);
        }
        // Discovery already tried KWP at every address without a PID reply.
        // On later reads, an ECU may have woken up since that pass.
        if (initial_kwp.is_none() || link.profiles.contains_key(id))
            && !states.contains_key(&KWP_FAULTS[0])
            && !states.values().any(|s| *s == Availability::Available)
        {
            let status = report.record_kwp(kwp_codes(adapter, id, timing))?;
            states.insert(KWP_FAULTS[0], status);
        }
        if link.profiles.contains_key(id) || states.values().any(|s| *s != Availability::Silent) {
            report
                .services
                .extend(states.iter().map(|(&service, &status)| Service {
                    ecu: id,
                    service,
                    status,
                }));
            link.profiles.entry(id).or_default().services.extend(states);
        }
    }
    report.readiness = readiness(adapter, link)?;
    Ok(report)
}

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

/// Raw ISO 14230 records. Their two-byte identifiers and status bits
/// require the manufacturer's definition to interpret.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KwpCode {
    pub ecu: &'static str,
    pub code: String,
    pub status: u8,
}

fn kwp_codes<A: Adapter + ?Sized>(
    adapter: &mut A,
    ecu: &'static str,
    timing: ProbeTiming,
) -> Result<Vec<KwpCode>, elm::Error> {
    let reply = query_at(adapter, &KWP_FAULTS, timing)?;
    let [0x58, count, ref data @ ..] = reply[..] else {
        return Err(unexpected(&reply));
    };
    if data.len() != usize::from(count) * 3 {
        return Err(unexpected(&reply));
    }
    let mut codes = Vec::with_capacity(usize::from(count));
    for &[high, low, status] in data.as_chunks::<3>().0 {
        let code = format!("{high:02X}{low:02X}");
        if codes.iter().any(|item: &KwpCode| item.code == code) {
            return Err(unexpected(&reply));
        }
        codes.push(KwpCode { ecu, code, status });
    }
    Ok(codes)
}

/// Enhanced UDS codes. Service 19 02 supplies no DTC format identifier.
fn uds_codes<A: Adapter + ?Sized>(
    adapter: &mut A,
    ecu: &'static str,
    timing: ProbeTiming,
) -> Result<Vec<Code>, elm::Error> {
    let reply = query_at(adapter, &READ_FAULTS, timing)?;
    let [0x59, 0x02, available, ref data @ ..] = reply[..] else {
        return Err(unexpected(&reply));
    };
    let (items, []) = data.as_chunks::<4>() else {
        return Err(unexpected(&reply));
    };
    let mut result = Vec::new();
    for &[hi, lo, sub, status] in items {
        // Plain ELMs use the broader AF mask for compatibility. Keep the
        // same confirmed/pending scope as adapters sending 0C verbatim.
        if status & READ_FAULTS[2] == 0 {
            continue;
        }
        let code = format!("{hi:02X}{lo:02X}-{sub:02X}");
        if result.iter().any(|c: &Code| c.code == code) {
            return Err(unexpected(&reply));
        }
        result.push(Code {
            ecu,
            code,
            uds_status: Some(status),
            test_failed: (available & 1 != 0).then_some(status & 1 != 0),
            stored: status & 8 != 0,
            pending: status & 4 != 0,
            permanent: false,
        })
    }
    Ok(result)
}

fn codes<A: Adapter + ?Sized>(
    adapter: &mut A,
    service: u8,
    timing: ProbeTiming,
) -> Result<Vec<String>, elm::Error> {
    let reply = query_at(adapter, &[service], timing)?;
    match reply[..] {
        [answer, count, ref rest @ ..]
            if answer == service + REPLY
                && rest.len() >= 2 * usize::from(count)
                && rest[2 * usize::from(count)..].iter().all(|b| *b == 0) =>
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

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum Outcome {
    Cleared,
    Refused,
    Unknown,
    NotAttempted,
}
#[derive(Debug, Serialize)]
pub struct ClearResult {
    pub ecu: &'static str,
    pub outcome: Outcome,
    pub reason: Option<String>,
}

pub(crate) fn clear<A: Adapter + ?Sized>(
    adapter: &mut A,
    link: &Link,
    targets: &[&'static str],
) -> (Vec<ClearResult>, bool) {
    let mut lost = false;
    let mut stop = false;
    let mut results = Vec::new();
    for &id in targets {
        let mut result = ClearResult {
            ecu: id,
            outcome: Outcome::NotAttempted,
            reason: None,
        };
        if !stop && let Some(&ecu) = link.ecus.iter().find(|ecu| ecu.request_id == id) {
            match reach(adapter, link.rate, ecu) {
                Err(e) => {
                    lost = e.requires_reconnect();
                    stop = true;
                    result.reason = Some(e.to_string())
                }
                Ok(()) => match adapter.request(&[CLEAR]) {
                    Ok(reply) if reply == [0x44] => result.outcome = Outcome::Cleared,
                    Ok(reply) if matches!(reply.as_slice(), [0x7f, CLEAR, _]) => {
                        result.outcome = Outcome::Refused;
                        result.reason = Some(format!("NRC {:02X}", reply[2]));
                    }
                    other => {
                        result.outcome = Outcome::Unknown;
                        stop = true;
                        if let Err(e) = other {
                            lost = e.requires_reconnect();
                            result.reason = Some(e.to_string());
                        }
                    }
                },
            }
        }
        results.push(result);
    }
    (results, lost)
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
        route_failure: Option<(&'static str, elm::Error)>,
        log: Vec<String>,
    }

    impl Car {
        /// An engine on `bus`.
        fn on(bus: (CanBitRate, &'static str), replies: &[(&'static str, &'static str)]) -> Self {
            Self {
                rate: bus.0,
                ecus: BTreeMap::from([(bus.1, replies.iter().copied().collect())]),
                on: None,
                route_failure: None,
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
        fn obd_rate(&self) -> Result<Option<CanBitRate>, elm::Error> {
            Ok(None)
        }
        fn connect_can(
            &mut self,
            _: &str,
            request_id: &str,
            _: &str,
            rate: Option<CanBitRate>,
        ) -> Result<(), elm::Error> {
            self.log.push(format!("can {request_id} {rate:?}"));
            if let Some((_, error)) = self.route_failure.take_if(|(id, _)| *id == request_id) {
                return Err(error);
            }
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
            rate: ENGINE.0,
            functional: false,
            dashboard: None,
            fields: BTreeMap::new(),
            source: ELEVEN_BIT[0],
            ecus: ELEVEN_BIT.to_vec(),
            profiles: BTreeMap::from([(
                "7E0",
                Capabilities {
                    pids: [supported.to_vec(), vec![]],
                    ..Default::default()
                },
            )]),
            supported: supported.to_vec(),
        }
    }

    #[test]
    fn inspection_validates_the_advertised_ignition_counter() {
        let mut car = Car::on(
            ENGINE,
            &[
                ("0900", "490001200000"),
                ("0908", "49081000120025"),
                ("090B", "490B03001201F40000"),
            ],
        );
        assert_eq!(ignition_cycles(&mut car, &link(&[])).unwrap(), Some(500));
        let mut car = Car::on(
            ENGINE,
            &[("0900", "490001000000"), ("0908", "490B0200120025")],
        );
        assert_eq!(ignition_cycles(&mut car, &link(&[])).unwrap(), None);
        assert!(!car.log.contains(&"090B".to_string()));
    }

    #[test]
    fn inspection_uses_trip_counters_only_from_the_same_unit() {
        let mut car = Car::on(
            ENGINE,
            &[
                ("0131A6D6", "413100FAA6000186A0D6000A"),
                ("0131A6", "413100FAA6000186A0"),
                ("01A6", "41A6000186A0"),
            ],
        );
        let mut connection = link(&[0x31, 0xa6, 0xd6]);
        let values = inspection_counters(&mut car, &mut connection).unwrap();
        assert_eq!(values.odometer_km, Some(10000.0));
        assert_eq!(values.distance_since_clear_km, Some(250.0));
        assert_eq!(values.trips_since_clear, Some(10.0));

        connection.profiles.get_mut("7E0").unwrap().pids[0].pop();
        connection.profiles.insert(
            "7E1",
            Capabilities {
                pids: [vec![0xd6], vec![]],
                ..Default::default()
            },
        );
        let values = inspection_counters(&mut car, &mut connection).unwrap();
        assert_eq!(values.odometer_km, Some(10000.0));
        assert_eq!(values.distance_since_clear_km, Some(250.0));
        assert_eq!(values.trips_since_clear, None);
    }

    #[test]
    fn inspection_reads_lifetime_hours_and_each_odometer_and_keeps_frozen_conditions_together() {
        let mut car = Car::on(
            ENGINE,
            &[
                (
                    "013031427FA6",
                    "41300B31007B4236B07F0100001C200000000000000000A6000186A0",
                ),
                ("020200", "4202000420"),
                ("020C00", "420C001F40"),
                ("020D00", "420D0128"),
                ("020500", "42050078"),
            ],
        )
        .with("7E1", &[("01A6", "41A60001870A"), ("020200", "4202000000")]);
        let mut connection = link(&[0x30, 0x31, 0x42, 0x7f, 0xa6]);
        connection.profiles.insert(
            "7E1",
            Capabilities {
                pids: [vec![0xa6], vec![]],
                ..Default::default()
            },
        );
        let counters = inspection_counters(&mut car, &mut connection).unwrap();
        let hours = counters.engine_hours.unwrap();
        assert_eq!((hours.ecu, hours.value), ("7E0", 2.0));
        assert_eq!(counters.distance_since_clear_km, Some(123.0));
        assert_eq!(counters.warmups, Some(11.0));
        assert_eq!(counters.odometer_km, Some(10000.0));
        assert_eq!(counters.odometers["7E1"], 10010.6);
        assert_eq!(counters.frames.len(), 1);
        let frame = &counters.frames[0];
        assert_eq!((frame.ecu, frame.code.as_str()), ("7E0", "P0420"));
        assert_eq!(frame.rpm, Some(2000.0));
        assert_eq!(frame.coolant_c, Some(80.0));
        assert_eq!(frame.speed_kmh, None);
    }

    #[test]
    fn inspection_respects_support_bits_and_decodes_composite_vehicle_health_records() {
        let mut car = Car::on(
            ENGINE,
            &[
                ("017F", "417F0000001C200000000000000000"),
                ("018B", "418B600000003C00C8"),
                ("01B9", "41B90FA00FBA"),
                ("01BE", "41BE00C80000000000000000"),
            ],
        );
        let counters = inspection_counters(&mut car, &mut link(&[0x7f, 0x8b, 0xb9, 0xbe])).unwrap();
        assert!(counters.engine_hours.is_none());
        assert_eq!(counters.regen_km, Some(200.0));
        assert_eq!(counters.regen_minutes, Some(60.0));
        assert_eq!(counters.traction_health, Some(80.0));
        assert_eq!(counters.cell_spread_mv, Some(26.0));
    }

    #[test]
    fn inspection_only_classifies_faults_when_the_latest_test_result_is_supported() {
        let mut car = Car::on(ENGINE, &[("19020C", "59020C01020308")]);
        reach(&mut car, ENGINE.0, ELEVEN_BIT[0]).unwrap();
        let codes = uds_codes(&mut car, ENGINE.1, ProbeTiming::Normal).unwrap();
        assert_eq!(codes[0].test_failed, None);
        let mut car = Car::on(ENGINE, &[("19020C", "59020D0102030804050609")]);
        reach(&mut car, ENGINE.0, ELEVEN_BIT[0]).unwrap();
        let codes = uds_codes(&mut car, ENGINE.1, ProbeTiming::Normal).unwrap();
        assert_eq!(codes[0].test_failed, Some(false));
        assert_eq!(codes[1].test_failed, Some(true));
    }

    #[test]
    fn inspection_attributes_functional_mileage_and_trip_counts_to_the_engine() {
        let mut car = Car::on(
            (ENGINE.0, "7DF"),
            &[
                ("01A6", "41A6000186A0"),
                ("0131", "413100FA"),
                ("01D6", "41D6000A"),
            ],
        )
        .with("7E1", &[("01A6", "41A60001870A")]);
        let mut connection = link(&[]);
        connection.functional = true;
        connection.supported = vec![0xa6, 0x31, 0xd6];
        connection.profiles.insert(
            "7E1",
            Capabilities {
                pids: [vec![0xa6], vec![]],
                ..Default::default()
            },
        );
        let report = inspection_counters(&mut car, &mut connection).unwrap();
        assert_eq!(
            report.odometers,
            BTreeMap::from([("7E0", 10000.0), ("7E1", 10010.6)])
        );
        assert_eq!(report.distance_since_clear_km, Some(250.0));
        assert_eq!(report.trips_since_clear, Some(10.0));
        assert_eq!(
            &car.log[..4],
            ["can 7DF Some(Kbps500)", "0131", "01A6", "01D6"]
        );
        assert_eq!(
            car.log
                .iter()
                .filter(|line| line.starts_with("can 7DF "))
                .count(),
            1
        );
    }

    #[test]
    fn inspection_reads_physical_mileage_when_functional_mileage_is_unavailable() {
        for advertised in [false, true] {
            let mut car = Car::on((ENGINE.0, "7DF"), &[("01A6", "41A6FFFFFFFF")])
                .with("7E0", &[("01A6", "41A6000186A0")]);
            let mut connection = link(&[0xa6]);
            connection.functional = true;
            if !advertised {
                connection.supported.clear();
            }
            let report = inspection_counters(&mut car, &mut connection).unwrap();
            assert_eq!(report.odometers, BTreeMap::from([("7E0", 10000.0)]));
        }
    }

    #[test]
    fn inspection_discards_saturated_counters() {
        let mut car = Car::on(ENGINE, &[("0131A6D6", "4131FFFFA6FFFFFFFFD6FFFF")]);
        let values = inspection_counters(&mut car, &mut link(&[0x31, 0xa6, 0xd6])).unwrap();
        assert_eq!(values.odometer_km, None);
        assert_eq!(values.distance_since_clear_km, None);
        assert_eq!(values.trips_since_clear, None);
    }

    #[test]
    fn prioritizes_known_responders_and_retains_conflicting_vins() {
        let mut car = Car::on(
            ENGINE,
            &[
                ("0100", "410000100000"),
                ("22F190", "62F1905A5A5A5445535430303030303030303032"),
            ],
        )
        .with(
            "7E1",
            &[
                ("0100", "410080000000"),
                // This ECU answers VIN directly without a Mode 09 bitmap.
                ("0902", "4902015A5A5A5445535430303030303030303031"),
                ("0900", "490014400000"),
                ("090A", "490A01414243442D546573742020202020202020202020"),
                ("0904", "4904014142434445464748494A4B4C4D4E4F50"),
                ("0906", "49060101020304"),
                // A response echoing a different DID must not populate the software version.
                ("22F189", "62F188313233"),
            ],
        );
        let link = connect(&mut car, None).unwrap();
        car.log.clear();
        let mut updates = Vec::new();
        let (information, _) = vehicle_information(
            &mut car,
            &link,
            Instant::now() + identification::READ_BUDGET,
            &mut |info| updates.push(info.clone()),
        )
        .unwrap();
        assert_eq!(updates[0].uds[0].vin.as_deref(), Some("ZZZTEST0000000002"));
        assert!(updates[0].obd.is_empty());
        assert_eq!(updates[1].obd[0].vin.as_deref(), Some("ZZZTEST0000000001"));
        assert_eq!(updates[1].uds[0].vin, updates[0].uds[0].vin);
        let before_verification = updates
            .iter()
            .find(|update| {
                update.obd.first().is_some_and(|row| {
                    !row.calibration_ids.is_empty()
                        && row.calibration_verification_numbers.is_empty()
                })
            })
            .unwrap();
        assert_eq!(
            before_verification.obd[0].ecu_name.as_deref(),
            Some("ABCD - Test")
        );
        assert_eq!(before_verification.uds[0].vin, updates[0].uds[0].vin);
        assert_eq!(
            information.obd[0].calibration_verification_numbers,
            ["01020304"]
        );
        assert_eq!(
            &car.log[..5],
            [
                "can 7E0 Some(Kbps500)",
                "0902",
                "22F190",
                "can 7E1 Some(Kbps500)",
                "0902"
            ]
        );
        // The other candidate addresses stayed silent during discovery.
        assert!(
            car.log
                .iter()
                .filter(|entry| entry.starts_with("can "))
                .all(|entry| { entry.starts_with("can 7E0 ") || entry.starts_with("can 7E1 ") })
        );
        assert_eq!(information.obd[0].ecu, "7E1");
        assert_eq!(information.obd[0].vin.as_deref(), Some("ZZZTEST0000000001"));
        assert_eq!(information.uds.len(), 1);
        assert_eq!(information.uds[0].ecu, "7E0");
        assert_eq!(information.uds[0].vin.as_deref(), Some("ZZZTEST0000000002"));
        assert!(!car.log.iter().any(|request| request == "22F1A0"));

        car.log.clear();
        let (expired, _) =
            vehicle_information(&mut car, &link, Instant::now(), &mut |_| panic!("expired"))
                .unwrap();
        assert!(car.log.is_empty());
        assert!(expired.obd.is_empty() && expired.uds.is_empty());
    }

    #[test]
    fn learns_optional_bank_lengths_before_batching_with_speed() {
        let mut car = Car::on(ENGINE, &[("0106", "4106800D"), ("01060D", "4106800D0D32")]);
        let mut link = link(&[6, 13]);
        assert_eq!(link.signals(&mut car, &[6, 13]).unwrap().len(), 3);
        let values = read(&mut car, &mut link, &[6, 0x106, 13]).unwrap();
        assert_eq!(values[&0x106], -89.84375);
        assert_eq!(values[&13], 50.);
        assert_eq!(car.log.last().unwrap(), "01060D");
    }

    #[test]
    fn offers_only_present_sensors_and_does_not_cache_the_reading() {
        let mut car = Car::on(ENGINE, &[("0167", "4167020078"), ("0101", "410181084040")]);
        let mut link = link(&[1, 0x67]);
        let signals = link.signals(&mut car, &[1, 0x67]).unwrap();
        assert_eq!(
            signals.iter().map(|p| p.id).collect::<Vec<_>>(),
            [1, 0x101, 0x1101, 0x167]
        );
        let probes = car.log.len();
        assert_eq!(link.signals(&mut car, &[1, 0x67]).unwrap(), signals);
        assert_eq!(car.log.len(), probes);
        assert_eq!(read(&mut car, &mut link, &[0x167]).unwrap()[&0x167], 80.);
        assert_eq!(car.log.last().unwrap(), "0167");
    }

    #[test]
    fn decodes_signed_values_and_optional_fields_without_shifting_the_next_pid() {
        let decode = |reply: &[u8], uds, ids: &[u8]| -> Result<BTreeMap<u16, f64>, elm::Error> {
            let data = parse(reply, uds, ids)?;
            let mut values = BTreeMap::new();
            for (id, bytes) in data {
                for p in record(id).unwrap().1 {
                    if let Some(value) = p.decode(&bytes) {
                        values.insert(p.id, value);
                    }
                }
            }
            Ok(values)
        };
        let values = decode(
            &[0x41, 0x32, 0xff, 0xfc, 0x24, 0x80, 0, 0x40, 0, 0x0d, 50],
            false,
            &[0x32, 0x24, 13],
        )
        .unwrap();
        assert_eq!(values[&0x32], -1.);
        assert_eq!(values[&0x24], 1.);
        assert_eq!(values[&0x124], 2.);
        assert_eq!(values[&13], 50.);
        let values = decode(&[0x62, 0xf4, 0x67, 2, 0, 100], true, &[0x67]).unwrap();
        assert_eq!(values, BTreeMap::from([(0x167, 60.)]));
        assert!(parse(&[0x41, 0x67, 2, 0], false, &[0x67]).is_err());
        let values = decode(&[0x41, 0x14, 50, 255], false, &[0x14]).unwrap();
        assert_eq!(values, BTreeMap::from([(0x14, 0.25)]));
    }

    #[test]
    fn uses_the_second_responder_for_values_only_it_advertises() {
        let mut car = Car::on(ENGINE, &[("0100", "410000100000"), ("010C", "410C1000")]).with(
            "7E1",
            &[("22F400", "62F40000080000"), ("22F40D", "62F40D23")],
        );
        let mut link = connect(&mut car, None).unwrap();
        assert_eq!(link.dashboard_ids(&mut car, None).unwrap(), [12, 13]);
        assert_eq!(
            read(&mut car, &mut link, &[12, 13]).unwrap(),
            BTreeMap::from([(12, 1024.), (13, 35.)])
        );
    }

    #[test]
    fn keeps_engine_readings_when_routing_to_the_second_responder_fails() {
        let mut car = Car::on(ENGINE, &[("0100", "410000100000"), ("010C", "410C1000")]).with(
            "7E1",
            &[("22F400", "62F40000080000"), ("22F40D", "62F40D23")],
        );
        let mut link = connect(&mut car, None).unwrap();
        car.log.clear();
        car.route_failure = Some(("7E1", elm::Error::Adapter("CAN ERROR".into())));
        assert_eq!(
            read(&mut car, &mut link, &[12, 13]).unwrap(),
            BTreeMap::from([(12, 1024.)])
        );
        assert_eq!(
            car.log,
            ["can 7E0 Some(Kbps500)", "010C", "can 7E1 Some(Kbps500)"]
        );

        car.route_failure = Some(("7E1", elm::Error::Desynchronized));
        assert!(matches!(
            read(&mut car, &mut link, &[12, 13]),
            Err(elm::Error::Desynchronized)
        ));
    }

    #[test]
    fn decodes_with_the_standard_formulas() {
        let value = |id, data: &[u8]| find(id).unwrap().decode(data).unwrap();
        assert_eq!(value(0x0C, &[0x1A, 0xF8]), 1726.0);
        assert_eq!(value(0x05, &[0x7B]), 83.0);
        assert_eq!(value(0x42, &[0x37, 0x6E]), 14.19);
        assert_eq!(value(0x06, &[0x80]), 0.0);
        assert_eq!(value(0x1F, &[0x0E, 0x10]), 3600.0);
        assert_eq!(value(0x31, &[0x01, 0x2C]), 300.0);
        assert_eq!(value(0xA6, &[0, 1, 0x86, 0xA5]), 10000.5);
        assert_eq!(value(0x5E, &[0x00, 0x50]), 4.0);
    }

    #[test]
    fn probes_both_protocols_before_following_the_first_bitmap() {
        let mut car = Car::on(
            ENGINE,
            &[
                ("0100", "410000180001"),
                ("0120", "412000000000"),
                ("22F400", "62F40080000000"),
            ],
        );
        let link = connect(&mut car, None).unwrap();
        assert_eq!(
            &car.log[..4],
            ["can 7E0 Some(Kbps500)", "0100", "22F400", "0120"]
        );
        assert_eq!(link.supported, [1, 12, 13, 32]);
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
    fn functional_discovery_reads_only_single_frame_engine_data() {
        // The engine ignores physical requests. A long record cannot safely
        // use functional ISO-TP flow control, even when advertised.
        let mut car = Car::on(
            (ENGINE.0, "7DF"),
            &[
                ("0100", "410000180001"),
                ("0120", "412000000001"),
                ("0140", "414000000001"),
                ("0160", "416000000002"),
                ("010C", "410C1770"),
                ("010D", "410D32"),
            ],
        );
        let mut link = connect(&mut car, None).unwrap();
        assert_eq!(link.dashboard_ids(&mut car, None).unwrap(), [12, 13]);
        car.log.clear();
        let values = read(&mut car, &mut link, &[12, 13]).unwrap();
        assert_eq!(values, BTreeMap::from([(12, 1500.), (13, 50.)]));
        assert_eq!(car.log, ["can 7DF Some(Kbps500)", "010C", "010D"]);
        assert!(!link.ecus.iter().any(|ecu| ecu.request_id == "7DF"));
        car.log.clear();
        let _ = read_faults(&mut car, &mut link, None, ProbeTiming::Normal);
        assert!(!car.log.iter().any(|line| line.contains("7DF")));
    }

    #[test]
    fn finds_the_bus_the_engine_answers_on() {
        let mut car = Car::on(
            (CanBitRate::Kbps250, "18DA10F1"),
            &[("0100", "410000180000")],
        );
        let link = connect(&mut car, None).unwrap();
        assert_eq!(
            (link.rate, link.source),
            (CanBitRate::Kbps250, ecu("18DA10F1", "18DAF110"))
        );
        assert_eq!(link.supported, [0x0C, 0x0D]);
        assert_eq!(car.log.iter().filter(|s| s.contains("Kbps500")).count(), 1);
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
        assert!(connect(&mut car, None).is_err());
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
        let values = read(&mut car, &mut link(&supported), &asked).unwrap();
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
    fn clears_only_confirmed_responders_without_identity_probes() {
        let replies = [("0100", "410000080000"), ("03", "4300"), ("04", "44")];
        let mut session =
            crate::session::Session::new(Car::on(ENGINE, &replies).with("7E1", &replies));
        session.expert = true;
        let preview = session.obd_faults().unwrap();
        assert_eq!(preview.targets, ["7E0", "7E1"]);
        assert!(!preview.confirmation.is_empty());
        let (results, lost) = session.clear_obd(&preview.confirmation).unwrap();
        assert!(!lost);
        assert_eq!(results.len(), 2);
        session.run_on_adapter(|car| {
            assert!(
                !car.log
                    .iter()
                    .any(|r| matches!(r.as_str(), "0902" | "0904" | "22F190"))
            )
        });
        assert!(
            results
                .iter()
                .all(|r| matches!(r.outcome, Outcome::Cleared))
        );
        assert!(session.clear_obd(&preview.confirmation).is_err());
    }

    #[test]
    fn rediscovery_after_replacement_uses_only_the_new_car() {
        let mut session = crate::session::Session::new(Car::on(
            ENGINE,
            &[("0100", "410000080000"), ("010D", "410D32"), ("03", "4300")],
        ));
        let preview = session.obd_faults().unwrap();
        assert_eq!(preview.targets, ["7E0"]);
        assert_eq!(session.obd_read(&[13]).unwrap().0[&13], 50.);
        session
            .replace_adapter(Car::on(
                (CanBitRate::Kbps250, "7E2"),
                &[
                    ("0100", "410000100000"),
                    ("010C", "410C1000"),
                    ("03", "4300"),
                ],
            ))
            .unwrap();
        session.expert = true;
        assert!(session.clear_obd(&preview.confirmation).is_err());
        let (values, elapsed) = session.obd_read(&[12, 13]).unwrap();
        assert_eq!(values, BTreeMap::from([(12, 1024.)]));
        assert!(elapsed.is_none());
        assert_eq!(session.obd_faults().unwrap().targets, ["7E2"]);
    }

    #[test]
    fn a_failed_read_breaks_the_sampling_interval() {
        let car = Car::on(ENGINE, &[("0100", "410000180000"), ("010D", "410D20")]);
        let mut session = crate::session::Session::new(car);
        assert!(session.obd_read(&[13]).unwrap().1.is_none());
        assert!(session.obd_read(&[13]).unwrap().1.is_some());
        assert!(session.obd_read(&[12]).is_err());
        assert!(session.obd_read(&[13]).unwrap().1.is_none());
    }

    #[test]
    fn one_suzuki_choice_handles_both_block_lengths() {
        for len in [146, 210] {
            let mut block = suzuki_dashboard_block().to_vec();
            block.resize(len, 0xff);
            block[6] = 1; // Different unused region, request manual identification.
            block[66] = 51;
            block[101] = 153;
            let reply = hex::upper(&block).leak();
            let mut car = Car::on(ENGINE, &[("1800FF00", "5800"), ("2100", reply)]);
            let mut link = connect(&mut car, None).unwrap();
            assert!(link.dashboard_ids(&mut car, None).unwrap().is_empty());
            assert_eq!(link.dashboard_manufacturers(), [Manufacturer::Suzuki]);
            let ids = link
                .dashboard_ids(&mut car, Some(Manufacturer::Suzuki))
                .unwrap();
            assert!(ids.contains(&0x2f));
            let sample = read(&mut car, &mut link, &[0x11, 0x2f]).unwrap();
            assert!((sample[&0x11] - 20.).abs() < 1e-9);
            assert!((sample[&0x2f] - 60.).abs() < 1e-9);
        }
    }

    #[test]
    fn suzuki_requires_rpm_and_voltage_before_accepting_group_one() {
        for range in [12..14, 28..30] {
            let mut data = [0; 30];
            data[..2].copy_from_slice(&[0x61, 1]);
            data[28..].copy_from_slice(&13000u16.to_be_bytes());
            data[range].fill(0xff);
            let mut car = Car::on(
                ENGINE,
                &[("1800FF00", "5800"), ("2101", hex::upper(&data).leak())],
            );
            let mut link = connect(&mut car, None).unwrap();
            assert!(
                link.dashboard_ids(&mut car, Some(Manufacturer::Suzuki))
                    .is_err()
            );
            assert!(!car.log.iter().any(|q| q == "2182"));
        }
    }

    #[test]
    fn suzuki_recovers_missing_group_fields_without_reconnecting() {
        let mut engine = [0; 30];
        engine[..2].copy_from_slice(&[0x61, 1]);
        engine[11..15].copy_from_slice(&[100, 0x05, 0xdc, 42]);
        engine[28..].copy_from_slice(&13000u16.to_be_bytes());
        let good: &'static str = hex::upper(&engine).leak();
        let mut oil = [0; 32];
        oil[..2].copy_from_slice(&[0x61, 0x51]);
        oil[11] = 0xff;
        let mut car = Car::on(
            ENGINE,
            &[
                ("1800FF00", "5800"),
                ("2101", good),
                ("2151", hex::upper(&oil).leak()),
                ("2182", "6182FFFF6900"),
                ("2105", "610500000FA0138800"),
            ],
        );
        let mut link = connect(&mut car, None).unwrap();
        let ids = link
            .dashboard_ids(&mut car, Some(Manufacturer::Suzuki))
            .unwrap();
        assert!(ids.contains(&0x5c) && ids.contains(&0xf2) && ids.contains(&0xf3));
        assert!(!ids.contains(&0x3c));
        let wanted = [5, 12, 13, 66, 0x5c, 0xf2, 0xf3];
        let first = read(&mut car, &mut link, &wanted).unwrap();
        assert_eq!(first[&12], 1500.);
        assert!(!first.contains_key(&0xf2) && !first.contains_key(&0x5c));
        engine[12..14].fill(255);
        engine[28..].fill(255);
        oil[11] = 120;
        car = car.with(
            "7E0",
            &[
                ("2101", hex::upper(&engine).leak()),
                ("2151", hex::upper(&oil).leak()),
                ("2182", "61826A006900"),
            ],
        );
        assert_eq!(
            read(&mut car, &mut link, &wanted).unwrap(),
            BTreeMap::from([(5, 60.), (13, 42.), (0x5c, 80.), (0xf2, 66.), (0xf3, 65.)])
        );
        car = car.with("7E0", &[("2101", good), ("2182", "61826A00690000")]);
        let last = read(&mut car, &mut link, &wanted).unwrap();
        assert_eq!((last[&12], last[&66]), (1500., 13.));
        assert!(!last.contains_key(&0xf2));
    }

    fn long_suzuki_block() -> Vec<u8> {
        let mut block = vec![0xff; 210];
        block[..2].copy_from_slice(&[0x61, 0]);
        block[2..6].copy_from_slice(&[0, 1, 2, 0]);
        block[37..39].copy_from_slice(&6000u16.to_be_bytes());
        block[42..47].copy_from_slice(&[30, 40, 119, 70, 96]);
        block[99..101].copy_from_slice(&13000u16.to_be_bytes());
        block
    }

    #[test]
    fn suzuki_uses_the_long_block_when_smaller_groups_are_unsupported() {
        let reply = hex::upper(&long_suzuki_block()).leak();
        let mut car = Car::on(
            ENGINE,
            &[
                ("0100", "7F0111"),
                ("22F400", "7F2211"),
                ("1800FF00", "5800"),
                ("2100", reply),
                ("2101", "7F2131"),
            ],
        );
        let mut link = connect(&mut car, None).unwrap();
        let ids = link.dashboard_ids(&mut car, None).unwrap();
        assert!(ids.contains(&12) && ids.contains(&13) && ids.contains(&0x2f));
        car.log.clear();
        assert_eq!(
            read(&mut car, &mut link, &[5, 12, 13, 66]).unwrap(),
            BTreeMap::from([(5, 79.), (12, 1500.), (13, 30.), (66, 13.)])
        );
        assert_eq!(car.log, ["can 7E0 Some(Kbps500)", "2100"]);
        let wrong = hex::upper(&suzuki_dashboard_block()).leak();
        car = car.with("7E0", &[("2100", wrong)]);
        assert!(read(&mut car, &mut link, &[12]).is_err());
    }

    #[test]
    fn suzuki_groups_poll_once_each_and_tolerate_an_optional_dropout() {
        let mut small = vec![0; 30];
        small[..2].copy_from_slice(&[0x61, 1]);
        small[10..15].copy_from_slice(&[96, 120, 0x05, 0xdc, 50]);
        small[28..30].copy_from_slice(&13750u16.to_be_bytes());
        let block: &'static str = hex::upper(&small).leak();
        let mut car = Car::on(
            ENGINE,
            &[
                ("1800FF00", "5800"),
                ("2101", block),
                ("2103", "6103000080904080"),
                ("2105", "610500000FA01388"),
                ("2182", "618269006A00"),
                ("2185", "61850480"),
                ("2104", "610300"),
            ],
        );
        let mut link = connect(&mut car, None).unwrap();
        let ids = link
            .dashboard_ids(&mut car, Some(Manufacturer::Suzuki))
            .unwrap();
        assert!(ids.contains(&0x06) && !ids.contains(&0x15));
        let gauges = link.signals(&mut car, &ids).unwrap();
        assert_eq!(gauges.len(), ids.len());
        car.log.clear();
        let values = read(&mut car, &mut link, &[12, 13, 66, 0x3c, 0xf2, 0xa4]).unwrap();
        assert_eq!(
            values,
            BTreeMap::from([
                (12, 1500.),
                (13, 50.),
                (66, 13.75),
                (0x3c, 360.),
                (0xf2, 65.),
                (0xa4, 4.)
            ])
        );
        assert_eq!(
            car.log,
            ["can 7E0 Some(Kbps500)", "2101", "2105", "2182", "2185"]
        );
        car = car.with("7E0", &[("2101", block), ("2105", "610500")]);
        assert_eq!(
            read(&mut car, &mut link, &[13, 0x3c]).unwrap(),
            BTreeMap::from([(13, 50.)])
        );
    }

    fn suzuki_dashboard_block() -> [u8; 146] {
        let mut block = [0xff; 146];
        block[..2].copy_from_slice(&[0x61, 0]);
        block[37..39].copy_from_slice(&6000u16.to_be_bytes());
        block[42..47].copy_from_slice(&[32, 35, 118, 65, 96]);
        block[99..101].copy_from_slice(&13250u16.to_be_bytes());
        block
    }

    #[test]
    fn recognizes_suzuki_layout_automatically_after_fault_discovery() {
        let reply: &'static str = hex::upper(&suzuki_dashboard_block()).leak();
        let car = Car::on(ENGINE, &[("1800FF00", "5800"), ("2100", reply)]);
        let mut session = crate::session::Session::new(car);
        session.obd_faults().unwrap();
        assert_eq!(session.obd_pids().unwrap(), suzuki::block_ids());
        assert!(session.dashboard_manufacturers().is_empty());
        assert_eq!(
            session.obd_read(&[12, 13, 66]).unwrap().0,
            BTreeMap::from([(12, 1500.), (13, 32.), (66, 13.25)])
        );
        assert!(session.obd_faults().unwrap().targets.is_empty());
    }

    #[test]
    fn suzuki_prefers_a_valid_reading_then_the_block_for_shared_fields() {
        let mut block = suzuki_dashboard_block();
        // Both trims are missing in the block. Only the long-term trim
        // is available in group 03 at discovery.
        let group = "61030000FF908000";
        let mut car = Car::on(
            ENGINE,
            &[
                ("1800FF00", "5800"),
                ("2100", hex::upper(&block).leak()),
                ("2103", group),
            ],
        );
        let mut link = connect(&mut car, None).unwrap();
        link.dashboard_ids(&mut car, None).unwrap();
        let trims = [0x06, 0x07];
        assert_eq!(
            read(&mut car, &mut link, &trims).unwrap(),
            BTreeMap::from([(7, 12.5)])
        );

        block[19] = 96;
        car = car.with(
            "7E0",
            &[("2100", hex::upper(&block).leak()), ("2103", group)],
        );
        assert_eq!(
            read(&mut car, &mut link, &trims).unwrap(),
            BTreeMap::from([(6, -25.), (7, 12.5)])
        );
    }

    #[test]
    fn offers_suzuki_fields_that_only_appear_in_later_samples() {
        let mut block = suzuki_dashboard_block();
        let first: &'static str = hex::upper(&block).leak();
        let mut car = Car::on(ENGINE, &[("1800FF00", "5800"), ("2100", first)]);
        let mut link = connect(&mut car, None).unwrap();
        let ids = link.dashboard_ids(&mut car, None).unwrap();
        assert!(ids.contains(&0x2F));
        assert!(
            !read(&mut car, &mut link, &[0x2F])
                .unwrap()
                .contains_key(&0x2F)
        );

        block[101] = 153;
        let later: &'static str = hex::upper(&block).leak();
        car = car.with("7E0", &[("2100", later)]);
        assert!((read(&mut car, &mut link, &[0x2F]).unwrap()[&0x2F] - 60.0).abs() < 1e-9);
        assert_eq!(link.dashboard_ids(&mut car, None).unwrap(), ids);
    }

    #[test]
    fn selects_the_manufacturer_when_a_layout_is_ambiguous() {
        let mut block = suzuki_dashboard_block();
        block[2] = 0;
        let reply: &'static str = hex::upper(&block).leak();
        let car = || Car::on(ENGINE, &[("1800FF00", "5800"), ("2100", reply)]);
        let mut session = crate::session::Session::new(car());
        let generation = session.generation();
        assert!(session.obd_pids().unwrap().is_empty());
        assert_eq!(session.dashboard_manufacturers(), [Manufacturer::Suzuki]);
        assert_eq!(
            session
                .select_dashboard_manufacturer(generation, Manufacturer::Suzuki)
                .unwrap(),
            suzuki::block_ids()
        );
        session.replace_adapter(car()).unwrap();
        assert!(session.obd_pids().unwrap().is_empty());
        assert!(
            session
                .select_dashboard_manufacturer(generation, Manufacturer::Suzuki)
                .is_err()
        );
        assert!(session.obd_read(&[12]).is_err());
    }

    #[test]
    fn propagates_a_lost_connection_during_automatic_dashboard_detection() {
        let mut session =
            crate::session::Session::new(Car::on(ENGINE, &[("1800FF00", "5800"), ("2100", "?")]));
        assert!(matches!(
            session.obd_pids(),
            Err(crate::session::Error::Adapter(elm::Error::Configuration(_)))
        ));
    }

    #[test]
    fn reads_the_standard_oxygen_sensor_without_requesting_a_suzuki_block() {
        let mut car = Car::on(ENGINE, &[("0100", "410000100800"), ("0115", "41156480")]);
        // The standard bitmap has engine speed and PID 15, whose generic
        // response would be a different layout from the Suzuki voltage field.
        let mut link = connect(&mut car, None).unwrap();
        assert_eq!(link.supported, [0x0c, 0x15]);
        assert_eq!(link.dashboard_ids(&mut car, None).unwrap(), [0x0c, 0x15]);
        assert_eq!(
            read(&mut car, &mut link, &[0x15, 0x115]).unwrap(),
            BTreeMap::from([(0x15, 0.5), (0x115, 0.)])
        );
        assert!(!car.log.iter().any(|r| r == "2100"));
    }

    #[test]
    fn decodes_suzuki_sensors_and_omits_unavailable_bytes() {
        let mut block = [0xff; 146];
        block[..2].copy_from_slice(&[0x61, 0]);
        for (offset, byte) in [
            (19, 160),
            (20, 96),
            (23, 144),
            (29, 150),
            (42, 72),
            (43, 50),
            (44, 120),
            (45, 70),
            (46, 100),
            (66, 51),
            (76, 50),
            (77, 150),
            (101, 153),
        ] {
            block[offset] = byte;
        }
        block[25..27].copy_from_slice(&2750u16.to_be_bytes());
        block[37..39].copy_from_slice(&8000u16.to_be_bytes());
        block[99..101].copy_from_slice(&14250u16.to_be_bytes());
        let expected = [
            (0x05, 80.),
            (0x06, 25.),
            (0x07, -25.),
            (0x0b, 50.),
            (0x0c, 2000.),
            (0x0d, 72.),
            (0x0e, 11.),
            (0x0f, 30.),
            (0x11, 20.),
            (0x14, 0.25),
            (0x15, 0.75),
            (0x2f, 60.),
            (0x33, 100.),
            (0x42, 14.25),
            (0xf0, 2.75),
            (0xf1, 12.5),
        ];
        let values = suzuki::block_values(&block).unwrap();
        assert_eq!(values.len(), expected.len());
        for (id, value) in expected {
            assert!((values[&id] - value).abs() < 1e-9, "PID {id:02X}");
        }

        block[25..27].fill(0xff);
        block[44] = 0xff;
        let values = suzuki::block_values(&block).unwrap();
        assert!(!values.contains_key(&0xf0));
        assert!(!values.contains_key(&0x05));
        assert_eq!(values[&0x0c], 2000.);
    }

    #[test]
    fn refuses_wrong_suzuki_layout_and_out_of_range_values() {
        let mut block = [0xff; 146];
        block[..2].copy_from_slice(&[0x61, 0]);
        assert!(suzuki::block_values(&block).is_err());
        block[37..39].fill(0);
        block[99..101].copy_from_slice(&12000u16.to_be_bytes());
        assert_eq!(suzuki::block_values(&block).unwrap()[&12], 0.);
        assert!(suzuki::block_values(&block[..145]).is_err());
        block[1] = 1;
        assert!(suzuki::block_values(&block).is_err());
        let mut car = Car::on(ENGINE, &[("0100", "410000180000"), ("1800FF00", "5800")]);
        let mut link = connect(&mut car, None).unwrap();
        assert!(
            link.dashboard_ids(&mut car, Some(Manufacturer::Suzuki))
                .is_err()
        );
        assert!(!car.log.iter().any(|r| r == "2100"));
    }

    #[test]
    fn discovers_kwp_once_and_refreshes_faults_without_enabling_clear() {
        let mut car = Car::on(
            ENGINE,
            &[
                ("0100", "7F0111"),
                ("22F400", "7F2211"),
                ("1800FF00", "5800"),
            ],
        );
        let (mut link, first) = discover(&mut car, None, true).unwrap();
        let report = first.unwrap();
        assert_eq!(report.readiness[0].protocols, [Protocol::Kwp2000]);
        assert_eq!(report.readiness[0].lamp, None);
        assert!(report.kwp_codes.is_empty());
        assert!(report.targets.is_empty());
        assert_eq!(
            &car.log[..4],
            ["can 7E0 Some(Kbps500)", "0100", "22F400", "1800FF00"]
        );
        assert!(car.log[4].starts_with("can 7E1"));
        car = car.with("7E0", &[("1800FF00", "5802ABCD80123403")]);
        car.log.clear();
        let next = faults(&mut car, &mut link).unwrap();
        assert_eq!(car.log[1], "1800FF00");
        assert_eq!(next.kwp_codes.len(), 2);
        assert_eq!(next.kwp_codes[0].code, "ABCD");
        assert_eq!(next.kwp_codes[1].status, 3);
        assert!(next.targets.is_empty());
        assert!(!car.log.iter().any(|cmd| cmd == "04"));
    }

    #[test]
    fn refresh_replaces_stale_kwp_capability_with_the_responding_service() {
        for (replies, status, protocol) in [
            (
                &[("03", "43010420")][..],
                Availability::Silent,
                Protocol::Obd,
            ),
            (
                &[("1800FF00", "7F1811"), ("19020C", "5902FF12345608")][..],
                Availability::Unsupported,
                Protocol::Uds,
            ),
        ] {
            let mut car = Car::on(ENGINE, &[("1800FF00", "5800")]);
            let mut link = connect(&mut car, None).unwrap();
            car = car.with("7E0", replies);
            car.log.clear();
            let report = faults(&mut car, &mut link).unwrap();
            assert_eq!(report.readiness[0].protocols, [protocol]);
            assert_eq!(report.codes.len(), 1);
            assert!(
                report
                    .services
                    .iter()
                    .any(|s| s.ecu == "7E0" && s.service == 0x18 && s.status == status)
            );
            assert_eq!(link.profiles["7E0"].services[&0x18], status);
            let next_ecu = car
                .log
                .iter()
                .position(|line| line.starts_with("can 7E1"))
                .unwrap();
            assert_eq!(&car.log[1..3], ["1800FF00", "03"]);
            assert_eq!(
                car.log[..next_ecu]
                    .iter()
                    .filter(|cmd| cmd.as_str() == "1800FF00")
                    .count(),
                1
            );
        }
    }

    #[test]
    fn refresh_stops_when_cached_kwp_read_loses_the_adapter() {
        let mut car = Car::on(ENGINE, &[("1800FF00", "5800")]);
        let mut link = connect(&mut car, None).unwrap();
        car = car.with("7E0", &[("1800FF00", "?")]);
        car.log.clear();
        assert!(matches!(
            faults(&mut car, &mut link),
            Err(elm::Error::Configuration(_))
        ));
        assert_eq!(car.log, ["can 7E0 Some(Kbps500)", "1800FF00"]);
    }

    #[test]
    fn validates_kwp_replies_and_propagates_lost_connections() {
        for bad in ["58", "58010000", "5800123456", "5900", "5802123400123400"] {
            assert!(
                kwp_codes(
                    &mut Car::on(ENGINE, &[("1800FF00", bad)]),
                    "7E0",
                    ProbeTiming::Normal
                )
                .is_err()
            );
        }
        let mut car = Car::on(
            ENGINE,
            &[("0100", "7F0111"), ("22F400", "7F2211"), ("1800FF00", "?")],
        );
        assert!(matches!(
            connect(&mut car, None),
            Err(elm::Error::Configuration(_))
        ));
    }

    #[test]
    fn finds_live_data_on_29_bit_can_after_an_11_bit_fault_responder() {
        let car = || {
            Car::on((ENGINE.0, "7E1"), &[("1800FF00", "5801A00110")]).with(
                "18DA10F1",
                &[("0100", "410000180000"), ("010C", "410C1000")],
            )
        };
        for faults_first in [false, true] {
            let mut session = crate::session::Session::new(car());
            if faults_first {
                assert_eq!(session.obd_faults().unwrap().kwp_codes[0].ecu, "7E1");
            }
            assert_eq!(session.obd_pids().unwrap(), [0x0C, 0x0D]);
            assert_eq!(session.obd_read(&[0x0C]).unwrap().0[&0x0C], 1024.);
            assert_eq!(session.obd_faults().unwrap().kwp_codes[0].ecu, "7E1");
        }
    }

    #[test]
    fn keeps_dashboard_pids_when_another_ecu_uses_kwp() {
        let mut car = Car::on(ENGINE, &[("0100", "410000180000"), ("03", "4300")])
            .with("7E1", &[("1800FF00", "5801A00110")]);
        let mut link = connect(&mut car, None).unwrap();
        assert_eq!(link.supported, [12, 13]);
        let report = faults(&mut car, &mut link).unwrap();
        assert_eq!(report.targets, ["7E0"]);
        assert_eq!(report.readiness[0].protocols, [Protocol::Obd]);
        assert_eq!(report.readiness[1].protocols, [Protocol::Kwp2000]);
        assert_eq!(report.kwp_codes[0].ecu, "7E1");
    }

    #[test]
    fn finds_dtc_only_responders_without_a_pid_source() {
        let car = Car::on((ENGINE.0, "7E3"), &[("03", "43010420")]);
        let mut session = crate::session::Session::new(car);
        let report = session.obd_faults().unwrap();
        assert_eq!(report.targets, ["7E3"]);
        assert_eq!(report.codes[0].code, "P0420");
        assert_eq!(session.readiness().unwrap()[0].lamp, None);
        assert!(session.obd_pids().unwrap().is_empty());
        assert!(session.obd_read(&[13]).is_err());
    }

    #[test]
    fn requires_positive_evidence_before_selecting_an_address_format() {
        let mut car = Car::on(ENGINE, &[("22F400", "7F2231"), ("03", "7F0311")])
            .with("18DA10F1", &[("0100", "410000180000")]);
        let (link, _) = discover(&mut car, None, true).unwrap();
        assert_eq!(link.source.request_id, "18DA10F1");
        let mut negative = Car::on(ENGINE, &[("0100", "7F0111"), ("03", "7F0311")]);
        assert!(discover(&mut negative, None, true).is_err());
        assert!(!negative.log.iter().any(|line| line.contains("Kbps250")));
    }

    #[test]
    fn refresh_finds_late_kwp_and_reuses_its_protocol() {
        let mut car = Car::on(ENGINE, &[("0100", "410000180000"), ("03", "4300")]);
        let (mut link, _) = discover(&mut car, None, true).unwrap();
        car = car.with("7E1", &[("1800FF00", "5801ABCD02")]);
        let report = faults(&mut car, &mut link).unwrap();
        assert_eq!(report.kwp_codes[0].ecu, "7E1");
        assert_eq!(report.targets, ["7E0"]);
        car.log.clear();
        let report = faults(&mut car, &mut link).unwrap();
        assert_eq!(report.readiness[1].protocols, [Protocol::Kwp2000]);
        let i = car
            .log
            .iter()
            .position(|line| line.starts_with("can 7E1"))
            .unwrap();
        assert_eq!(car.log[i + 1], "1800FF00");
        assert!(car.log[i + 2].starts_with("can 7E2"));
    }

    #[test]
    fn refresh_finds_an_ecu_that_woke_after_discovery() {
        let mut car = Car::on(ENGINE, &[("0100", "410000180000"), ("03", "4300")]);
        let mut link = connect(&mut car, None).unwrap();
        assert_eq!(faults(&mut car, &mut link).unwrap().targets, ["7E0"]);
        car = car.with("7E1", &[("03", "43010420")]);
        let fresh = faults(&mut car, &mut link).unwrap();
        assert_eq!(fresh.targets, ["7E0", "7E1"]);
        assert_eq!(fresh.codes[0].ecu, "7E1");
    }

    #[test]
    fn supplements_missing_fault_services_even_with_permanent_support() {
        let mut car = Car::on(
            ENGINE,
            &[
                ("03", "7F0311"),
                ("07", "7F0711"),
                ("0A", "4A00"),
                ("19020C", "5902FF12345608"),
            ],
        );
        let report = faults(&mut car, &mut link(&[])).unwrap();
        assert_eq!(report.codes[0].code, "1234-56");
        assert!(report.targets.is_empty());
    }

    #[test]
    fn keeps_good_values_when_a_single_pid_fails() {
        for failure in ["7F0122", "4105"] {
            let mut car = Car::on(
                ENGINE,
                &[
                    ("010C", "410C1000"),
                    ("010D", "410D32"),
                    ("0105", failure),
                    ("22F405", "62F40550"),
                ],
            );
            let mut link = link(&[5, 12, 13]);
            let values = read(&mut car, &mut link, &[5, 12, 13]).unwrap();
            assert_eq!(values, BTreeMap::from([(12, 1024.), (13, 50.)]));
            link.profiles.get_mut("7E0").unwrap().pids[1].push(5);
            assert_eq!(read(&mut car, &mut link, &[5, 12, 13]).unwrap()[&5], 40.);
        }
    }

    #[test]
    fn optional_probes_preserve_verified_capabilities() {
        for (reply, status) in [
            ("7F2222", Availability::Failed),
            ("62F400FF", Availability::Malformed),
        ] {
            let mut car = Car::on(ENGINE, &[("0100", "4100FF")]).with(
                "7E1",
                &[
                    ("0100", "410080180000"),
                    ("22F400", reply),
                    ("0101", "410100000000"),
                ],
            );
            let link = connect(&mut car, None).unwrap();
            assert!(link.supported.contains(&13));
            assert_eq!(link.profiles["7E1"].services[&READ_DATA], status);
            assert!(readiness(&mut car, &link).is_ok());
        }
    }

    #[test]
    fn reports_opposite_lamps_and_monitor_states_by_ecu() {
        let mut car = Car::on(
            ENGINE,
            &[("0100", "410080000000"), ("0101", "410100010000")],
        )
        .with("7E1", &[("0100", "410080000000"), ("0101", "410180110000")]);
        let mut link = connect(&mut car, None).unwrap();
        let rows = faults(&mut car, &mut link).unwrap().readiness;
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].ecu, rows[0].lamp, rows[0].monitors[0].ready),
            ("7E0", Some(false), true)
        );
        assert_eq!(
            (rows[1].ecu, rows[1].lamp, rows[1].monitors[0].ready),
            ("7E1", Some(true), false)
        );
    }

    #[test]
    fn finds_a_non_engine_responder() {
        let mut car = Car::on((ENGINE.0, "7E1"), &[("0100", "410000180000")]);
        assert_eq!(connect(&mut car, None).unwrap().source, ELEVEN_BIT[1]);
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
        let mut link = link(&[1]);
        let report = faults(&mut car, &mut link).unwrap();
        assert_eq!(report.readiness[0].lamp, Some(true));
        assert_eq!(report.targets, ["7E0", "7E1"]);
        assert_eq!(report.codes.len(), 2);
        assert!(report.codes[0].stored && report.codes[0].permanent);
        assert!(report.codes[1].pending);
        assert!(
            report.services.iter().any(|s| s.ecu == "7E1"
                && s.service == PERMANENT
                && s.status == Availability::Silent)
        );
        let monitors = readiness(&mut car, &link).unwrap().remove(0).monitors;
        assert_eq!(
            monitors
                .iter()
                .map(|m| (m.name, m.ready))
                .collect::<Vec<_>>(),
            [
                ("misfire", true),
                ("fuelSystem", false),
                ("catalyst", true),
                ("egr", false)
            ]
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
    fn reports_partial_clears_without_replaying_them() {
        for (reply, expected) in [("7F0422", Outcome::Refused), ("", Outcome::Unknown)] {
            let mut car = Car::on(ENGINE, &[("04", "44")]);
            if !reply.is_empty() {
                car = car.with("7E1", &[("04", reply)]);
            }
            let (result, _) = clear(&mut car, &link(&[]), &["7E0", "7E1", "7E2"]);
            assert_eq!(result[0].outcome, Outcome::Cleared);
            assert_eq!(result[1].outcome, expected);
            assert_eq!(
                result[2].outcome,
                if expected == Outcome::Unknown {
                    Outcome::NotAttempted
                } else {
                    Outcome::Unknown
                }
            );
            assert_eq!(
                car.log.iter().filter(|l| *l == "04").count(),
                if expected == Outcome::Unknown { 2 } else { 3 }
            );
        }
    }
    #[test]
    fn bitmap_only_responder_does_not_hide_conventional_faults_or_another_source() {
        let mut car = Car::on(ENGINE, &[("22F400", "62F40000000000"), ("03", "43010420")])
            .with("7E2", &[("0100", "410000180000")]);
        let mut link = connect(&mut car, None).unwrap();
        assert_eq!(link.source, ELEVEN_BIT[2]);
        assert_eq!(faults(&mut car, &mut link).unwrap().targets, ["7E0"]);
    }

    #[test]
    fn validates_batches_and_remembers_single_reads() {
        for bad in ["41", "410C01", "410D320D33", "410501", "7F0112"] {
            assert!(parse(&hex::parse(bad).unwrap(), false, &[12, 13]).is_err());
        }
        assert_eq!(
            parse(&hex::parse("410D320C1AF8").unwrap(), false, &[12, 13])
                .unwrap()
                .len(),
            2
        );
        assert!(parse(&[0x62, 13, 1], true, &[13]).is_err());
        for batch in ["410D32", "7F0112"] {
            let mut car = Car::on(
                ENGINE,
                &[("010C0D", batch), ("010C", "410C1AF8"), ("010D", "410D32")],
            );
            let mut link = link(&[12, 13]);
            for _ in 0..2 {
                assert_eq!(read(&mut car, &mut link, &[12, 13]).unwrap().len(), 2);
            }
            assert_eq!(car.log.iter().filter(|q| *q == "010C0D").count(), 1);
        }
    }
    #[test]
    fn learns_a_working_route_per_pid_and_falls_back_again_when_it_stops_answering() {
        let mut car = Car::on(
            ENGINE,
            &[
                ("0100", "410000180000"),
                ("22F400", "62F40000180000"),
                ("010C", "410C0FA0"),
                ("22F40D", "62F40D20"),
            ],
        );
        let mut link = connect(&mut car, None).unwrap();
        let first = read(&mut car, &mut link, &[12, 13]).unwrap();
        assert_eq!((first[&12], first[&13]), (1000.0, 32.0));
        assert!(car.log.iter().any(|q| q == "010D"));

        car.log.clear();
        car.ecus
            .get_mut("7E0")
            .unwrap()
            .insert("22F40D", "62F40D21");
        let next = read(&mut car, &mut link, &[12, 13]).unwrap();
        assert_eq!(next[&13], 33.0);
        assert_eq!(&car.log[1..], ["010C", "22F40D"]);

        car.log.clear();
        let replies = car.ecus.get_mut("7E0").unwrap();
        replies.remove("22F40D");
        replies.insert("010D", "410D22");
        for _ in 0..2 {
            assert_eq!(read(&mut car, &mut link, &[13]).unwrap()[&13], 34.0);
        }
        assert_eq!(car.log.iter().filter(|q| *q == "22F40D").count(), 1);
    }

    #[test]
    fn batches_learned_uds_reads_and_starts_fresh_on_a_new_link() {
        let mut car = Car::on(
            ENGINE,
            &[
                ("0100", "410000180000"),
                ("22F400", "62F40000180000"),
                ("22F40CF40D", "62F40C0FA0F40D20"),
            ],
        );
        let mut link = connect(&mut car, None).unwrap();
        for _ in 0..2 {
            car.log.clear();
            assert_eq!(read(&mut car, &mut link, &[12, 13]).unwrap().len(), 2);
        }
        assert_eq!(&car.log[1..], ["22F40CF40D"]);

        car.ecus
            .get_mut("7E0")
            .unwrap()
            .insert("010C0D", "410C0FA00D23");
        let mut fresh = connect(&mut car, None).unwrap();
        assert_eq!(read(&mut car, &mut fresh, &[12, 13]).unwrap()[&13], 35.0);
    }

    #[test]
    fn chooses_actual_services_per_ecu_and_keeps_raw_uds_identity() {
        let mut car = Car::on(
            ENGINE,
            &[
                ("0100", "410000180000"),
                ("22F400", "62F40000180000"),
                ("22F40D", "62F40D32"),
                ("03", "43010420"),
                ("07", "7F0711"),
                ("0A", "4A01"),
                ("19020C", "5902FF04201104"),
            ],
        )
        .with(
            "7E1",
            &[
                ("22F400", "62F40080000000"),
                ("19020C", "5902FF042000080420110412340001"),
            ],
        );
        let mut link = connect(&mut car, None).unwrap();
        assert_eq!(read(&mut car, &mut link, &[13]).unwrap()[&13], 50.0);
        let report = faults(&mut car, &mut link).unwrap();
        assert!(report.readiness.iter().all(|row| row.lamp.is_none()));
        assert_eq!(report.targets, ["7E0"]);
        assert_eq!(
            report
                .codes
                .iter()
                .map(|c| (c.code.as_str(), c.uds_status))
                .collect::<Vec<_>>(),
            [
                ("P0420", None),
                ("0420-11", Some(4)),
                ("0420-00", Some(8)),
                ("0420-11", Some(4))
            ]
        );
        assert_eq!(
            link.profiles["7E0"].services[&PERMANENT],
            Availability::Malformed
        );
        assert_eq!(
            link.profiles["7E0"].services[&PENDING],
            Availability::Unsupported
        );
        assert!(
            uds_codes(
                &mut Car::on(ENGINE, &[("19020C", "5902FF0420")]),
                "7E0",
                ProbeTiming::Normal
            )
            .is_err()
        );
    }
}
