//! Offline database work. Never open a session or send requests from the editor.
use crate::{
    AppHandle, AutoIdent, Database, File, Match, NO_DATABASE, PathBuf, Protocol, Result, fs,
    load_settings, text, work,
};
use diag::db::Document;
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
pub async fn document(app: AppHandle, href: String) -> Result<Document> {
    work(app, move |state, _| {
        state
            .db
            .as_mut()
            .ok_or(NO_DATABASE)?
            .document(&href)
            .map_err(text)
    })
    .await
}

#[tauri::command]
pub async fn identify(
    app: AppHandle,
    address: String,
    bus: Protocol,
    ident: AutoIdent,
) -> Result<Option<(String, bool)>> {
    work(app, move |state, _| {
        Ok(state
            .db
            .as_ref()
            .ok_or(NO_DATABASE)?
            .identify(bus, &address.to_uppercase(), &ident)
            .map(|(href, how)| (href.to_owned(), how == Match::Exact)))
    })
    .await
}

#[tauri::command]
pub async fn reverse_address(app: AppHandle, id: String, project: String) -> Result<Vec<String>> {
    work(app, move |state, _| {
        let db = state.db.as_ref().ok_or(NO_DATABASE)?;
        Ok(db.addresses_for_id((!project.is_empty()).then_some(project.as_str()), &id))
    })
    .await
}

fn destination(app: &AppHandle, extension: &str) -> Result<Option<PathBuf>> {
    app.dialog()
        .file()
        .add_filter(extension, &[extension])
        .set_file_name(format!("ecu.{extension}"))
        .blocking_save_file()
        .map(|f| f.into_path().map_err(text))
        .transpose()
}

#[tauri::command]
pub async fn export_definition(app: AppHandle, doc: Document) -> Result<bool> {
    doc.validate().map_err(text)?;
    let Some(path) = destination(&app, "json")? else {
        return Ok(false);
    };
    doc.export(&path).map_err(text)?;
    Ok(true)
}

#[tauri::command]
pub async fn build_database(app: AppHandle) -> Result<bool> {
    let Some(path) = destination(&app, "zip")? else {
        return Ok(false);
    };
    let source = load_settings(&app).database;
    tauri::async_runtime::spawn_blocking(move || {
        let mut db = Database::open(source).map_err(text)?;
        let file = File::create_new(&path).map_err(text)?;
        if let Err(error) = db
            .archive(file)
            .map_err(text)
            .and_then(|out| out.sync_all().map_err(text))
        {
            let _ = fs::remove_file(path);
            return Err(error);
        }
        Ok(true)
    })
    .await
    .map_err(text)?
}
