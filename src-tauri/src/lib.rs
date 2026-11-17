//! Tauri shell. All logic lives in `app-core`, `layout-core` and `pdf-tools`
//! (which are tested without a GUI); these commands only marshal data.

use app_core::{ExportRequest, InspectResult, LabelInput};
use layout_core::{Layout, Settings};
use pdf_tools::ExportReport;
use tauri::ipc::Response;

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

#[tauri::command]
async fn export_pdf(request: ExportRequest) -> Result<ExportReport, String> {
    tauri::async_runtime::spawn_blocking(move || app_core::export(&request))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![inspect_pdfs, read_pdf_bytes, optimize, export_pdf])
        .run(tauri::generate_context!())
        .expect("error while running Label Layout");
}
