//! OBD-II, the emissions diagnostics every recent car answers whatever its make:
//! service 01, current data, of ISO 15031-5 (SAE J1979), over CAN as ISO 15765-4
//! sets it up. Dashboards show these values, and the app's history adds them up.

use std::collections::BTreeMap;

use crate::elm::{self, CanBitRate};
use crate::hex;
use crate::session::Adapter;

/// Service 01: current data.
const CURRENT_DATA: u8 = 0x01;
/// ISO 15031-5 allows up to 6 PIDs a request: with the service, one CAN frame.
const PIDS_PER_REQUEST: usize = 6;

/// ISO 15765-4's buses in the order an ELM327 searches them, with the engine
/// ECU's physical request and reply IDs on each.
const BUSES: [(CanBitRate, &str, &str); 4] = [
    (CanBitRate::Kbps500, "7E0", "7E8"),
    (CanBitRate::Kbps500, "18DA10F1", "18DAF110"),
    (CanBitRate::Kbps250, "7E0", "7E8"),
    (CanBitRate::Kbps250, "18DA10F1", "18DAF110"),
];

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
    request_id: &'static str,
    response_id: &'static str,
    pub supported: Vec<u8>,
}

/// Finds the bus the engine ECU answers OBD requests on, trying each in turn,
/// and asks it which values it supports.
pub fn connect<A: Adapter + ?Sized>(adapter: &mut A) -> Result<Link, elm::Error> {
    for (rate, request_id, response_id) in BUSES {
        adapter.connect_can(request_id, request_id, response_id, Some(rate))?;
        match supported(adapter) {
            Ok(supported) => {
                return Ok(Link {
                    rate,
                    request_id,
                    response_id,
                    supported,
                });
            }
            Err(e @ elm::Error::Io(_)) => return Err(e),
            Err(_) => {}
        }
    }
    Err(elm::Error::Invalid(
        "no answer to OBD requests: is the ignition on?".into(),
    ))
}

/// The PIDs the connected ECU supports. Each 01 xx (xx = 00, 20, 40…) answers
/// with a bitmap of the next 32, whose last says whether the next block exists.
fn supported<A: Adapter + ?Sized>(adapter: &mut A) -> Result<Vec<u8>, elm::Error> {
    let mut supported = Vec::new();
    for block in (0..=0xE0u8).step_by(0x20) {
        let reply = adapter.request(&[CURRENT_DATA, block])?;
        let [0x41, echoed, a, b, c, d] = reply[..] else {
            return Err(unexpected(&reply));
        };
        if echoed != block {
            return Err(unexpected(&reply));
        }
        let bits = u32::from_be_bytes([a, b, c, d]);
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

/// Reads those of `pids` that the ECU supports, several to a request. Connects
/// to its bus first, as the adapter may have talked to another ECU since.
pub fn read<A: Adapter + ?Sized>(
    adapter: &mut A,
    link: &Link,
    pids: &[u8],
) -> Result<BTreeMap<u8, f64>, elm::Error> {
    adapter.connect_can(
        link.request_id,
        link.request_id,
        link.response_id,
        Some(link.rate),
    )?;
    let mut wanted: Vec<u8> = pids
        .iter()
        .copied()
        .filter(|id| link.supported.contains(id) && find(*id).is_some())
        .collect();
    wanted.sort_unstable();
    wanted.dedup();
    let mut values = BTreeMap::new();
    for chunk in wanted.chunks(PIDS_PER_REQUEST) {
        let request = [&[CURRENT_DATA], chunk].concat();
        values.extend(parse(&adapter.request(&request)?)?);
    }
    Ok(values)
}

/// The values in a service 01 reply: 41, then each PID followed by its data.
fn parse(reply: &[u8]) -> Result<BTreeMap<u8, f64>, elm::Error> {
    let Some((0x41, mut rest)) = reply.split_first() else {
        return Err(unexpected(reply));
    };
    let mut values = BTreeMap::new();
    while let Some((&id, data)) = rest.split_first() {
        let pid = find(id)
            .filter(|pid| data.len() >= pid.len)
            .ok_or_else(|| unexpected(reply))?;
        values.insert(id, pid.decode(&data[..pid.len]));
        rest = &data[pid.len..];
    }
    Ok(values)
}

fn unexpected(reply: &[u8]) -> elm::Error {
    elm::Error::Invalid(format!("unexpected OBD reply {}", hex::upper(reply)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elm::KLineInit;

    /// An engine ECU answering on one bus only; logs what it is sent.
    struct Car {
        bus: (CanBitRate, &'static str),
        on: Option<(CanBitRate, String)>,
        replies: BTreeMap<&'static str, &'static str>,
        log: Vec<String>,
    }

    impl Car {
        fn on(bus: (CanBitRate, &'static str), replies: &[(&'static str, &'static str)]) -> Self {
            Self {
                bus,
                on: None,
                replies: replies.iter().copied().collect(),
                log: Vec::new(),
            }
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
            if self.on.as_ref().map(|(rate, id)| (*rate, id.as_str())) != Some(self.bus) {
                return Err(elm::Error::Adapter("CAN ERROR".into()));
            }
            let reply = self.replies.get(request.as_str());
            reply
                .map(|reply| hex::parse(reply).unwrap())
                .ok_or_else(|| elm::Error::Adapter("NO DATA".into()))
        }
    }

    const ENGINE: (CanBitRate, &str) = (CanBitRate::Kbps500, "7E0");

    fn link(supported: &[u8]) -> Link {
        Link {
            rate: CanBitRate::Kbps500,
            request_id: "7E0",
            response_id: "7E8",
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
        let link = connect(&mut car).unwrap();
        let mut expected = vec![0x01, 0x03, 0x04, 0x05, 0x06, 0x07, 0x0C, 0x0D, 0x0E, 0x0F];
        expected.extend([0x10, 0x11, 0x13, 0x15, 0x1C, 0x1F, 0x20, 0x21]);
        assert_eq!(link.supported, expected);
        assert!(!car.log.contains(&"0140".to_owned()), "{:?}", car.log);
    }

    #[test]
    fn finds_the_bus_the_engine_answers_on() {
        let mut car = Car::on(
            (CanBitRate::Kbps250, "18DA10F1"),
            &[("0100", "410000180000")],
        );
        let link = connect(&mut car).unwrap();
        assert_eq!(
            (link.rate, link.request_id, link.response_id),
            (CanBitRate::Kbps250, "18DA10F1", "18DAF110")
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
    fn says_so_when_no_bus_answers() {
        let mut car = Car::on(ENGINE, &[]);
        let error = connect(&mut car).unwrap_err();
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
    fn refuses_a_reply_it_cannot_split() {
        assert!(parse(&[0x41, 0x0C, 0x1A]).is_err());
        assert!(parse(&[0x41, 0x99, 0x00]).is_err());
        assert!(parse(&[0x7F, 0x01, 0x12]).is_err());
        assert_eq!(parse(&[0x41]).unwrap(), BTreeMap::new());
    }
}
