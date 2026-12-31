//! Plugin windows. Each plugin works on its own ECU through the session's
//! adapter, and its window shows the view the plugin describes: the app knows
//! no plugin.

use std::collections::BTreeMap;

use diag::db::EcuFile;
use plugins::{Ecu, Error, Level, Plugin, Status, View};
use serde::Serialize;
use tauri::AppHandle;

use crate::{DiagSession, NO_DATABASE, Result, work};

/// An open plugin window's plugin, and the definition of the ECU it works on.
pub struct Open {
    href: String,
    plugin: Box<dyn Plugin>,
    file: EcuFile,
}

/// A plugin as the Utilities menu lists it.
#[derive(Serialize)]
pub struct Listed {
    id: &'static str,
    name: &'static str,
    group: &'static str,
}

#[tauri::command]
pub fn plugin_list() -> Vec<Listed> {
    plugins::all()
        .iter()
        .map(|info| Listed {
            id: info.id,
            name: info.name,
            group: info.group,
        })
        .collect()
}

/// Opens plugin `id` on its ECU, for its window.
#[tauri::command]
pub async fn plugin_open(app: AppHandle, id: String) -> Result<View> {
    work(app, move |state, _| {
        let info = plugins::find(&id).ok_or("No such plugin")?;
        let db = state.db.as_mut().ok_or(NO_DATABASE)?;
        // ecu.zip names definitions .json; DDT2000 data, .xml.
        let mut href = format!("{}.json", info.ecu);
        let file = db
            .ecu_file(&href)
            .or_else(|_| {
                href = format!("{}.xml", info.ecu);
                db.ecu_file(&href)
            })
            .map_err(|_| "This ECU isn't in the database".to_owned())?;
        let mut open = Open {
            href,
            plugin: (info.make)(),
            file,
        };
        state.plugins.remove(&id);
        let session = state.session.as_mut().ok_or("Not connected")?;
        if state.adapter != crate::SIMULATOR {
            session
                .run_on_adapter(|adapter| {
                    Ecu::new(adapter, &open.file, state.write_mode.is_some()).verify_connection()
                })
                .map_err(crate::text)?;
        }
        let view = run(
            session,
            state.write_mode.is_some(),
            &mut open,
            |plugin, ecu| plugin.open(ecu),
        )?;
        state.plugins.insert(id, open);
        Ok(view)
    })
    .await
}

/// Runs action `action` of open plugin `id`, given its window's field values.
#[tauri::command]
pub async fn plugin_act(
    app: AppHandle,
    id: String,
    action: String,
    fields: BTreeMap<String, String>,
) -> Result<View> {
    work(app, move |state, _| {
        let open = state.plugins.get_mut(&id).ok_or("Plugin not open")?;
        let session = state.session.as_mut().ok_or("Not connected")?;
        run(session, state.write_mode.is_some(), open, |plugin, ecu| {
            plugin.act(&action, &fields, ecu)
        })
    })
    .await
}

#[tauri::command]
pub async fn plugin_close(app: AppHandle, id: String) -> Result<()> {
    work(app, move |state, _| {
        state.plugins.remove(&id);
        Ok(())
    })
    .await
}

/// Runs `job` on the plugin with its ECU; the ECU open in the main window is
/// connected again before its next request. The view after it, any error its
/// status.
fn run(
    session: &mut DiagSession,
    expert: bool,
    open: &mut Open,
    job: impl FnOnce(&mut dyn Plugin, &mut Ecu) -> std::result::Result<(), Error>,
) -> Result<View> {
    let source = diag::session::UtilitySource::Plugin(&open.href, &open.file);
    let done = session.run_utility(source, |adapter| {
        job(
            open.plugin.as_mut(),
            &mut Ecu::new(adapter, &open.file, expert),
        )
    });
    let mut view = open.plugin.view();
    if let Err(error) = done {
        view.status = Some(Status::new(error.to_string(), Level::Bad));
    }
    Ok(view)
}
