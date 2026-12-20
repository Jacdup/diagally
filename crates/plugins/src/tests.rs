use std::collections::{BTreeMap, BTreeSet};

use diag::db::{Database, EcuFile};
use diag::elm::{self, CanBitRate, KLineInit};
use diag::hex;
use diag::session::Adapter;

use super::*;
use crate::reset::{CODED, CRASH, CrashCheck, Reset, Step, UCH, VIRGIN, session};

/// An ECU answering `replies` (request -> reply, hex), logging what it is sent.
#[derive(Default)]
struct Fake {
    disconnect_on: Option<&'static str>,
    replies: BTreeMap<&'static str, &'static str>,
    log: Vec<String>,
}

impl Fake {
    fn new(replies: &[(&'static str, &'static str)]) -> Self {
        Self {
            replies: replies.iter().copied().collect(),
            ..Self::default()
        }
    }
}

impl Adapter for Fake {
    fn obd_rate(&self) -> Result<Option<CanBitRate>, elm::Error> {
        Ok(None)
    }
    fn connect_can(
        &mut self,
        _: &str,
        tx: &str,
        _: &str,
        _: Option<CanBitRate>,
    ) -> Result<(), elm::Error> {
        self.log.push(format!("can {tx}"));
        Ok(())
    }

    fn connect_kline(&mut self, _: &str, _: KLineInit) -> Result<(), elm::Error> {
        unreachable!("the test ECU is on CAN")
    }

    fn start_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        self.request(request)
    }

    fn request(&mut self, payload: &[u8]) -> Result<Vec<u8>, elm::Error> {
        let request = hex::upper(payload);
        let reply = self.replies.get(request.as_str()).copied();
        let disconnected = self.disconnect_on == Some(request.as_str());
        self.log.push(request);
        if disconnected {
            return Err(elm::Error::Desynchronized);
        }
        reply
            .map(|reply| hex::parse(reply).unwrap())
            .ok_or_else(|| elm::Error::Adapter("NO DATA".into()))
    }
}

const ECU: &str = r#"{
    "obd": {"protocol": "CAN", "send_id": "745", "recv_id": "765", "funcaddr": "26"},
    "devices": [],
    "requests": [
        {"name": "Session", "sentbytes": "10C0"},
        {"name": "Read state", "sentbytes": "2101", "receivebyte_dataitems": {
            "State": {"firstbyte": 3}}},
        {"name": "Read current state", "sentbytes": "2102", "receivebyte_dataitems": {
            "State": {"firstbyte": 3}}},
        {"name": "Erase", "sentbytes": "3B0100", "sendbyte_dataitems": {
            "Code": {"firstbyte": 3}}}
    ],
    "data": {
        "State": {"lists": {"0": "Blank", "1": "Paired"}},
        "Code": {}
    }
}"#;

fn ecu() -> EcuFile {
    EcuFile::from_json(ECU.as_bytes()).unwrap()
}

fn reset() -> Reset {
    Reset::new(
        UCH,
        Step {
            session: session("Session"),
            request: "Read state",
            inputs: &[],
        },
        "State",
        &[("Blank", VIRGIN), ("Paired", CODED)],
        None,
        Step {
            session: session("Session"),
            request: "Erase",
            inputs: &[("Code", "2A")],
        },
    )
}

fn act(plugin: &mut dyn Plugin, action: &str, adapter: &mut Fake, expert: bool) -> View {
    let file = ecu();
    let mut ecu = Ecu::new(adapter, &file, expert);
    plugin.act(action, &BTreeMap::new(), &mut ecu).unwrap();
    plugin.view()
}

fn action<'a>(view: &'a View, id: &str) -> &'a Action {
    view.actions.iter().find(|action| action.id == id).unwrap()
}

#[test]
fn resets_only_what_the_check_found_coded() {
    let mut plugin = reset();
    assert!(!action(&plugin.view(), "reset").enabled);

    let mut car = Fake::new(&[("10C0", "50C0"), ("2101", "610101"), ("3B012A", "7B01")]);
    let view = act(&mut plugin, "check", &mut car, true);
    assert_eq!(view.status, Some(Status::new("Coded", Level::Warning)));
    assert!(action(&view, "reset").enabled);

    let view = act(&mut plugin, "reset", &mut car, true);
    assert_eq!(view.status, Some(Status::new("Done", Level::Ok)));
    assert!(!action(&view, "reset").enabled);
    assert_eq!(
        car.log,
        ["can 745", "10C0", "2101", "can 745", "10C0", "3B012A"]
    );
}

#[test]
fn needs_expert_mode_to_reset() {
    let mut plugin = reset();
    let mut car = Fake::new(&[("10C0", "50C0"), ("2101", "610101"), ("3B012A", "7B01")]);
    act(&mut plugin, "check", &mut car, false);
    let view = act(&mut plugin, "reset", &mut car, false);
    assert_eq!(
        view.status,
        Some(Status::new("Expert mode needed", Level::Bad))
    );
    assert!(!car.log.contains(&"3B012A".to_owned()));
}

#[test]
fn checks_presence_and_requires_matching_positive_replies() {
    let file = ecu();
    let mut silent = Fake::default();
    assert!(
        Ecu::new(&mut silent, &file, false)
            .verify_connection()
            .is_err()
    );
    assert_eq!(silent.log, ["can 745", "10C0", "10C0"]);
    let mut car = Fake::new(&[("10C0", "7F1011"), ("2101", "610201")]);
    let mut target = Ecu::new(&mut car, &file, false);
    target.verify_connection().unwrap();
    assert!(target.session("Session", &[]).is_err());
    assert!(target.send("Read state", &[]).is_err());
}

#[test]
fn missing_status_cannot_select_a_default_outcome() {
    let mut plugin = reset();
    plugin.otherwise = Some(CODED);
    let mut car = Fake::new(&[("10C0", "50C0"), ("2101", "6101")]);
    let view = act(&mut plugin, "check", &mut car, false);
    assert!(!action(&view, "reset").enabled);
    assert_eq!(view.status.unwrap().level, Level::Bad);
}

fn crash_reset() -> Reset {
    let mut plugin = reset();
    plugin.crash_check = Some(CrashCheck {
        current: "Read current state",
        crash: "Paired",
        clear: "Blank",
    });
    plugin
}

#[test]
fn reports_connection_loss_from_either_airbag_read() {
    for (failed, expected) in [
        ("2102", &["can 745", "10C0", "2102"][..]),
        ("2101", &["can 745", "10C0", "2102", "2101"][..]),
    ] {
        let mut plugin = crash_reset();
        let mut car = Fake::new(&[("10C0", "50C0"), ("2102", "610201"), ("2101", "610100")]);
        car.disconnect_on = Some(failed);
        let view = act(&mut plugin, "check", &mut car, false);
        assert_eq!(car.log, expected);
        assert_eq!(
            view.status,
            Some(Status::new(
                elm::Error::Desynchronized.to_string(),
                Level::Bad
            ))
        );
        assert!(!action(&view, "reset").enabled);
    }
}

#[test]
fn an_unsupported_airbag_read_does_not_hide_a_known_crash() {
    let mut plugin = crash_reset();
    let mut car = Fake::new(&[("10C0", "50C0"), ("2102", "7F2111"), ("2101", "610101")]);
    let view = act(&mut plugin, "check", &mut car, false);
    assert_eq!(view.status, Some(Status::new(CRASH.text, CRASH.level)));
    assert_eq!(car.log, ["can 745", "10C0", "2102", "2101"]);
}

#[test]
fn says_what_it_could_not_check() {
    let mut plugin = reset();
    let mut car = Fake::new(&[("10C0", "50C0"), ("2101", "610102")]);
    let view = act(&mut plugin, "check", &mut car, false);
    assert_eq!(
        view.status,
        Some(Status::new("Unexpected reply", Level::Bad))
    );

    let mut silent = Fake::default();
    let view = act(&mut plugin, "check", &mut silent, false);
    assert_eq!(view.status.as_ref().unwrap().level, Level::Bad);
    assert!(!action(&view, "reset").enabled);
}

#[test]
fn sends_nothing_for_actions_it_does_not_have() {
    let mut car = Fake::default();
    for info in all() {
        act((info.make)().as_mut(), "no-such-action", &mut car, true);
    }
    assert!(car.log.is_empty());
}

#[test]
fn sends_the_pin_in_the_order_worked_out() {
    let file = EcuFile::from_json(
        r#"{
            "obd": {"protocol": "CAN", "send_id": "745", "recv_id": "765", "funcaddr": "26"},
            "endian": "Little",
            "devices": [],
            "requests": [{"name": "ACCEDER AU MODE APRES-VENTE", "sentbytes": "3B08000000000000",
                "sendbyte_dataitems": {"Code APV": {"firstbyte": 3}}}],
            "data": {"Code APV": {"bitscount": 48, "bytescount": 6}}
        }"#
        .as_bytes(),
    )
    .unwrap();
    let mut car = Fake::new(&[("3B086596FF1D0731", "7B08")]);
    let mut plugin = (find("megane2-cards").unwrap().make)();
    let fields = BTreeMap::from([("pin".to_owned(), "6596ff1d0731".to_owned())]);
    plugin
        .act("after-sales", &fields, &mut Ecu::new(&mut car, &file, true))
        .unwrap();
    assert_eq!(car.log, ["can 745", "3B086596FF1D0731"]);
}

/// The view's buttons, the fields' included.
fn actions(view: &View) -> Vec<&Action> {
    let beside_fields = view.fields.iter().filter_map(|field| field.action.as_ref());
    view.actions.iter().chain(beside_fields).collect()
}

#[test]
fn lists_each_plugin_once_with_a_window() {
    let ids: BTreeSet<_> = all().iter().map(|info| info.id).collect();
    assert_eq!(ids.len(), all().len());
    for info in all() {
        assert_eq!(find(info.id).unwrap().id, info.id);
        let plugin = (info.make)();
        let view = plugin.view();
        let actions = actions(&view);
        let unique: BTreeSet<_> = actions.iter().map(|action| action.id).collect();
        assert_eq!(unique.len(), actions.len(), "{}", info.id);
        for action in actions {
            assert_eq!(
                action.danger,
                action.confirm.is_some(),
                "{}: {}",
                info.id,
                action.id
            );
        }
        serde_json::to_string(&view).unwrap();
        assert!(!plugin.uses().is_empty());
    }
    assert!(find("no-such-plugin").is_none());
}

/// Any ECU: says yes to everything, with zeros for data.
struct Echo;

impl Adapter for Echo {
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
        let mut reply = payload.to_vec();
        reply[0] += 0x40;
        reply.resize(64, 0);
        Ok(reply)
    }
}

/// Checks every plugin against a real database: `DIAGALLY_ECU_ZIP=path/to/ecu.zip
/// cargo test -p plugins -- --ignored`.
#[test]
#[ignore = "needs a real ecu.zip"]
fn works_with_the_database() {
    let path = std::env::var("DIAGALLY_ECU_ZIP").expect("DIAGALLY_ECU_ZIP");
    let mut db = Database::open(path).unwrap();
    let mut problems = Vec::new();
    for info in all() {
        let file = db.ecu_file(&format!("{}.json", info.ecu)).unwrap();
        let mut plugin = (info.make)();
        for (name, data) in plugin.uses() {
            let Some(request) = file.request(name) else {
                problems.push(format!("{}: request {name:?}", info.id));
                continue;
            };
            for data in data {
                if !request.inputs.contains_key(data) && !request.outputs.contains_key(data) {
                    problems.push(format!("{}: {name:?} data {data:?}", info.id));
                }
            }
        }

        // Every action builds its requests from this file.
        let mut echo = Echo;
        let mut ecu = Ecu::new(&mut echo, &file, true);
        plugin.open(&mut ecu).unwrap();
        let view = plugin.view();
        let mut fields: BTreeMap<_, _> = view
            .fields
            .iter()
            .map(|f| (f.id.to_owned(), f.value.clone()))
            .collect();
        fields.insert("new-vin".into(), "0".repeat(17));
        let ids = actions(&view).into_iter().map(|action| action.id);
        let ids: Vec<_> = ids
            .chain(view.fields.iter().filter_map(|f| f.on_change))
            .chain(view.poll.map(|(id, _)| id))
            .collect();
        for id in ids {
            plugin.act(id, &fields, &mut ecu).unwrap();
            if let Some(Status { text, .. }) = plugin.view().status {
                let unbuilt = ["invalid", "out of range", "not supported", "has no"];
                if unbuilt.iter().any(|problem| text.contains(problem)) {
                    problems.push(format!("{}: {id}: {text}", info.id));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
