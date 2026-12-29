//! Suzuki engine data over KWP. Local identifiers are not standard PIDs.
//! Keep only the routing information, never a previous sample.
use super::{Adapter, Pid, elm, find, query};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Layout {
    block_len: usize,
    groups: BTreeMap<u8, u8>,
}

// Offsets below start after the 61 xx echo. Use existing gauge IDs and
// standard scales only for fields with the same representation.
type Fields = &'static [(u8, usize)];
// Identifier, exact data width in bytes, fields. Widths cover the complete
// documented variant, including fields we don't display (notably 51 and 85).
const GROUPS: &[(u8, usize, Fields)] = &[
    (
        0x01,
        28,
        &[
            (0x04, 0),
            (0x0b, 5),
            (0x0f, 6),
            (0x46, 7),
            (0x33, 8),
            (0x05, 9),
            (0x0c, 10),
            (0x0d, 12),
            (0x1f, 13),
            (0x11, 15),
            (0x30, 22),
            (0x4e, 24),
            (0x42, 26),
        ],
    ),
    (0x03, 6, &[(0x06, 2), (0x07, 3), (0x0e, 4), (0x2e, 5)]),
    (0x04, 11, &[(0x44, 0), (0x24, 2), (0x15, 10)]),
    (0x05, 6, &[(0x3c, 2), (0x3e, 4)]),
    (0x06, 10, &[(0x01, 0), (0x21, 6), (0x4d, 8)]),
    (0x51, 30, &[(0x5c, 9)]),
    (0x82, 4, &[(0xf2, 0), (0xf3, 2)]),
    (0x85, 2, &[(0xa4, 0)]),
];

// Byte positions count from the positive service byte (61). Where a field
// has standard PID scaling, reuse the existing decoder.
const SUZUKI_STANDARD_SIGNALS: [(u8, usize); 12] = [
    (0x05, 44),  // Coolant temperature
    (0x06, 19),  // Short-term fuel trim
    (0x07, 20),  // Long-term fuel trim
    (0x0B, 43),  // Manifold pressure
    (0x0C, 37),  // RPM
    (0x0D, 42),  // Vehicle speed
    (0x0E, 29),  // Ignition timing
    (0x0F, 45),  // Intake air temperature
    (0x11, 66),  // Throttle position
    (0x2F, 101), // Fuel level
    (0x33, 46),  // Barometric pressure
    (0x42, 99),  // Module voltage
];

// These gauge definitions are only offered by the Suzuki block. The generic
// PID decoder does not use them. F0 and F1 are local dashboard IDs.
const fn pid(
    id: u16,
    unit: &'static str,
    len: usize,
    scale: f64,
    offset: f64,
    range: (f64, f64),
) -> Pid {
    super::field::field(id, unit, (0, len * 8), (scale, offset), range)
}

const SUZUKI_EXTRA_SIGNALS: [(Pid, usize); 4] = [
    (pid(0x14, "V", 1, 0.005, 0.0, (0.0, 1.275)), 76),
    (pid(0x15, "V", 1, 0.005, 0.0, (0.0, 1.275)), 77),
    (pid(0xF0, "ms", 2, 0.001, 0.0, (0.0, 20.0)), 25),
    (pid(0xF1, "%", 1, 100.0 / 128.0, -100.0, (-25.0, 25.0)), 23),
];

pub(super) fn block_values(reply: &[u8]) -> Result<BTreeMap<u8, f64>, elm::Error> {
    let invalid = || elm::Error::Invalid("Unrecognized live data layout".into());
    if !matches!(reply.len(), 146 | 210) || !reply.starts_with(&[0x61, 0]) {
        return Err(invalid());
    }
    let rpm = u16::from_be_bytes([reply[37], reply[38]]);
    let mv = u16::from_be_bytes([reply[99], reply[100]]);
    if rpm > 40000 || !(5000..=20000).contains(&mv) {
        return Err(invalid());
    }

    let standard = SUZUKI_STANDARD_SIGNALS
        .iter()
        .map(|&(id, offset)| (find(id).expect("mapped standard PID"), offset));
    let extra = SUZUKI_EXTRA_SIGNALS
        .iter()
        .map(|(pid, offset)| (pid, *offset));
    Ok(standard
        .chain(extra)
        .filter_map(|(pid, offset)| {
            let field = &reply[offset..offset + pid.len()];
            // The layout uses all-FF fields for unreported values.
            (!field.iter().all(|&byte| byte == 0xff)).then_some((pid.id as u8, pid.decode(field)?))
        })
        .collect())
}

pub(super) fn block_ids() -> Vec<u8> {
    let mut ids: Vec<_> = SUZUKI_STANDARD_SIGNALS
        .iter()
        .map(|&(id, _)| id)
        .chain(SUZUKI_EXTRA_SIGNALS.iter().map(|(pid, _)| pid.id as u8))
        .collect();
    ids.sort_unstable();
    ids
}

const EXTRA: [Pid; 2] = [
    pid(0xf2, "°C", 2, 1.0 / 256.0, -40., (-40., 215.)),
    pid(0xf3, "°C", 2, 1.0 / 256.0, -40., (-40., 215.)),
];

pub(super) fn extra(id: u16) -> Option<&'static Pid> {
    EXTRA
        .iter()
        .chain(SUZUKI_EXTRA_SIGNALS.iter().map(|(p, _)| p))
        .find(|p| p.id == id)
}

fn field(group: u8, id: u8) -> Pid {
    match (group, id) {
        (1, 0x0c) => pid(id.into(), "rpm", 2, 1., 0., (0., 7000.)),
        (3, 0x0e) => pid(id.into(), "°", 1, 1., 0., (0., 255.)),
        (4, 0x44 | 0x24) => pid(id.into(), "", 2, 1.99 / 65535., 0., (0., 2.)),
        (0x85, 0xa4) => pid(id.into(), "", 1, 1., 0., (0., 20.)),
        _ => *extra(id.into())
            .or_else(|| find(id))
            .expect("mapped Suzuki gauge"),
    }
}

fn decode(group: u8, reply: &[u8]) -> Option<BTreeMap<u8, f64>> {
    if group == 0 {
        return block_values(reply).ok();
    }
    let bytes = reply.strip_prefix(&[0x61, group])?;
    let &(_, width, fields) = GROUPS.iter().find(|(key, _, _)| *key == group)?;
    if bytes.len() != width {
        return None;
    }
    let mut values = BTreeMap::new();
    for &(id, offset) in fields {
        let p = field(group, id);
        let data = bytes.get(offset..offset + p.len())?;
        if data.iter().all(|&b| b == 0xff) {
            continue;
        }
        let value = p.decode(data)?;
        if id == 0xa4 && value > 20. {
            return None;
        }
        values.insert(id, value);
    }
    if group == 1
        && (values.get(&12).is_some_and(|rpm| *rpm > 10000.)
            || values.get(&66).is_some_and(|v| !(5.0..=20.).contains(v)))
    {
        return None;
    }
    Some(values)
}

fn recognized(reply: &[u8], values: &BTreeMap<u8, f64>) -> bool {
    // The sensor offsets are shared. Status bytes and unused areas differ.
    let unused = match reply.len() {
        146 => [2..17, 30..36, 52..60, 104..115],
        210 => [6..17, 30..36, 52..60, 140..210],
        _ => return false,
    };
    unused
        .into_iter()
        .all(|range| reply[range].iter().all(|&b| b == 0xff))
        && [5, 15]
            .iter()
            .all(|id| values.get(id).is_some_and(|t| *t <= 150.))
        && values.get(&0x33).is_some_and(|p| (35.0..=115.).contains(p))
}

fn sample<A: Adapter + ?Sized>(
    adapter: &mut A,
    group: u8,
    block_len: usize,
) -> Result<Option<BTreeMap<u8, f64>>, elm::Error> {
    match query(adapter, &[0x21, group]) {
        Ok(reply) if group == 0 && reply.len() != block_len => Ok(None),
        Ok(reply) => Ok(decode(group, &reply)),
        Err(error) if error.requires_reconnect() => Err(error),
        Err(_) => Ok(None),
    }
}

impl Layout {
    pub(super) fn discover<A: Adapter + ?Sized>(
        adapter: &mut A,
        reply: &[u8],
        selected: bool,
    ) -> Result<Option<Self>, elm::Error> {
        let mut groups = BTreeMap::new();
        let mut block_len = 0;
        if let Some(values) = decode(0, reply)
            && (selected || recognized(reply, &values))
        {
            block_len = reply.len();
            groups.extend(values.into_keys().map(|id| (id, 0)));
        } else if !selected {
            return Ok(None);
        }
        let mut unavailable = Vec::new();
        for &(group, _, fields) in GROUPS {
            if let Some(values) = sample(adapter, group, block_len)? {
                // Require both identifying readings once. An FF field during
                // later polling only makes that individual sample unavailable.
                if group != 1 || (values.contains_key(&12) && values.contains_key(&66)) {
                    for &(id, _) in fields {
                        if values.contains_key(&id) {
                            groups.entry(id).or_insert(group);
                        } else {
                            unavailable.push((id, group));
                        }
                    }
                }
            }
            if group == 1 && groups.is_empty() {
                return Ok(None);
            }
        }
        // Sensors marked FF at startup can become available later.
        if block_len != 0 {
            for id in block_ids() {
                groups.entry(id).or_insert(0);
            }
        }
        // When neither source had a reading, prefer the recognized block.
        // Keep group-only gauges selectable even if their first sample was FF.
        for (id, group) in unavailable {
            groups.entry(id).or_insert(group);
        }
        Ok(Some(Self { groups, block_len }))
    }

    pub(super) fn ids(&self) -> Vec<u8> {
        self.groups.keys().copied().collect()
    }

    pub(super) fn gauge(&self, id: u8) -> Option<Pid> {
        Some(field(*self.groups.get(&id)?, id))
    }

    pub(super) fn read<A: Adapter + ?Sized>(
        &self,
        adapter: &mut A,
        ids: &[u16],
    ) -> Result<BTreeMap<u16, f64>, elm::Error> {
        let wanted = ids
            .iter()
            .filter_map(|&id| self.groups.get(&u8::try_from(id).ok()?).copied())
            .collect::<std::collections::BTreeSet<_>>();
        let mut values = BTreeMap::new();
        let mut answered = wanted.is_empty();
        for group in wanted {
            if let Some(sample) = sample(adapter, group, self.block_len)? {
                answered = true;
                for (id, value) in sample {
                    if ids.contains(&u16::from(id)) && self.groups.get(&id) == Some(&group) {
                        values.insert(id.into(), value);
                    }
                }
            }
        }
        if !answered {
            return Err(elm::Error::Adapter("NO DATA".into()));
        }
        Ok(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_groups_require_their_echo_and_complete_fields() {
        assert!(decode(3, &[0x61, 4, 0, 0, 128, 128, 20, 51]).is_none());
        assert!(decode(3, &[0x61, 3, 0, 0, 128, 128, 20]).is_none());
        let trims = decode(3, &[0x61, 3, 0, 0, 128, 160, 20, 51]).unwrap();
        assert_eq!(trims[&6], 0.);
        assert_eq!(trims[&7], 25.);
        let oxygen = decode(4, &[0x61, 4, 0x80, 0, 0x80, 0, 0, 0, 0, 0, 0, 0, 100]).unwrap();
        assert_eq!(oxygen[&0x15], 0.5);
        let lamp = decode(6, &[0x61, 6, 0x82, 0, 0, 0, 0, 0, 0, 12, 0, 5]).unwrap();
        assert_eq!(lamp, BTreeMap::from([(1, 1.), (0x21, 12.), (0x4d, 5.)]));
        let mut oil = [0; 32];
        oil[..2].copy_from_slice(&[0x61, 0x51]);
        oil[11] = 130;
        assert!(decode(0x51, &oil[..12]).is_none());
        assert_eq!(decode(0x51, &oil).unwrap()[&0x5c], 90.);
        oil[11] = 0xff;
        assert!(decode(0x51, &oil).unwrap().is_empty());
        assert!(decode(0x85, &[0x61, 0x85, 99, 0]).is_none());
        assert!(decode(0x82, &[0x61, 0x82, 105, 0, 106, 0, 0]).is_none());
    }

    #[test]
    fn length_alone_cannot_identify_an_engine_or_authorize_extra_probes() {
        let mut raw = [0; 210];
        raw[0] = 0x61;
        assert!(decode(0, &raw).is_none());
        raw[99..101].copy_from_slice(&12000u16.to_be_bytes());
        raw[46] = 94;
        assert!(!recognized(&raw, &decode(0, &raw).unwrap()));
        assert!(decode(0, &raw[..209]).is_none());
        raw[37..39].copy_from_slice(&50000u16.to_be_bytes());
        assert!(decode(0, &raw).is_none());
    }
}
