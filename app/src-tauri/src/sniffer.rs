//! The CAN sniffer: one frame of a CAN message list, decoded as the bus
//! carries it. Port of ddt4all's sniffer (`ui/sniffer`).

use std::collections::BTreeMap;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use diag::db::{EcuEntry, EcuFile, Protocol};
use diag::elm::CanBitRate;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{Result, load_settings, session, text, work};

/// How often values heard are sent to the window, at most.
const SHOWN_EVERY: Duration = Duration::from_millis(100);

/// Stops the sniffer. Kept apart from `State`, which sniffing holds.
#[derive(Default)]
pub struct SnifferControl(AtomicBool);

/// A CAN message list in the database.
#[derive(Serialize)]
pub struct MessageList {
    href: String,
    name: String,
}

/// A frame of a message list, and the values it carries.
#[derive(Serialize)]
pub struct Frame {
    name: String,
    /// Its CAN ID, in hex.
    id: String,
    values: Vec<Value>,
}

#[derive(Serialize)]
pub struct Value {
    name: String,
    unit: String,
}

/// A list of the messages on a CAN bus rather than an ECU, as ddt4all tells them.
fn is_message_list(entry: &EcuEntry) -> bool {
    entry.protocol == Protocol::Can && matches!(entry.address.as_str(), "00" | "FF")
}

/// The database's CAN message lists with frames to listen for: those of the
/// vehicle chosen for scanning first, then by name. Some lists only name a bus
/// speed, with no frames.
#[tauri::command]
pub async fn message_lists(app: AppHandle) -> Result<Vec<MessageList>> {
    work(app, |state, app| {
        let db = state.db.as_mut().ok_or("Not connected")?;
        let vehicle = load_settings(app).vehicle;
        let fitted = |entry: &EcuEntry| !vehicle.is_empty() && entry.is_for(&vehicle);
        let mut lists: Vec<_> = db
            .ecus
            .iter()
            .filter(|(_, entry)| is_message_list(entry))
            .map(|(href, entry)| (!fitted(entry), entry.name.clone(), href.clone()))
            .collect();
        lists.sort();
        Ok(lists
            .into_iter()
            .filter(|(_, _, href)| {
                db.ecu_file(href)
                    .is_ok_and(|file| !frames(&file).is_empty())
            })
            .map(|(_, name, href)| MessageList { href, name })
            .collect())
    })
    .await
}

/// The frames of message list `href`.
#[tauri::command]
pub async fn message_frames(app: AppHandle, href: String) -> Result<Vec<Frame>> {
    work(app, move |state, _| {
        let db = state.db.as_mut().ok_or("Not connected")?;
        Ok(frames(&db.ecu_file(&href).map_err(text)?))
    })
    .await
}

/// A message list's frames, by name. Those the diagnostic tool sends (DTOOL)
/// are left out, as in ddt4all.
fn frames(file: &EcuFile) -> Vec<Frame> {
    let mut frames: Vec<_> = file
        .requests
        .iter()
        .filter(|request| !request.name.to_uppercase().contains("DTOOL"))
        .map(|request| Frame {
            name: request.name.clone(),
            id: request.sent_bytes.clone(),
            values: request
                .outputs
                .keys()
                .map(|name| Value {
                    name: name.clone(),
                    unit: file
                        .data
                        .get(name)
                        .map(|data| data.unit.clone())
                        .unwrap_or_default(),
                })
                .collect(),
        })
        .collect();
    frames.sort_by(|a, b| a.name.cmp(&b.name));
    frames
}

/// Listens for frame `frame` of message list `href` until `stop_sniffing`. The
/// values heard come as "sniffer-values" events, at most every 100 ms.
#[tauri::command]
pub async fn sniff(app: AppHandle, href: String, frame: String) -> Result<()> {
    app.state::<SnifferControl>()
        .0
        .store(false, Ordering::Relaxed);
    work(app, move |state, app| {
        let db = state.db.as_mut().ok_or("Not connected")?;
        let file = db.ecu_file(&href).map_err(text)?;
        let request = file
            .request(&frame)
            .ok_or("That frame is not in the list")?;
        let rate = match file.obd.baudrate {
            250_000 => CanBitRate::Kbps250,
            500_000 => CanBitRate::Kbps500,
            other => return Err(format!("{} kbit/s isn't supported", other / 1000)),
        };
        let control = app.state::<SnifferControl>();
        let (mut heard, mut shown) = (BTreeMap::new(), Instant::now());
        let mut each = |data: Option<&[u8]>| {
            for (name, value) in data
                .map(|data| file.decode_response(request, data))
                .into_iter()
                .flatten()
            {
                if let Some(value) = value {
                    heard.insert(name, value);
                }
            }
            if !heard.is_empty() && shown.elapsed() >= SHOWN_EVERY {
                let _ = app.emit("sniffer-values", std::mem::take(&mut heard));
                shown = Instant::now();
            }
            if control.0.load(Ordering::Relaxed) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        };
        session(state)?
            .run_on_adapter(|adapter| adapter.sniff(&request.sent_bytes, rate, &mut each))
            .map_err(text)?
            .map_err(text)
    })
    .await
}

/// Stops the sniffer within 100 ms.
#[tauri::command]
pub fn stop_sniffing(control: tauri::State<SnifferControl>) {
    control.0.store(true, Ordering::Relaxed);
}
