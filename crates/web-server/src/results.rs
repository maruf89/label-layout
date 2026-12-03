//! What each job opened in the screens has exported, kept for the host's print history.
//! One file per job, next to the job itself but kept longer.

use crate::commands::Dirs;
use crate::state::random_hex;
use app_core::{library, ExportRequest};
use chrono::{SecondsFormat, Utc};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

pub const SUFFIX: &str = ".results.json";
pub const KEEP: Duration = Duration::from_secs(90 * 86400);
/// Exports run in parallel and each rewrites its job's whole file.
static LOCK: Mutex<()> = Mutex::new(());

/// Job ids are 32 hex characters, which also keeps them from naming other files.
pub fn is_job_id(id: &str) -> bool { id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) }

fn path(d: &Dirs, id: &str) -> PathBuf { d.jobs().join(format!("{id}{SUFFIX}")) }
fn now() -> String { Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true) }

pub fn read(d: &Dirs, id: &str) -> Option<Value> {
    if !is_job_id(id) { return None; }
    serde_json::from_slice(&std::fs::read(path(d, id)).ok()?).ok()
}

fn write(d: &Dirs, id: &str, v: &Value) -> Result<(), String> {
    let tmp = d.jobs().join(format!("{id}.part"));
    std::fs::write(&tmp, v.to_string()).and_then(|_| std::fs::rename(&tmp, path(d, id))).map_err(|e| format!("Cannot record the job: {e}"))
}

pub fn start(d: &Dirs, id: &str) -> Result<(), String> { write(d, id, &json!({ "id": id, "createdAt": now(), "exports": [] })) }

/// Adds a finished export to its job. A job that is no longer known records nothing.
pub fn record(d: &Dirs, id: &str, req: &ExportRequest) -> Result<(), String> {
    if !is_job_id(id) { return Ok(()); }
    let _held = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    // a job made before results were kept has no file yet
    if read(d, id).is_none() {
        if !d.jobs().join(format!("{id}.json")).exists() { return Ok(()); }
        start(d, id)?;
    }
    let mut results = read(d, id).ok_or("Cannot read the job's results.")?;
    let items = library::list(&d.library()).items;
    let labels: Vec<Value> = req.labels.iter().map(|l| {
        let layer = l.layer.as_deref();
        // the SKU a product layer stands for, as the library says; none for artwork that is not layered or not from the library
        let entry = items.iter().find(|i| Some(i.path.as_str()) == l.path.as_deref()).map(|i| &i.entry);
        let sku = entry.zip(layer).map(|(e, layer)| e.layer_skus.get(layer).map_or(layer, String::as_str));
        let placed = |required: bool| req.placements.iter().filter(|p| p.label_id == l.spec.id && p.required == required).count();
        let (required, more) = (placed(true), placed(false));
        let (extra, fillers) = if l.spec.required { (more, 0) } else { (0, more) };
        json!({ "sku": sku, "layer": layer, "name": l.name, "required": required, "extra": extra, "fillers": fillers })
    }).collect();
    let export = json!({
        "id": random_hex(12)?, "at": now(), "pages": req.pages, "labels": labels,
        "file": std::path::Path::new(&req.output_path).file_name().map(|n| n.to_string_lossy()),
    });
    results["exports"].as_array_mut().ok_or("Cannot read the job's results.")?.push(export);
    write(d, id, &results)
}
