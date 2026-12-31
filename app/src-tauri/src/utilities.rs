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

fn library(folder: &Path) -> Result<Definitions> {
    let mut definitions = Definitions::default();
    for dir in folder
        .ancestors()
        .take(2)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        for (name, contents) in text_files(dir) {
            definitions.add(&contents, &name).map_err(text)?;
        }
    }
    Ok(definitions)
}

#[derive(Serialize)]
pub struct Catalog {
    files: Vec<String>,
    names: Vec<String>,
}

#[tauri::command]
pub fn macro_catalog(folder: PathBuf) -> Result<Catalog> {
    let mut files: Vec<_> = fs::read_dir(&folder)
        .map_err(text)?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("cmd"))
        })
        .filter_map(|path| path.into_os_string().into_string().ok())
        .collect();
    files.sort();
    Ok(Catalog {
        files,
        names: library(&folder)?.macros.into_keys().collect(),
    })
}

/// Runs the DDT2000 command macro at `path` on the adapter, in Write Mode only:
/// it sends requests as written. Macros and variables come from the `.txt`
/// files beside it and in the folder above, where DDT2000 keeps `init.txt`;
/// included files are found in the same two folders. Its output comes as
/// "macro-output" events. The open ECU is connected again afterwards.
#[tauri::command]
pub async fn run_macro(
    app: AppHandle,
    path: String,
    name: Option<String>,
    trace: Option<bool>,
) -> Result<()> {
    let control = app.state::<MacroControl>();
    control.stop.store(false, Ordering::Relaxed);
    *control.key.lock().unwrap_or_else(|e| e.into_inner()) = None;
    work(app, move |state, app| {
        if state.write_mode.is_none() {
            return Err("Write Mode needed".into());
        }
        let file = PathBuf::from(&path);
        let folder = if name.is_some() {
            file.as_path()
        } else {
            file.parent().ok_or("No folder")?
        };
        let definitions = library(folder)?;
        let lines;
        let invocation = if let Some(name) = name {
            definitions.invocation(&name).ok_or("Missing macro")?
        } else {
            let contents = read(&file).ok_or_else(|| format!("Cannot read {path}"))?;
            let mut include = |name: &str| {
                folder
                    .ancestors()
                    .take(2)
                    .find_map(|dir| read(&dir.join(name)))
            };
            lines = macros::expand(&contents, &mut include).map_err(text)?;
            macros::Invocation::Commands(&lines)
        };
        let log = if trace == Some(true) && session(state)?.activity().is_some() {
            let dir = crate::log_dir(app).ok_or("Log folder unavailable")?;
            fs::create_dir_all(&dir).map_err(text)?;
            Some(
                fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(dir.join("macros.txt"))
                    .map_err(text)?,
            )
        } else {
            None
        };
        let control = app.state::<MacroControl>();
        let mut console = AppConsole {
            app,
            control: &control,
        };
        let mut load = |href: &str| state.db.as_mut()?.ecu_file(href).ok();
        state
            .session
            .as_mut()
            .ok_or("Not connected")?
            .run_utility(diag::session::UtilitySource::Macro(&mut load), |adapter| {
                adapter.log_macro(log);
                let result = macros::execute(adapter, &definitions, invocation, &mut console);
                adapter.log_macro(None);
                result
            })
            .map_err(text)
    })
    .await
}

#[test]
fn lists_command_files_and_prefers_local_macros() {
    let root = std::env::temp_dir().join(format!("diagally-macros-{}", std::process::id()));
    let dir = root.join("scripts");
    fs::create_dir_all(&dir).unwrap();
    fs::write(root.join("init.txt"), "read {\nATI\n}\nvoltage {\nATRV\n}").unwrap();
    fs::write(dir.join("local.TXT"), "read {\nATDP\n}").unwrap();
    fs::write(dir.join("menu.CMD"), "read").unwrap();
    let catalog = macro_catalog(dir.clone()).unwrap();
    assert_eq!(catalog.files.len(), 1);
    assert_eq!(catalog.names, ["read", "voltage"]);
    assert_eq!(library(&dir).unwrap().macros["read"], ["ATDP"]);
    fs::remove_dir_all(root).unwrap();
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
