//! Tauri shell. All logic lives in `app-core`, `layout-core` and `pdf-tools`
//! (which are tested without a GUI); these commands only marshal data.

use app_core::library::{AddReport, LibraryEntry, LibraryItem, LibraryList};
use app_core::project::{LoadResult, ProjectFile, SaveResult};
use app_core::{ExportRequest, InspectResult, LabelInput};
use layout_core::{Analysis, Layout, Placement, Settings, TemplateReport, TemplateRequest};
use pdf_tools::ExportReport;
use std::path::PathBuf;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::Manager;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

fn presets_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map(|d| d.join("presets")).map_err(|e| e.to_string())
}

fn library_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map(|d| d.join("library")).map_err(|e| e.to_string())
}

#[tauri::command]
async fn library_list(app: tauri::AppHandle) -> Result<LibraryList, String> {
    let dir = library_dir(&app)?;
    blocking(move || app_core::library::list(&dir)).await
}

#[tauri::command]
async fn library_settings(app: tauri::AppHandle) -> Result<app_core::library::LibrarySettings, String> {
    let dir = library_dir(&app)?;
    blocking(move || app_core::library::settings(&dir)).await
}

#[tauri::command]
async fn library_save_settings(app: tauri::AppHandle, settings: app_core::library::LibrarySettings) -> Result<app_core::library::LibrarySettings, String> {
    let dir = library_dir(&app)?;
    blocking(move || app_core::library::save_settings(&dir, settings)).await?
}

#[tauri::command]
async fn library_add(app: tauri::AppHandle, paths: Vec<String>) -> Result<AddReport, String> {
    let dir = library_dir(&app)?;
    blocking(move || app_core::library::add(&dir, &paths)).await?
}

#[tauri::command]
async fn library_update(app: tauri::AppHandle, entry: LibraryEntry) -> Result<LibraryItem, String> {
    let dir = library_dir(&app)?;
    blocking(move || app_core::library::update(&dir, entry)).await?
}

#[tauri::command]
async fn library_remove(app: tauri::AppHandle, ids: Vec<String>) -> Result<(), String> {
    let dir = library_dir(&app)?;
    blocking(move || app_core::library::remove(&dir, &ids)).await?
}

#[tauri::command]
async fn library_replace(app: tauri::AppHandle, id: String, path: String) -> Result<LibraryItem, String> {
    let dir = library_dir(&app)?;
    blocking(move || app_core::library::replace_file(&dir, &id, &path)).await?
}

#[tauri::command]
async fn library_bulk_tags(app: tauri::AppHandle, ids: Vec<String>, add: Vec<String>, remove: Vec<String>) -> Result<Vec<LibraryItem>, String> {
    let dir = library_dir(&app)?;
    blocking(move || app_core::library::bulk_tags(&dir, &ids, &add, &remove)).await?
}

#[tauri::command]
async fn inspect_pdfs(paths: Vec<String>) -> Result<Vec<InspectResult>, String> {
    tauri::async_runtime::spawn_blocking(move || app_core::inspect(&paths))
        .await
        .map_err(|e| e.to_string())
}

/// Raw bytes of a local file, for the PDF.js thumbnails. Only `.pdf` files are served.
#[tauri::command]
async fn read_pdf_bytes(path: String) -> Result<Response, String> {
    if !path.to_ascii_lowercase().ends_with(".pdf") {
        return Err("Only PDF files can be read.".into());
    }
    tauri::async_runtime::spawn_blocking(move || std::fs::read(&path).map_err(|e| format!("Cannot read {path}: {e}")))
        .await
        .map_err(|e| e.to_string())?
        .map(Response::new)
}

#[tauri::command]
async fn optimize(labels: Vec<LabelInput>, settings: Settings) -> Result<Layout, String> {
    tauri::async_runtime::spawn_blocking(move || app_core::optimize(&labels, &settings))
        .await
        .map_err(|e| e.to_string())?
}

/// One label as it will print (chosen layer, variables filled in), for the previews.
#[tauri::command]
async fn preview_label(path: String, layer: Option<String>, texts: std::collections::BTreeMap<String, String>, variable_layers: Option<Vec<String>>) -> Result<Response, String> {
    blocking(move || app_core::job::preview_label(&path, layer, texts, variable_layers.unwrap_or_default())).await?.map(Response::new)
}

#[tauri::command]
async fn export_pdf(request: ExportRequest) -> Result<ExportReport, String> {
    tauri::async_runtime::spawn_blocking(move || app_core::export(&request))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn reoptimize(labels: Vec<LabelInput>, settings: Settings, pinned: Vec<Placement>) -> Result<Layout, String> {
    blocking(move || app_core::reoptimize(&labels, &settings, &pinned)).await?
}

/// Validation, marks and statistics for hand-edited placements (used while dragging).
#[tauri::command]
async fn check_layout(labels: Vec<LabelInput>, settings: Settings, placements: Vec<Placement>) -> Result<Analysis, String> {
    // A plain `fn` command runs on the main thread and would freeze the window while dragging.
    blocking(move || app_core::check_layout(&labels, &settings, &placements)).await
}

#[tauri::command]
async fn save_project(path: String, project: ProjectFile, copy_files: bool) -> Result<SaveResult, String> {
    blocking(move || app_core::project::save(std::path::Path::new(&path), project, copy_files)).await?
}

#[tauri::command]
async fn load_project(path: String) -> Result<LoadResult, String> {
    blocking(move || app_core::project::load(std::path::Path::new(&path))).await?
}

#[tauri::command]
fn list_presets(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    Ok(app_core::presets::list(&presets_dir(&app)?))
}

#[tauri::command]
fn save_preset(app: tauri::AppHandle, name: String, settings: Settings) -> Result<String, String> {
    app_core::presets::save(&presets_dir(&app)?, &name, &settings)
}

#[tauri::command]
fn load_preset(app: tauri::AppHandle, name: String) -> Result<Settings, String> {
    app_core::presets::load(&presets_dir(&app)?, &name)
}

#[tauri::command]
fn default_preset(app: tauri::AppHandle) -> Result<Option<app_core::presets::DefaultPreset>, String> {
    app_core::presets::default_preset(&presets_dir(&app)?)
}

#[tauri::command]
fn set_default_preset(app: tauri::AppHandle, name: Option<String>) -> Result<(), String> {
    app_core::presets::set_default(&presets_dir(&app)?, name.as_deref())
}

#[tauri::command]
fn delete_preset(app: tauri::AppHandle, name: String) -> Result<(), String> {
    app_core::presets::delete(&presets_dir(&app)?, &name)
}

#[tauri::command]
async fn recommend_templates(settings: Settings, request: TemplateRequest) -> Result<TemplateReport, String> {
    blocking(move || app_core::recommend_templates(&settings, &request)).await?
}

/// Writes a text file chosen in the save dialog. Only `.svg` files are accepted: this exists
/// for the label template download.
#[tauri::command]
async fn write_svg(path: String, content: String) -> Result<(), String> {
    if !path.to_ascii_lowercase().ends_with(".svg") { return Err("Only .svg files can be written here.".into()); }
    if !content.trim_start().starts_with("<?xml") && !content.trim_start().starts_with("<svg") { return Err("The data is not an SVG image.".into()); }
    blocking(move || std::fs::write(&path, content).map_err(|e| format!("Cannot write {path}: {e}"))).await?
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { out.push(v); i += 3; continue; }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Writes the raw request body to the (percent-encoded) path in the `path` header.
/// Only PNG files are accepted: this exists for the optional preview-image export.
#[tauri::command]
fn write_png(request: Request<'_>) -> Result<(), String> {
    let InvokeBody::Raw(data) = request.body() else { return Err("No image data received.".into()) };
    let path = request.headers().get("path").and_then(|v| v.to_str().ok()).map(percent_decode).ok_or("No file path given.")?;
    if !path.to_ascii_lowercase().ends_with(".png") { return Err("Only .png files can be written here.".into()); }
    if data.len() < 8 || &data[1..4] != b"PNG" { return Err("The data is not a PNG image.".into()); }
    std::fs::write(&path, data).map_err(|e| format!("Cannot write {path}: {e}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            inspect_pdfs, read_pdf_bytes, preview_label, optimize, export_pdf, reoptimize, check_layout, save_project, load_project,
            list_presets, save_preset, load_preset, delete_preset, default_preset, set_default_preset, write_png,
            recommend_templates, write_svg, library_list, library_settings, library_save_settings, library_add, library_update, library_remove, library_replace, library_bulk_tags
        ])
        .run(tauri::generate_context!())
        .expect("error while running Label Layout");
}
