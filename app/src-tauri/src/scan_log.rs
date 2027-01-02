//! Local operation summaries alongside the byte-level adapter traces.
//! Record only selected fields. Whole results can contain VINs, calibration
//! identifiers, definition names, clear confirmations and sensor values.
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::Instant;

use diag::{elm, identification::VehicleInformation, obd, session::Error};
use serde_json::{Value, json};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::{DiagSession, Found, match_details};

#[derive(Default)]
pub(crate) struct Log {
    file: Option<File>,
    connection: String,
}

fn open(dir: &Path) -> std::io::Result<File> {
    fs::create_dir_all(dir)?;
    let path = dir.join("scan-events.jsonl");
    if fs::metadata(&path).is_ok_and(|m| m.len() >= 20 << 20) {
        fs::rename(&path, dir.join("scan-events.previous.jsonl"))?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}

#[derive(Default)]
struct Counts {
    requests: u64,
    mode_01: u64,
    uds_f4: u64,
    negative: u64,
    pending: u64,
    silent: u64,
    silent_ms: u128,
    can: u64,
    timeouts: u64,
}

impl From<&elm::Activity> for Counts {
    fn from(a: &elm::Activity) -> Self {
        Self {
            requests: a.requests,
            mode_01: a.mode_01,
            uds_f4: a.uds_f4,
            negative: a.negative,
            pending: a.pending_timeouts,
            silent: a.no_data,
            silent_ms: a.no_data_time.as_millis(),
            can: a.can,
            timeouts: a.timeouts,
        }
    }
}

impl Counts {
    fn since(&self, before: &Self) -> Value {
        json!({
            "requests": self.requests - before.requests,
            "mode_01": self.mode_01 - before.mode_01,
            "uds_f4": self.uds_f4 - before.uds_f4,
            "negative": self.negative - before.negative,
            "pending_timeouts": self.pending - before.pending,
            "no_data": self.silent - before.silent,
            "no_data_ms": self.silent_ms - before.silent_ms,
            "can_errors": self.can - before.can,
            "prompt_timeouts": self.timeouts - before.timeouts,
        })
    }
}

fn outcome(error: Option<&Error>) -> &'static str {
    match error {
        None => "ok",
        Some(Error::Cancelled) => "cancelled",
        Some(Error::CommunicationLost) => "communication_lost",
        Some(Error::Missing(_)) => "missing_definition_data",
        Some(Error::Undecodable) => "undecodable",
        Some(Error::Refused(_)) => "refused",
        Some(Error::Adapter(e)) if e.requires_reconnect() => "connection_lost",
        Some(Error::Adapter(elm::Error::PendingTimeout)) => "pending_timeout",
        Some(Error::Adapter(elm::Error::Adapter(s))) if s == "NO DATA" => "no_data",
        Some(Error::Adapter(elm::Error::Adapter(s))) if s == "CAN ERROR" => "can_error",
        Some(Error::Adapter(elm::Error::UnsupportedService) | Error::Unsupported(_)) => {
            "unsupported"
        }
        Some(_) => "failed",
    }
}

impl Log {
    pub fn start(dir: &Path) -> Self {
        Self {
            file: open(dir).ok(),
            connection: OffsetDateTime::now_utc().unix_timestamp_nanos().to_string(),
        }
    }

    pub fn connection(&mut self, operation: &str, connected: bool) {
        self.write(
            operation,
            json!({
                "connected": connected,
                "version": env!("CARGO_PKG_VERSION"),
                "revision": option_env!("GITHUB_SHA"),
            }),
        );
    }

    fn write(&mut self, operation: &str, mut event: Value) {
        if let Some(file) = &mut self.file {
            event["schema"] = json!(1);
            event["connection"] = json!(self.connection);
            event["utc"] = json!(OffsetDateTime::now_utc().format(&Rfc3339).ok());
            event["operation"] = json!(operation);
            // A logging failure must never change the result or repeat a read.
            let line = format!("{event}\n");
            if file.write_all(line.as_bytes()).is_err() {
                self.file = None;
            }
        }
    }

    /// A retry after reconnect gets its own row and generation. Counters
    /// include optional reads that failed even when the operation succeeded.
    pub fn measure<T>(
        &mut self,
        session: &mut DiagSession,
        operation: &str,
        job: impl FnOnce(&mut DiagSession) -> Result<T, Error>,
        details: impl FnOnce(Option<&T>) -> Value,
    ) -> Result<T, Error> {
        if self.file.is_none() {
            return job(session);
        }
        let before = session.activity().map(Counts::from);
        let generation = session.generation();
        let start = Instant::now();
        let result = job(session);
        let elapsed = start.elapsed();
        let counters = session
            .activity()
            .zip(before)
            .map(|(a, b)| Counts::from(a).since(&b));
        self.write(
            operation,
            json!({
                "generation": generation,
                "elapsed_ms": elapsed.as_millis(),
                "outcome": outcome(result.as_ref().err()),
                "adapter": counters,
                "details": details(result.as_ref().ok()),
            }),
        );
        result
    }
}

pub fn discovery(project: Option<&str>, found: &[Found], (done, total): (usize, usize)) -> Value {
    // Project codes come from a user-supplied database. Do not copy free text.
    let project = project.filter(|s| s.len() <= 12 && s.bytes().all(|b| b.is_ascii_alphanumeric()));
    let units: Vec<_> = found
        .iter()
        .map(|c| {
            json!({
                "address": c.address, "bus": c.bus, "match": match_details(c).0,
                "route": c.can_route,
            })
        })
        .collect();
    json!({"project": project, "completed": done, "total": total, "units": units})
}

pub fn identification(info: &VehicleInformation) -> Value {
    let vins: std::collections::BTreeSet<_> = info
        .obd
        .iter()
        .filter_map(|r| r.vin.as_ref())
        .chain(info.uds.iter().filter_map(|r| r.vin.as_ref()))
        .chain(info.gateway_vin.as_ref())
        .collect();
    json!({
        "distinct_vins": vins.len(),
        "obd_units": info.obd.len(),
        "uds_units": info.uds.len(),
        "calibration_ids": info.obd.iter().map(|r| r.calibration_ids.len()).sum::<usize>(),
        "verification_numbers": info.obd.iter().map(|r| r.calibration_verification_numbers.len()).sum::<usize>(),
    })
}

pub fn faults(report: &obd::Faults) -> Value {
    json!({
        "second_line": report.second_line,
        "services": report.services,
        "codes": report.codes.len(),
        "kwp_codes": report.kwp_codes.len(),
        "readiness": report.readiness.iter().filter(|r| r.lamp.is_some()).count(),
    })
}

pub fn inspection(c: &obd::InspectionCounters) -> Value {
    json!({
        "odometers": c.odometers.len(),
        "freeze_frames": c.frames.len(),
        "engine_hours": c.engine_hours.is_some(),
        "ignition_cycles": c.ignition_cycles.is_some(),
        "distance_since_clear": c.distance_since_clear_km.is_some(),
        "trips_since_clear": c.trips_since_clear.is_some(),
        "voltage": c.voltage.is_some(),
        "warmups": c.warmups.is_some(),
        "regen_distance": c.regen_km.is_some(),
        "regen_time": c.regen_minutes.is_some(),
        "traction_health": c.traction_health.is_some(),
        "cell_spread": c.cell_spread_mv.is_some(),
        "since_programming": c.since_programming_km.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use diag::{db::Database, identification::ObdInformation, sim::Simulator};

    #[test]
    fn discovery_keeps_route_aliases_without_definition_names_or_identifiers() {
        let mut unit = Found {
            address: "A1".into(),
            bus: diag::db::Protocol::Can,
            definition: Some(("private-file".into(), diag::db::Match::Exact)),
            ident: diag::db::AutoIdent {
                version: "private-id".into(),
                ..Default::default()
            },
            can_route: Some(diag::session::CanRoute {
                tx: "711".into(),
                rx: "719".into(),
            }),
        };
        let first = unit.clone();
        unit.address = "A2".into();
        unit.definition = None;
        let details = discovery(Some("private project"), &[first, unit], (6, 6));
        assert!(!details.to_string().contains("private"));
        let units = &details["units"];
        assert_eq!(units[0]["match"], "exact");
        assert_eq!(units[1]["match"], "unknown");
        assert_eq!(units[0]["route"]["tx"], "711");
        assert_eq!(units[0]["route"], units[1]["route"]);
    }

    #[test]
    fn logs_per_operation_deltas_including_recovered_failures() {
        let mut a = elm::Activity {
            no_data: 10,
            no_data_time: std::time::Duration::from_millis(300),
            ..Default::default()
        };
        let before = Counts::from(&a);
        a.requests += 3;
        a.negative += 1;
        a.no_data += 1;
        a.no_data_time += std::time::Duration::from_millis(125);
        let delta = Counts::from(&a).since(&before);
        assert_eq!(delta["requests"], 3);
        assert_eq!(delta["negative"], 1);
        assert_eq!(delta["no_data"], 1);
        assert_eq!(delta["no_data_ms"], 125);
    }

    #[test]
    fn records_dated_results_and_cancellations_without_vehicle_or_error_text() {
        let dir = std::env::temp_dir().join(format!(
            "diagally-events-{}",
            OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        let mut log = Log::start(&dir);
        let mut session = DiagSession::new(Box::new(Simulator::new(Database::empty())));
        let info = VehicleInformation {
            gateway_vin: Some("private-a".into()),
            obd: vec![ObdInformation {
                ecu: "7E0",
                vin: Some("private-b".into()),
                ecu_name: None,
                calibration_ids: vec!["private-c".into()],
                calibration_verification_numbers: vec![],
            }],
            ..Default::default()
        };
        log.measure(
            &mut session,
            "identify",
            |_| Ok(info),
            |r| json!(r.map(identification)),
        )
        .unwrap();
        for error in [Error::Cancelled, Error::Missing("private-d".into())] {
            assert!(
                log.measure::<()>(&mut session, "scan", |_| Err(error), |_| Value::Null)
                    .is_err()
            );
        }
        drop(log);
        let path = dir.join("scan-events.jsonl");
        let text = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
        assert!(!text.contains("private"));
        let rows: Vec<Value> = text
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(rows[0]["details"]["distinct_vins"], 2);
        assert_eq!(rows[0]["details"]["calibration_ids"], 1);
        assert_eq!(rows[0]["outcome"], "ok");
        assert_eq!(rows[1]["outcome"], "cancelled");
        assert_eq!(rows[2]["outcome"], "missing_definition_data");
        assert_eq!(rows[0]["connection"], rows[2]["connection"]);
        assert!(rows[0]["utc"].as_str().unwrap().ends_with('Z'));
    }

    #[test]
    fn an_unavailable_log_still_runs_the_read_once() {
        let mut log = Log::start(&std::env::current_exe().unwrap());
        let mut session = DiagSession::new(Box::new(Simulator::new(Database::empty())));
        let mut reads = 0;
        let result = log.measure(
            &mut session,
            "read",
            |_| {
                reads += 1;
                Ok(123)
            },
            |_| panic!("no log destination"),
        );
        assert_eq!(result.unwrap(), 123);
        assert_eq!(reads, 1);
    }
}
