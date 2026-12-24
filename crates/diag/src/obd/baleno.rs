//! Baleno engine data over KWP. Local identifiers are not standard PIDs.
//! Keep only the routing information, never a previous sample.
use super::{Adapter, Pid, elm, find, pid, query};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Layout {
    groups: BTreeMap<u8, u8>,
}

// Offsets below start after the 61 xx echo. Use existing gauge IDs and
// standard scales only for fields with the same representation.
type Fields = &'static [(u8, usize)];
const GROUPS: &[(u8, Fields)] = &[
    (
        0x01,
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
    (0x03, &[(0x06, 2), (0x07, 3), (0x0e, 4), (0x2e, 5)]),
    (0x04, &[(0x44, 0), (0x24, 2), (0x15, 10)]),
    (0x05, &[(0x3c, 2), (0x3e, 4)]),
    (0x06, &[(0x01, 0), (0x21, 6), (0x4d, 8)]),
    (0x51, &[(0x5c, 9)]),
    (0x82, &[(0xf2, 0), (0xf3, 2)]),
    (0x85, &[(0xa4, 0)]),
];

// Only the shared engine fields with plausible positions in the longer
// block. In particular, do not treat byte 101 as the Swift's fuel level.
const LONG: Fields = &[
    (0x0c, 35),
    (0x0d, 40),
    (0x0b, 41),
    (0x05, 42),
    (0x0f, 43),
    (0x33, 44),
    (0x42, 97),
];

const EXTRA: [Pid; 2] = [
    pid(0xf2, "°C", 2, 1.0 / 256.0, -40., (-40., 215.)),
    pid(0xf3, "°C", 2, 1.0 / 256.0, -40., (-40., 215.)),
];

pub(super) fn extra(id: u16) -> Option<&'static Pid> {
    EXTRA.iter().find(|p| p.id == id)
}

fn field(group: u8, id: u8) -> Pid {
    match (group, id) {
        (1, 0x0c) => pid(id.into(), "rpm", 2, 1., 0., (0., 7000.)),
        (3, 0x0e) => pid(id.into(), "°", 1, 1., 0., (0., 255.)),
        (4, 0x44 | 0x24) => pid(id.into(), "", 2, 1.99 / 65535., 0., (0., 2.)),
        (0x85, 0xa4) => pid(id.into(), "", 1, 1., 0., (0., 20.)),
        _ => *extra(id.into())
            .or_else(|| find(id))
            .expect("mapped Baleno gauge"),
    }
}

fn decode(group: u8, reply: &[u8]) -> Option<BTreeMap<u8, f64>> {
    let bytes = reply.strip_prefix(&[0x61, group])?;
    let fields = if group == 0 {
        if bytes.len() != 208 {
            return None;
        }
        LONG
    } else {
        GROUPS.iter().find(|(key, _)| *key == group)?.1
    };
    let mut values = BTreeMap::new();
    for &(id, offset) in fields {
        let p = field(group, id);
        let data = bytes.get(offset..offset + p.len())?;
        if data.iter().all(|&b| b == 0xff) {
            continue;
        }
        let value = p.decode(data)?;
        if id == 0xa4 && value > 20. {
            continue;
        }
        values.insert(id, value);
    }
    if matches!(group, 0 | 1)
        && !(values.get(&12).is_some_and(|rpm| *rpm <= 10000.)
            && values.get(&66).is_some_and(|v| (5.0..=20.).contains(v)))
    {
        return None;
    }
    Some(values)
}

fn recognized(reply: &[u8], values: &BTreeMap<u8, f64>) -> bool {
    reply.len() == 210
        && reply[2..6].iter().any(|&b| b != 0xff)
        && [6..17, 30..36, 52..60, 140..210]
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
) -> Result<Option<BTreeMap<u8, f64>>, elm::Error> {
    match query(adapter, &[0x21, group]) {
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
        if let Some(values) = decode(0, reply)
            && (selected || recognized(reply, &values))
        {
            groups.extend(values.into_keys().map(|id| (id, 0)));
        } else if !selected {
            return Ok(None);
        }
        for &(group, _) in GROUPS {
            if let Some(values) = sample(adapter, group)? {
                for id in values.into_keys() {
                    groups.entry(id).or_insert(group);
                }
            }
            if group == 1 && groups.is_empty() {
                return Ok(None);
            }
        }
        Ok(Some(Self { groups }))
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
            if let Some(sample) = sample(adapter, group)? {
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
        let mut oil = [0x61, 0x51, 0, 0, 0, 0, 0, 0, 0, 0, 0, 130];
        assert_eq!(decode(0x51, &oil).unwrap()[&0x5c], 90.);
        oil[11] = 0xff;
        assert!(decode(0x51, &oil).unwrap().is_empty());
        assert!(decode(0x85, &[0x61, 0x85, 99]).unwrap().is_empty());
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
