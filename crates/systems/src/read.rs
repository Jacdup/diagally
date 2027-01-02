//! Reading the ECUs taking part in a system, through the session as screens read
//! them: a screen of the values wanted, then the fault list.

use std::collections::{BTreeMap, BTreeSet};

use diag::db::{EcuEntry, EcuFile, Fault, Field, Match, Screen};
use diag::elm;
use diag::hex;
use diag::session::{Adapter, Error, Found, Session};
use serde::{Deserialize, Serialize};

use crate::{Inspection, Role, System, fits, inspection, values};

/// Data names ECUs give their VIN under.
const VIN_NAMES: [&str; 4] = ["VIN", "V.I.N. in ASCII", "Vin In Ascii", "n° VIN"];
/// Services that only read values.
const READS: [u8; 2] = [0x21, 0x22];

/// What was read from one ECU taking part in a system. The app keeps it and
/// hands it back for the next read, so nothing is kept here.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct Reading {
    /// The ECU, as findings name it.
    pub ecu: String,
    /// Its role. Without one, only its VIN and faults count.
    pub role: Option<String>,
    /// Its definition only approximately fits its software, so values may be
    /// decoded wrongly.
    pub approximate: bool,
    /// The system's values, by data name: `None` where the ECU gave none.
    pub values: BTreeMap<String, Option<String>>,
    /// Requests sent, and answered: few answers mean the definition doesn't fit.
    pub asked: usize,
    pub answered: usize,
    /// `None` if they couldn't be read.
    pub faults: Option<Vec<Fault>>,
    pub vin: Option<String>,
    pub inspection: Option<Inspection>,
    /// What couldn't be read, and why.
    pub problems: Vec<String>,
}

/// One of the car's ECUs taking part in a system.
#[derive(Debug, Clone, Copy)]
pub struct Participant<'a> {
    /// The address used to join this route to the general report inventory.
    pub representative: &'a Found,
    pub found: &'a Found,
    /// Its definition's href.
    pub href: &'a str,
    /// Without one, it is read only for its VIN and faults.
    pub role: Option<&'a Role>,
    /// Its definition only approximately fits its software: the closest by
    /// identity, or by testing without every read answered.
    pub approximate: bool,
}

/// How one ECU takes part in a check.
#[derive(Debug, Clone)]
pub struct Part<'a> {
    /// Its name, as findings give it.
    pub ecu: String,
    pub role: Option<&'a Role>,
    /// Its definition only approximately fits its software.
    pub approximate: bool,
}

impl Reading {
    fn note(&mut self, problem: String) {
        if !self.problems.contains(&problem) {
            self.problems.push(problem);
        }
    }
}

/// The car's ECUs taking part in `system`: every one with a definition, however
/// it got it (identified, found by testing, or picked by hand), with the
/// role it takes. Those with a role come first, in the system's order. `index`
/// is the database's, by href.
pub fn participants<'a>(
    system: &'a System,
    index: &BTreeMap<String, EcuEntry>,
    found: &'a [Found],
) -> Vec<Participant<'a>> {
    grouped_participants(system, index, found, (0..found.len()).map(|i| vec![i]))
}

/// Resolve roles on all logical addresses, but read each physical route once.
pub fn session_participants<'a, A: Adapter>(
    system: &'a System,
    index: &BTreeMap<String, EcuEntry>,
    session: &'a Session<A>,
) -> Vec<Participant<'a>> {
    grouped_participants(
        system,
        index,
        session.discovered(),
        session.coverage_groups(),
    )
}

fn grouped_participants<'a>(
    system: &'a System,
    index: &BTreeMap<String, EcuEntry>,
    found: &'a [Found],
    groups: impl IntoIterator<Item = Vec<usize>>,
) -> Vec<Participant<'a>> {
    let defined: Vec<_> = groups
        .into_iter()
        .flat_map(|group| {
            let representative = group[0];
            group.into_iter().filter_map(move |i| {
                let ecu = &found[i];
                let href = ecu.definition.as_ref()?.0.as_str();
                let entry = index.get(href)?;
                Some((
                    representative,
                    ecu,
                    href,
                    format!("{} {}", entry.group, entry.name),
                ))
            })
        })
        .collect();
    let named: Vec<_> = defined
        .iter()
        .map(|(group, ecu, _, name)| (*group, ecu.address.as_str(), name.as_str()))
        .collect();
    let mut taking: Vec<_> = defined
        .iter()
        .zip(roles(system, &named))
        .map(|(&(group, ecu, href, _), role)| {
            (
                group,
                Participant {
                    representative: &found[group],
                    found: ecu,
                    href,
                    role,
                    approximate: match ecu.definition {
                        Some((_, Match::Closest)) => true,
                        Some((_, Match::Tested { answered, reads })) => answered < reads,
                        _ => false,
                    },
                },
            )
        })
        .collect();
    taking.sort_by_key(|(_, p)| {
        p.role
            .and_then(|role| system.ecus.iter().position(|r| r == role))
            .unwrap_or(usize::MAX)
    });
    // Role matches sort ahead of the general representative. With no role
    // the stable ordering keeps the best usable definition for this route.
    let mut seen = BTreeSet::new();
    taking
        .into_iter()
        .filter_map(|(group, p)| seen.insert(group).then_some(p))
        .collect()
}

/// The role each of the car's ECUs takes, one ECU per role: the ECU at one of
/// the role's addresses, else the first whose definition's group and name
/// (`ecus` gives each ECU's address and them) contain one of the role's names.
fn roles<'a>(system: &'a System, ecus: &[(usize, &str, &str)]) -> Vec<Option<&'a Role>> {
    let mut taken = vec![None; ecus.len()];
    let mut assigned = BTreeSet::new();
    for role in &system.ecus {
        let at = ecus
            .iter()
            .position(|(group, address, _)| {
                !assigned.contains(group)
                    && role
                        .addresses
                        .iter()
                        .any(|a| a.eq_ignore_ascii_case(address))
            })
            .or_else(|| {
                (0..ecus.len()).find(|&at| {
                    let named = ecus[at].2.to_lowercase();
                    !assigned.contains(&ecus[at].0)
                        && role.names.iter().any(|n| named.contains(&n.to_lowercase()))
                })
            });
        if let Some(at) = at {
            assigned.insert(ecus[at].0);
            taken[at] = Some(role);
        }
    }
    taken
}

/// Reads one ECU for `system`. Without a `previous` reading it reads everything
/// the check needs once: the ECU's faults, its VIN and the system's values (all
/// of them for the ECU owning the system). With one, only the values the checks
/// test, into `previous`. An ECU without a role is read once, for its VIN and
/// faults. Only an adapter failure is an error: what the ECU doesn't answer is
/// noted in the reading.
pub fn read<A: Adapter>(
    session: &mut Session<A>,
    file: EcuFile,
    system: &System,
    part: Part,
    previous: Option<Reading>,
) -> Result<Reading, Error> {
    let available = readable(&file);
    let names = || available.keys().copied();
    let first = previous.is_none();
    let mut wanted = BTreeSet::new();
    if system.inspection {
        wanted.extend(names().filter(|name| inspection::wanted(name)));
    } else if let Some(role) = part.role {
        wanted = checked(system, &role.role, names());
        if first {
            wanted.extend(names().filter(|name| role.owner || system.related.covers(name)));
        }
    }
    let vin = if first {
        resolve(&VIN_NAMES, names())
    } else {
        None
    };
    let fields = wanted.iter().chain(&vin).map(|name| Field {
        data: name.to_string(),
        request: available[name].to_string(),
        ..Field::default()
    });
    let screen = Screen {
        displays: fields.collect(),
        ..Screen::default()
    };
    let wanted: BTreeSet<String> = wanted.into_iter().map(str::to_owned).collect();
    let vin = vin.map(str::to_owned);
    let mut reading = match previous {
        Some(previous) if wanted.is_empty() => return Ok(previous),
        Some(previous) => previous,
        None => Reading {
            ecu: part.ecu,
            role: part.role.map(|role| role.role.clone()),
            approximate: part.approximate,
            ..Reading::default()
        },
    };
    if let Err(error) = session.open(file) {
        if matches!(error, Error::Adapter(elm::Error::Io(_))) {
            return Err(error);
        }
        reading.note(format!("no connection ({error})"));
        reading
            .values
            .extend(wanted.into_iter().map(|name| (name, None)));
        return Ok(reading);
    }
    for (_, got) in session.read_screen(&screen)? {
        reading.asked += 1;
        reading.answered += usize::from(got.problem.is_none());
        for (name, value) in got.values {
            if vin.as_ref() == Some(&name) {
                reading.vin = value.as_deref().and_then(values::vin);
            }
            if wanted.contains(&name) {
                reading.values.insert(name, value);
            }
        }
    }
    if system.inspection
        && let Some(file) = session.ecu()
    {
        let mut history = Inspection::from_values(file, &reading.values);
        history.read_dates(session)?;
        reading.inspection = Some(history);
    }
    if first {
        match session.read_faults() {
            Ok(faults) => {
                if let (Some(history), Some(file)) = (&mut reading.inspection, session.ecu()) {
                    history.fault_details(file, &faults);
                }
                reading.faults = Some(faults);
            }
            Err(error @ Error::Adapter(elm::Error::Io(_))) => return Err(error),
            Err(error) => reading.note(format!("faults not read ({error})")),
        }
    }
    Ok(reading)
}

/// The values the checks test of `role`'s ECU, among `available`: every
/// alternative it has, since which one a check uses depends on the other ECUs.
pub(crate) fn checked<'a>(
    system: &System,
    role: &str,
    available: impl Iterator<Item = &'a str> + Clone,
) -> BTreeSet<&'a str> {
    system
        .checks
        .iter()
        .flat_map(|check| &check.expect)
        .flat_map(|expect| &expect.read)
        .filter(|signal| signal.ecu == role)
        .filter_map(|signal| resolve(&signal.names, available.clone()))
        .collect()
}

/// The first of `available` that fits the first of `names` that any fits.
pub(crate) fn resolve<'a>(
    names: &[impl AsRef<str>],
    available: impl Iterator<Item = &'a str> + Clone,
) -> Option<&'a str> {
    names
        .iter()
        .find_map(|pattern| available.clone().find(|name| fits(pattern.as_ref(), name)))
}

/// The values `file` can read as they are, by data name, with the request that
/// reads each: requests that only read (21, 22), take no input and aren't sent
/// on demand only.
fn readable(file: &EcuFile) -> BTreeMap<&str, &str> {
    let mut available = BTreeMap::new();
    for request in &file.requests {
        let service = hex::parse(&request.sent_bytes).and_then(|bytes| bytes.first().copied());
        if service.is_some_and(|s| READS.contains(&s))
            && request.inputs.is_empty()
            && !request.manual_send
        {
            for name in request.outputs.keys() {
                available
                    .entry(name.as_str())
                    .or_insert(request.name.as_str());
            }
        }
    }
    available
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use diag::db::Protocol;
    use diag::elm::{CanBitRate, KLineInit};

    use super::*;

    /// An ECU answering `replies` (request -> reply, hex), logging the requests.
    struct Fake {
        replies: BTreeMap<String, String>,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl Adapter for Fake {
        fn physical_can(&self) -> bool {
            true
        }
        fn connect_can(
            &mut self,
            _: &str,
            _: &str,
            _: &str,
            _: Option<CanBitRate>,
        ) -> Result<(), elm::Error> {
            Ok(())
        }

        fn connect_kline(&mut self, _: &str, _: KLineInit) -> Result<(), elm::Error> {
            Ok(())
        }

        fn start_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
            self.request(request)
        }

        fn request(&mut self, payload: &[u8]) -> Result<Vec<u8>, elm::Error> {
            let request = hex::upper(payload);
            self.log.borrow_mut().push(request.clone());
            self.replies
                .get(&request)
                .map(|reply| hex::parse(reply).unwrap())
                .ok_or_else(|| elm::Error::Adapter("NO DATA".into()))
        }
    }

    const ECU: &str = r#"{
        "obd": {"protocol": "CAN", "send_id": "745", "recv_id": "765", "funcaddr": "29"},
        "devices": [],
        "requests": [
            {"name": "Request", "sentbytes": "2101", "receivebyte_dataitems": {
                "OH_ACCompRequest": {"firstbyte": 3}, "Unrelated": {"firstbyte": 4}}},
            {"name": "Blower", "sentbytes": "2102", "receivebyte_dataitems": {
                "IH_BlowerSpeed": {"firstbyte": 3}}},
            {"name": "Ident", "sentbytes": "2180", "receivebyte_dataitems": {
                "VIN": {"firstbyte": 3}}},
            {"name": "Write", "sentbytes": "2E0100", "receivebyte_dataitems": {
                "OH_ACCompForbidden": {"firstbyte": 3}}},
            {"name": "ReadDTC", "sentbytes": "1902FF", "shiftbytescount": 4,
                "receivebyte_dataitems": {"DTCDeviceIdentifier": {"firstbyte": 4}}}
        ],
        "data": {
            "OH_ACCompRequest": {"lists": {"0": "Not requested", "1": "Requested"}},
            "Unrelated": {}, "IH_BlowerSpeed": {}, "OH_ACCompForbidden": {},
            "VIN": {"bytesascii": true, "bitscount": 136, "bytescount": 17},
            "DTCDeviceIdentifier": {"bitscount": 16, "bytescount": 2}
        }
    }"#;

    const SYSTEM: &str = r#"{
        "name": "Test", "related": {"words": ["blower"]},
        "ecus": [{"role": "hvac", "name": "Climate unit", "addresses": ["29"]}],
        "checks": [{"title": "Asks", "fail": "", "action": "", "expect": [
            {"read": [{"ecu": "hvac", "names": ["OH_ACCompRequest"]}], "is": "on"}]}]
    }"#;

    /// The ECU, and the log of what it is sent.
    fn car() -> (Session<Fake>, Rc<RefCell<Vec<String>>>) {
        let vin = hex::upper(b"VF1HJD40364862159");
        let replies = [
            ("10C0", "50C0".to_owned()),
            ("2101", "61010105".to_owned()),
            ("2102", "610203".to_owned()),
            ("22F18B", "62F18B220414".to_owned()),
            ("22F199", "62F1993230323530333031".to_owned()),
            ("2180", format!("6180{vin}")),
            ("1902FF", "5902FF00123400".to_owned()),
        ];
        let replies = replies
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect();
        let log = Rc::default();
        let fake = Fake {
            replies,
            log: Rc::clone(&log),
        };
        (Session::new(fake), log)
    }

    #[test]
    fn inspection_reads_manufacturing_and_programming_dates_on_capable_units() {
        let system = System::built_in()
            .into_iter()
            .find(|s| s.inspection)
            .unwrap();
        let file = EcuFile::from_json(ECU.replace("2101", "220101").as_bytes()).unwrap();
        let (mut session, log) = car();
        let part = Part {
            ecu: "Test".into(),
            role: None,
            approximate: false,
        };
        let reading = read(&mut session, file, &system, part, None).unwrap();
        let history = reading.inspection.unwrap();
        assert_eq!(history.manufactured.as_deref(), Some("2022-04-14"));
        assert_eq!(history.programmed.as_deref(), Some("2025-03-01"));
        assert_eq!(log.borrow()[1..], ["2180", "22F18B", "22F199", "1902FF"]);
        assert_eq!(reading.faults.unwrap().len(), 1);
    }

    #[test]
    fn inspection_reads_history_without_a_role_and_skips_writes() {
        let system = System::built_in()
            .into_iter()
            .find(|s| s.inspection)
            .unwrap();
        let definition = ECU
            .replace("OH_ACCompRequest", "Airbag deployed")
            .replace("Not requested", "Not deployed")
            .replace("Requested", "Deployed")
            .replace("OH_ACCompForbidden", "Odometer")
            .replace("IH_BlowerSpeed", "Number of engine starts");
        let file = EcuFile::from_json(definition.as_bytes()).unwrap();
        let (mut session, log) = car();
        let part = Part {
            ecu: "Test".into(),
            role: None,
            approximate: false,
        };
        let reading = read(&mut session, file, &system, part, None).unwrap();
        let history = reading.inspection.unwrap();
        assert_eq!(history.deployed, Some(true));
        assert_eq!(history.starts, Some(3));
        assert_eq!(history.odometer_km, None);
        assert!(reading.vin.is_some());
        assert_eq!(reading.faults.unwrap().len(), 1);
        assert!(!log.borrow().contains(&"2E0100".to_owned()));
    }

    #[test]
    fn reads_everything_once_then_only_what_the_checks_test() {
        let system = System::parse(SYSTEM).unwrap();
        let file = EcuFile::from_json(ECU.as_bytes()).unwrap();
        let part = |role| Part {
            ecu: "Climate unit".into(),
            role,
            approximate: false,
        };
        let (mut session, log) = car();
        let first = read(
            &mut session,
            file.clone(),
            &system,
            part(Some(&system.ecus[0])),
            None,
        )
        .unwrap();
        let values: Vec<_> = first
            .values
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_deref()))
            .collect();
        // Its check's value and the related one; the write's isn't read.
        assert_eq!(
            values,
            [
                ("IH_BlowerSpeed", Some("03")),
                ("OH_ACCompRequest", Some("Requested"))
            ]
        );
        assert_eq!(first.vin.as_deref(), Some("VF1HJD40364862159"));
        assert_eq!(first.faults.as_ref().unwrap().len(), 1);
        assert_eq!((first.asked, first.answered), (3, 3));
        assert!(!log.borrow().contains(&"2E0100".to_owned()));

        let (mut session, log) = car();
        let mut previous = first.clone();
        previous.values.insert("OH_ACCompRequest".into(), None);
        let next = read(
            &mut session,
            file.clone(),
            &system,
            part(Some(&system.ecus[0])),
            Some(previous),
        )
        .unwrap();
        assert_eq!(
            next.values["OH_ACCompRequest"].as_deref(),
            Some("Requested")
        );
        assert_eq!((next.asked, next.answered), (4, 4));
        assert_eq!(log.borrow()[1..], ["2101"]);

        // Without a role: VIN and faults once, then nothing more.
        let (mut session, _) = car();
        let other = read(&mut session, file.clone(), &system, part(None), None).unwrap();
        assert!(other.values.is_empty() && other.vin.is_some() && other.faults.is_some());
        let again = read(&mut session, file, &system, part(None), Some(other.clone())).unwrap();
        assert_eq!(again, other);
    }

    #[test]
    fn ecus_picked_by_hand_take_part() {
        let system = System::parse(SYSTEM).unwrap();
        let entry = |name: &str, address: &str| EcuEntry {
            name: name.into(),
            group: String::new(),
            protocol: Protocol::Can,
            address: address.into(),
            projects: Vec::new(),
            autoidents: Vec::new(),
        };
        let index = BTreeMap::from([
            ("CLIM.json".to_owned(), entry("CLIM", "29")),
            ("UCH.json".to_owned(), entry("UCH", "26")),
        ]);
        let ecu = |address: &str, definition: Option<(&str, Match)>| Found {
            can_route: None,
            address: address.into(),
            bus: Protocol::Can,
            ident: Default::default(),
            definition: definition.map(|(href, how)| (href.into(), how)),
        };
        let found = [
            ecu("26", Some(("UCH.json", Match::Closest))),
            // Not identified, and nothing picked: there is nothing to read it with.
            ecu("7A", None),
            // Not identified, its definition picked by hand.
            ecu("29", Some(("CLIM.json", Match::Chosen))),
        ];
        let taking = participants(&system, &index, &found);
        let summary: Vec<_> = taking
            .iter()
            .map(|p| {
                (
                    p.found.address.as_str(),
                    p.href,
                    p.role.map(|r| r.role.as_str()),
                    p.approximate,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("29", "CLIM.json", Some("hvac"), false),
                ("26", "UCH.json", None, true)
            ]
        );
        // It is read and checked like any other.
        let (mut session, _) = car();
        let file = EcuFile::from_json(ECU.as_bytes()).unwrap();
        let part = Part {
            ecu: "Climate unit".into(),
            role: taking[0].role,
            approximate: false,
        };
        let reading = read(&mut session, file, &system, part, None).unwrap();
        let report = crate::evaluate(&system, &[reading]);
        assert_eq!(report.checks[0].state, crate::State::Ok);
    }

    #[test]
    fn a_system_reads_the_matching_alias_once_and_keeps_the_report_address() {
        let mut system = System::parse(SYSTEM).unwrap();
        let (mut session, log) = car();
        let mut index = BTreeMap::new();
        for (address, name, matched) in [
            ("26", "Body", Match::Exact),
            ("29", "Climate", Match::Chosen),
        ] {
            index.insert(
                name.to_owned(),
                EcuEntry {
                    name: name.into(),
                    group: String::new(),
                    protocol: Protocol::Can,
                    address: address.into(),
                    projects: vec![],
                    autoidents: vec![],
                },
            );
            session.discovered_mut().push(Found {
                address: address.into(),
                bus: Protocol::Can,
                ident: Default::default(),
                can_route: Some(diag::session::CanRoute {
                    tx: "745".into(),
                    rx: "765".into(),
                }),
                definition: Some((name.into(), matched)),
            });
        }
        assert_eq!(session.coverage().next().unwrap().address, "26");
        let list = session_participants(&system, &index, &session);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].representative.address, "26");
        assert_eq!(list[0].found.address, "29");
        let address = list[0].found.address.clone();
        let selected = session_participants(&system, &index, &session)
            .into_iter()
            .find(|p| p.found.address == address)
            .unwrap();
        assert_eq!(selected.href, "Climate");
        let role = selected.role.cloned().unwrap();
        let file = EcuFile::from_json(ECU.as_bytes()).unwrap();
        let part = Part {
            ecu: role.name.clone(),
            role: Some(&role),
            approximate: selected.approximate,
        };
        let reading = read(&mut session, file, &system, part, None).unwrap();
        assert_eq!(
            crate::evaluate(&system, &[reading]).checks[0].state,
            crate::State::Ok
        );
        assert_eq!(log.borrow().iter().filter(|q| *q == "2101").count(), 1);

        system.ecus[0].addresses.clear();
        system.ecus[0].names.push("clim".into());
        assert_eq!(
            session_participants(&system, &index, &session)[0].href,
            "Climate"
        );
        system.ecus[0].names.clear();
        assert_eq!(
            session_participants(&system, &index, &session)[0].href,
            "Body"
        );
    }

    #[test]
    fn assigns_roles_by_address_then_name() {
        let system = System::parse(
            r#"{"name": "T", "checks": [], "ecus": [
                {"role": "hvac", "name": "Climate", "addresses": ["29"], "names": ["clim"]},
                {"role": "engine", "name": "Engine", "addresses": ["7A"], "names": ["injection"]},
                {"role": "body", "name": "Body", "addresses": ["26"], "names": ["UCH"]}]}"#,
        )
        .unwrap();
        let ecus = [
            (0, "04", "EPS"),
            (1, "7a", "Injection X84"),
            (2, "13", "Injection backup"),
            (3, "51", "UCH Body"),
        ];
        let roles: Vec<_> = roles(&system, &ecus)
            .into_iter()
            .map(|role| role.map(|r| r.role.as_str()))
            .collect();
        assert_eq!(roles, [None, Some("engine"), None, Some("body")]);
    }
}
