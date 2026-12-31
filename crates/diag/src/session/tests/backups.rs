use super::*;
use crate::session::backup::{Backup, Choice, Failure, Prompt};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Dialog {
    saved: Mutex<Vec<Backup>>,
    failure: Option<Failure>,
    swap: Option<Arc<AtomicBool>>,
    retry: AtomicBool,
    skip: bool,
    cancel: bool,
}

impl Prompt for Dialog {
    fn choose(&self) -> Choice {
        if self.cancel {
            Choice::Cancel
        } else if self.skip {
            Choice::Skip
        } else {
            Choice::Save
        }
    }

    fn save(&self, backup: &Backup) -> Result<(), Failure> {
        let mut saved = self.saved.lock().unwrap();
        saved.push(backup.clone());
        if let Some(swap) = &self.swap {
            swap.store(true, Ordering::Relaxed);
        }
        if saved.len() == 1
            && let Some(e) = self.failure
        {
            return Err(e);
        }
        Ok(())
    }

    fn retry(&self, _: Failure) -> bool {
        self.retry.swap(false, Ordering::Relaxed)
    }
}

fn configured(reply: &str) -> Session<Fake> {
    let mut session = opened();
    session.expert = true;
    session.adapter = session.adapter.answers("745", &[("220100", reply)]);
    let file = &mut session.ecu.as_mut().unwrap().file;
    file.requests.push(
        serde_json::from_value(json!({
            "name":"ReadLimit", "sentbytes":"220100",
            "receivebyte_dataitems":{"Limit":{"firstbyte":4}}
        }))
        .unwrap(),
    );
    session
}

const WRITE: &[u8] = &[0x2e, 1, 0, 130];

fn writes(session: &Session<Fake>) -> usize {
    session
        .adapter
        .log
        .iter()
        .filter(|s| s.starts_with("2E") || s.starts_with("3B"))
        .count()
}

#[test]
fn backup_cancellation_stops_opening_actions_and_polling_never_writes() {
    let mut session = configured("620100005A");
    let dialog = Arc::new(Dialog {
        cancel: true,
        ..Default::default()
    });
    session.backup = Some(dialog.clone());
    let mut screen = screen();
    screen.presend.extend(screen.buttons[0].send.clone());
    screen.displays[0].request = "WriteLimit".into();
    assert!(matches!(
        session.open_screen(&screen),
        Err(Error::Adapter(elm::Error::BackupStopped))
    ));
    assert!(!session.adapter.log.iter().any(|s| s == "2102"));
    session.read_screen(&screen).unwrap();
    assert!(dialog.saved.lock().unwrap().is_empty());
    assert_eq!(writes(&session), 0);
}

#[test]
fn backup_reads_fresh_settings_before_a_button_changes_anything() {
    let mut session = configured("620100005A");
    let dialog = Arc::new(Dialog::default());
    session.backup = Some(dialog.clone());
    let before = std::time::SystemTime::now();
    session
        .press_button(
            &screen().buttons[0],
            &BTreeMap::from([("Limit".into(), "130".into())]),
        )
        .unwrap();
    let saved = dialog.saved.lock().unwrap();
    let backup = &saved[0];
    assert!(backup.time >= before);
    assert_eq!(backup.target.ident.supplier_code.trim(), "CONTI");
    assert_eq!(backup.vehicle_fingerprint.len(), 64);
    assert_eq!(backup.second_line, Some(false));
    assert_eq!(backup.settings[0].values["Limit"].as_deref(), Some("90"));
    assert_eq!(backup.settings[0].bytes.as_deref(), Some("005A"));
    assert_eq!(writes(&session), 1);
}

#[test]
fn unnamed_backup_records_keep_their_numbers_independent_of_order() {
    let mut session = configured("620100005A");
    session.adapter = session
        .adapter
        .answers("745", &[("220200", "62020055"), ("220300", "62030066")]);
    let file = &mut session.ecu.as_mut().unwrap().file;
    let mut button = screen().buttons.remove(0);
    button.send.clear();
    for (name, bytes) in [("A", "2E030000"), ("B", "2E020000")] {
        file.requests
            .push(serde_json::from_value(json!({"name":name,"sentbytes":bytes})).unwrap());
        button.send.push(crate::db::Send {
            request: name.into(),
            delay: "0".into(),
        });
    }
    let dialog = Arc::new(Dialog {
        failure: Some(Failure::Cancelled),
        ..Dialog::default()
    });
    session.backup = Some(dialog.clone());
    assert!(session.press_button(&button, &BTreeMap::new()).is_err());
    let saved = dialog.saved.lock().unwrap();
    let records = serde_json::to_value(&saved[0].settings).unwrap();
    for (number, bytes) in [(0x0200, "55"), (0x0300, "66")] {
        let record = records
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["record"]["standard"] == number)
            .unwrap();
        assert_eq!(record["values"], json!({}));
        assert_eq!(record["bytes"], bytes);
    }
    assert_eq!(writes(&session), 0);
}

#[test]
fn backup_marks_unreadable_settings_and_stops_the_whole_button() {
    for reply in ["7F2231", "620101005A", "62010000", ""] {
        let mut session = configured(reply);
        let dialog = Arc::new(Dialog::default());
        session.backup = Some(dialog.clone());
        let file = &mut session.ecu.as_mut().unwrap().file;
        file.requests
            .push(serde_json::from_value(json!({"name":"First","sentbytes":"3B010000"})).unwrap());
        let mut button = screen().buttons.remove(0);
        let mut first = button.send[0].clone();
        first.request = "First".into();
        button.send.insert(0, first);
        assert!(
            session
                .press_button(&button, &BTreeMap::from([("Limit".into(), "130".into())]))
                .is_err()
        );
        let saved = dialog.saved.lock().unwrap();
        assert_eq!(saved[0].settings[0].values["Speed"].as_deref(), Some("80"));
        assert_eq!(saved[0].settings[1].values["Limit"], None);
        assert_eq!(writes(&session), 0);
    }
}

#[test]
fn backup_cancel_or_failed_save_never_falls_through_and_retry_reads_again() {
    for failure in [Failure::Cancelled, Failure::Save] {
        for retry in [false, true] {
            let mut session = configured("620100005A");
            session.backup = Some(Arc::new(Dialog {
                failure: Some(failure),
                retry: AtomicBool::new(retry),
                ..Dialog::default()
            }));
            assert_eq!(session.send_command(WRITE).is_ok(), retry);
            assert_eq!(writes(&session), usize::from(retry));
            assert_eq!(
                session
                    .adapter
                    .log
                    .iter()
                    .filter(|s| *s == "220100")
                    .count(),
                1 + usize::from(retry)
            );
        }
    }
}

#[test]
fn backup_rechecks_the_ecu_after_saving_even_for_utilities() {
    for utility in [false, true] {
        let mut session = configured("620100005A");
        let dialog = Arc::new(Dialog {
            swap: Some(session.adapter.replaced.clone()),
            ..Dialog::default()
        });
        session.backup = Some(dialog.clone());
        if utility {
            let mut file = session.ecu.take().unwrap().file;
            file.name = "Macro target".into();
            session.run_utility(
                UtilitySource::Macro(&mut |href| {
                    assert_eq!(href, "UCH.json");
                    Some(file.clone())
                }),
                |adapter| {
                    adapter.connect_can("26", "745", "765", None).unwrap();
                    assert!(matches!(
                        adapter.request(WRITE),
                        Err(elm::Error::UnverifiedTarget)
                    ));
                },
            );
            let saved = dialog.saved.lock().unwrap();
            assert_eq!(saved[0].unit, "Macro target");
            assert_eq!(saved[0].settings[0].values["Limit"].as_deref(), Some("90"));
        } else {
            assert!(matches!(
                session.send_command(WRITE),
                Err(Error::Adapter(elm::Error::UnverifiedTarget))
            ));
        }
        assert_eq!(writes(&session), 0);
    }
}

#[test]
fn explicitly_skipping_backup_still_requires_write_mode_and_verification() {
    let mut session = configured("7F2231");
    session.backup = Some(Arc::new(Dialog {
        skip: true,
        ..Dialog::default()
    }));
    session.expert = false;
    assert!(session.send_command(WRITE).is_err());
    session.expert = true;
    session.send_command(WRITE).unwrap();
    session.adapter.replaced.store(true, Ordering::Relaxed);
    assert!(session.send_command(WRITE).is_err());
    assert_eq!(writes(&session), 1);
    assert!(!session.adapter.log.iter().any(|s| s == "220100"));
}
