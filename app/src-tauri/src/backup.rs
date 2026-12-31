//! Native dialogs run from the same worker as the pending change.
use diag::session::backup::{Backup, Choice, Failure, Prompt};
use serde::Deserialize;
use std::io::{self, Write};
use std::path::Path;
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogResult};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Deserialize)]
pub struct Labels {
    title: String,
    question: String,
    save: String,
    skip: String,
    cancel: String,
    retry: String,
    cancelled: String,
    failed: String,
    incomplete: String,
}

pub struct Dialog {
    pub app: AppHandle,
    pub labels: Labels,
}

impl Prompt for Dialog {
    fn choose(&self) -> Choice {
        let t = &self.labels;
        let result = self
            .app
            .dialog()
            .message(&t.question)
            .title(&t.title)
            .buttons(MessageDialogButtons::YesNoCancelCustom(
                t.save.clone(),
                t.skip.clone(),
                t.cancel.clone(),
            ))
            .blocking_show_with_result();
        match result {
            MessageDialogResult::Custom(s) if s == t.cancel => Choice::Cancel,
            MessageDialogResult::Custom(s) if s == t.save => Choice::Save,
            MessageDialogResult::Custom(s) if s == t.skip => Choice::Skip,
            _ => Choice::Cancel,
        }
    }

    fn save(&self, backup: &Backup) -> Result<(), Failure> {
        let time = OffsetDateTime::from(backup.time);
        let name = format!("diagally-settings-{}.json", time.unix_timestamp());
        let file = self
            .app
            .dialog()
            .file()
            .add_filter("JSON", &["json"])
            .set_file_name(name)
            .blocking_save_file()
            .ok_or(Failure::Cancelled)?;
        let path = file.into_path().map_err(|_| Failure::Save)?;
        save_file(&path, backup).map_err(|_| Failure::Save)
    }

    fn retry(&self, failure: Failure) -> bool {
        let t = &self.labels;
        let message = match failure {
            Failure::Cancelled => &t.cancelled,
            Failure::Save => &t.failed,
            Failure::Incomplete => &t.incomplete,
        };
        self.app
            .dialog()
            .message(message)
            .title(&t.title)
            .buttons(MessageDialogButtons::OkCancelCustom(
                t.retry.clone(),
                t.cancel.clone(),
            ))
            .blocking_show()
    }
}

fn save_file(path: &Path, backup: &Backup) -> io::Result<()> {
    let time = OffsetDateTime::from(backup.time)
        .format(&Rfc3339)
        .map_err(io::Error::other)?;
    let report = serde_json::json!({
        "control_unit": backup.unit,
        "address": backup.target.address,
        "identity": backup.target.ident,
        "read_at": time,
        "original_settings": backup.settings,
        "metadata": {
            "vehicle_fingerprint": backup.vehicle_fingerprint,
            "definition": backup.target.definition.as_ref().map(|(href,_)| href),
            "bus": backup.target.bus,
            "route": backup.target.can_route,
            "second_line": backup.second_line,
        },
    });
    // A retry must never truncate a previous backup. Surface delayed write
    // failures before allowing the pending change to proceed.
    let mut file = std::fs::File::create_new(path)?;
    serde_json::to_writer_pretty(&mut file, &report)?;
    writeln!(file)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use diag::session::backup::{Original, Record};

    #[test]
    fn backup_file_preserves_identity_time_and_missing_values_without_overwriting() {
        let backup = Backup {
            time: std::time::UNIX_EPOCH,
            unit: "Doors".into(),
            target: diag::session::Found {
                address: "26".into(),
                ident: diag::db::AutoIdent {
                    supplier_code: "Example".into(),
                    ..Default::default()
                },
                definition: Some(("doors.json".into(), diag::db::Match::Exact)),
                bus: diag::db::Protocol::Can,
                can_route: Some(diag::session::CanRoute {
                    tx: "745".into(),
                    rx: "765".into(),
                }),
            },
            second_line: Some(true),
            vehicle_fingerprint: Some("example".into()),
            settings: vec![Original {
                record: Some(Record::Local(1)),
                bytes: Some("005A".into()),
                values: [("Limit".into(), Some("90".into())), ("Lock".into(), None)].into(),
            }],
        };
        let path = std::env::temp_dir().join(format!(
            "diagally-settings-test-{}.json",
            std::process::id()
        ));
        save_file(&path, &backup).unwrap();
        assert_eq!(
            save_file(&path, &backup).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        let file: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(file["read_at"], "1970-01-01T00:00:00Z");
        assert_eq!(file["control_unit"], "Doors");
        assert_eq!(file["identity"]["supplier_code"], "Example");
        assert_eq!(file["metadata"]["vehicle_fingerprint"], "example");
        assert_eq!(file["metadata"]["definition"], "doors.json");
        assert_eq!(file["metadata"]["bus"], "CAN");
        assert_eq!(file["metadata"]["route"]["tx"], "745");
        assert_eq!(file["metadata"]["second_line"], true);
        assert_eq!(file["original_settings"][0]["record"]["local"], 1);
        assert_eq!(
            file["original_settings"][0]["values"],
            serde_json::json!({"Limit":"90","Lock":null})
        );
    }
}
