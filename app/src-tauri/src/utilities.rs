//! The Utilities dialog's commands: ddt4all's CRC calculator and DDT2000
//! command macros.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use diag::macros::{self, Console, Definitions};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{Result, session, text, work};

/// The CRC some ECUs keep beside the VIN.
#[tauri::command]
pub fn vin_crc(vin: String) -> String {
    diag::vin::crc(&vin)
}

/// What the user does to a running macro: kept apart from the app's state,
/// which the macro holds while it runs.
#[derive(Default)]
pub struct MacroControl {
    stop: AtomicBool,
    /// The key last typed, until an `if_key` takes it.
    key: Mutex<Option<String>>,
}

/// A line of a macro's output, or `clear` for `cls`, as "macro-output" events.
#[derive(Clone, Serialize)]
struct Output {
    clear: bool,
    text: String,
}

struct AppConsole<'a> {
    app: &'a AppHandle,
    control: &'a MacroControl,
}

impl Console for AppConsole<'_> {
    fn print(&mut self, text: &str) {
        let line = Output {
            clear: false,
            text: text.to_owned(),
        };
        let _ = self.app.emit("macro-output", line);
    }

    fn clear(&mut self) {
        let _ = self.app.emit(
            "macro-output",
            Output {
                clear: true,
                text: String::new(),
            },
        );
    }

    fn take_key(&mut self, key: &str) -> bool {
        let mut typed = self.control.key.lock().unwrap_or_else(|e| e.into_inner());
        let matches = typed.as_deref() == Some(key);
        if matches {
            *typed = None;
        }
        matches
    }

    fn stopped(&self) -> bool {
        self.control.stop.load(Ordering::Relaxed)
    }
}

/// Runs the DDT2000 command macro at `path` on the adapter, in Expert mode only:
/// it sends requests as written. Macros and variables come from the `.txt`
/// files beside it and in the folder above, where DDT2000 keeps `init.txt`;
/// included files are found in the same two folders. Its output comes as
/// "macro-output" events. The open ECU is connected again afterwards.
#[tauri::command]
pub async fn run_macro(app: AppHandle, path: String) -> Result<()> {
    let control = app.state::<MacroControl>();
    control.stop.store(false, Ordering::Relaxed);
    *control.key.lock().unwrap_or_else(|e| e.into_inner()) = None;
    work(app, move |state, app| {
        if !state.expert {
            return Err("Turn on Expert mode to run macros: they can change ECUs".into());
        }
        let file = PathBuf::from(&path);
        let folders: Vec<&Path> = file
            .parent()
            .into_iter()
            .flat_map(Path::ancestors)
            .take(2)
            .collect();
        let mut definitions = Definitions::default();
        // The folder above first, so the macro's own folder can redefine.
        for folder in folders.iter().rev() {
            for (name, contents) in text_files(folder) {
                definitions.add(&contents, &name).map_err(text)?;
            }
        }
        let contents = read(&file).ok_or_else(|| format!("Cannot read {path}"))?;
        let mut include = |name: &str| folders.iter().find_map(|folder| read(&folder.join(name)));
        let lines = macros::expand(&contents, &mut include).map_err(text)?;
        let control = app.state::<MacroControl>();
        let mut console = AppConsole {
            app,
            control: &control,
        };
        session(state)?
            .run_on_adapter(|adapter| macros::run(adapter, &definitions, &lines, &mut console))
            .map_err(text)?
            .map_err(text)
    })
    .await
}

/// Hands a typed key to the running macro's `if_key` lines.
#[tauri::command]
pub fn macro_key(control: tauri::State<MacroControl>, key: String) {
    *control.key.lock().unwrap_or_else(|e| e.into_inner()) = Some(key);
}

/// Stops the running macro at its next line, or during a wait.
#[tauri::command]
pub fn stop_macro(control: tauri::State<MacroControl>) {
    control.stop.store(true, Ordering::Relaxed);
}

/// A text file, read as ddt4all does: UTF-8, anything else replaced.
fn read(path: &Path) -> Option<String> {
    fs::read(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The `.txt` files in `folder`, by name.
fn text_files(folder: &Path) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("txt"))
        })
        .filter_map(|path| {
            Some((
                path.file_name()?.to_string_lossy().into_owned(),
                read(&path)?,
            ))
        })
        .collect();
    files.sort();
    files
}
