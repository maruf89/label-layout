//! The label library: PDFs the user wants to keep, with tags and default settings.
//!
//! Layout on disk (the desktop app passes its data dir):
//! `library.json` holds the entries; `files/<id>.pdf` holds a private copy of each PDF, so the
//! library keeps working when the original is moved or deleted. Every write goes through a
//! temp file and a rename, so a crash cannot leave a half-written index.

use layout_core::Margins;
use pdf_tools::LayerInfo;
use std::collections::{BTreeMap, BTreeSet};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const FORMAT: &str = "label-layout-library";
const VERSION: u32 = 1;
const MAX_QTY: u32 = 100_000;

/// All library reads and writes are read-modify-write on one file: serialise them.
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LibraryEntry {
    pub id: String,
    pub name: String,
    /// File name inside `files/` (never a path).
    pub file: String,
    pub detected_w: f64,
    pub detected_h: f64,
    pub page_count: u32,
    pub box_source: String,
    pub warnings: Vec<String>,
    pub override_w: Option<f64>,
    pub override_h: Option<f64>,
    /// Quantity used when the label is added to a job.
    pub quantity: u32,
    pub can_rotate: bool,
    pub required: bool,
    pub max_extra: u32,
    /// Blank space inside the trim per side, mm (may overlap the paper margin).
    pub whitespace: Margins,
    pub tags: Vec<String>,
    pub notes: String,
    /// Unix seconds.
    pub added_at: u64,
    /// Layers of layered artwork (read from the PDF).
    pub layers: Vec<LayerInfo>,
    /// Product layer name -> the SKU it stands for, where the two names differ.
    pub layer_skus: BTreeMap<String, String>,
    /// The layers chosen as variables: their text is filled in at print time, by layer name.
    pub variable_layers: Vec<String>,
}

impl Default for LibraryEntry {
    fn default() -> Self {
        LibraryEntry {
            id: String::new(), name: String::new(), file: String::new(), detected_w: 0.0, detected_h: 0.0,
            page_count: 1, box_source: "MediaBox".into(), warnings: vec![], override_w: None, override_h: None,
            quantity: 1, can_rotate: true, required: true, max_extra: 0, whitespace: Margins::default(),
            tags: vec![], notes: String::new(), added_at: 0, layers: vec![], layer_skus: BTreeMap::new(), variable_layers: vec![],
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Index {
    format: String,
    version: u32,
    entries: Vec<LibraryEntry>,
}

impl Default for Index {
    fn default() -> Self { Index { format: FORMAT.into(), version: VERSION, entries: vec![] } }
}

/// An entry plus where its PDF lives right now.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryItem {
    #[serde(flatten)]
    pub entry: LibraryEntry,
    pub path: String,
    /// The private copy has gone missing from disk.
    pub missing: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryList {
    pub items: Vec<LibraryItem>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddReport {
    pub added: Vec<LibraryItem>,
    /// Plain sentences: files that were already in the library or could not be read.
    pub skipped: Vec<String>,
    /// The entries that already held an identical PDF.
    pub existing: Vec<LibraryItem>,
}

fn index_path(dir: &Path) -> PathBuf { dir.join("library.json") }
fn files_dir(dir: &Path) -> PathBuf { dir.join("files") }

fn item(dir: &Path, entry: LibraryEntry) -> LibraryItem {
    let path = files_dir(dir).join(&entry.file);
    LibraryItem { missing: !path.exists(), path: path.to_string_lossy().into_owned(), entry }
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Cannot write {}: {e}", path.display()))
}

fn load_index(dir: &Path, warnings: &mut Vec<String>) -> Index {
    let path = index_path(dir);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Index::default(),
        // Unreadable is not the same as empty: keep the file so the next save cannot wipe it.
        Err(e) => return set_aside(dir, &path, &e.to_string(), warnings),
    };
    match serde_json::from_str::<Index>(&text) {
        Ok(idx) => {
            if idx.version > VERSION {
                warnings.push("The library was saved by a newer version of the app; some details may be lost if you change it.".into());
            }
            idx
        }
        Err(e) => set_aside(dir, &path, &e.to_string(), warnings),
    }
}

/// Keeps the damaged file for the user and starts with an empty library.
fn set_aside(dir: &Path, path: &Path, why: &str, warnings: &mut Vec<String>) -> Index {
    let aside = dir.join(format!("library.damaged-{}.json", now()));
    let _ = std::fs::rename(path, &aside);
    warnings.push(format!("The library index was damaged ({why}). It was kept as {} and a new library was started.", aside.display()));
    Index::default()
}

fn save_index(dir: &Path, idx: &Index) -> Result<(), String> {
    std::fs::create_dir_all(files_dir(dir)).map_err(|e| format!("Cannot create the library folder: {e}"))?;
    let json = serde_json::to_string_pretty(idx).map_err(|e| e.to_string())?;
    write_atomic(&index_path(dir), json.as_bytes())
}

fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

fn new_id(existing: &[LibraryEntry]) -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut n = 0u32;
    loop {
        let id = format!("{:x}{:02x}", nanos, n);
        if !existing.iter().any(|e| e.id == id) { return id; }
        n += 1;
    }
}

/// Trims, collapses spaces, drops commas and empties, removes case-insensitive duplicates.
pub fn clean_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for t in tags {
        let t: String = t.replace(',', " ").split_whitespace().collect::<Vec<_>>().join(" ");
        let t: String = t.chars().take(40).collect();
        if !t.is_empty() && !out.iter().any(|o| o.to_lowercase() == t.to_lowercase()) { out.push(t); }
    }
    out
}

/// Each side is limited to the label's own size, and opposite sides never add up to more.
fn clean_whitespace(m: &Margins, w: f64, h: f64) -> Margins {
    let ok = |v: f64| if v.is_finite() { v.max(0.0) } else { 0.0 };
    let pair = |a: f64, b: f64, size: f64| {
        let a = ok(a).min(size);
        (a, ok(b).min((size - a).max(0.0)))
    };
    let (left, right) = pair(m.left, m.right, w);
    let (top, bottom) = pair(m.top, m.bottom, h);
    Margins { top, right, bottom, left }
}

fn effective(e: &LibraryEntry) -> (f64, f64) { (e.override_w.unwrap_or(e.detected_w), e.override_h.unwrap_or(e.detected_h)) }

pub fn list(dir: &Path) -> LibraryList {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut warnings = vec![];
    let idx = load_index(dir, &mut warnings);
    LibraryList { items: idx.entries.into_iter().map(|e| item(dir, e)).collect(), warnings }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) if x.len() == y.len() => matches!((std::fs::read(a), std::fs::read(b)), (Ok(p), Ok(q)) if p == q),
        _ => false,
    }
}

/// Copies the PDFs into the library. Files already present (identical bytes) are skipped.
pub fn add(dir: &Path, paths: &[String]) -> Result<AddReport, String> {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut warnings = vec![];
    let mut idx = load_index(dir, &mut warnings);
    std::fs::create_dir_all(files_dir(dir)).map_err(|e| format!("Cannot create the library folder: {e}"))?;
    let (mut added, mut skipped, mut existing) = (vec![], vec![], vec![]);
    // new artwork starts with the layers named in the plugin settings chosen as variables
    let names: BTreeSet<String> = settings(dir).variable_names.into_iter().collect();
    for p in paths {
        let src = Path::new(p);
        let fname = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone());
        if !fname.to_ascii_lowercase().ends_with(".pdf") { skipped.push(format!("{fname}: only PDF files can be added.")); continue; }
        let info = match pdf_tools::inspect_file_with(src, &names) {
            Ok(i) => i,
            Err(e) => { skipped.push(format!("{fname}: {e}")); continue; }
        };
        if let Some(dup) = idx.entries.iter().find(|e| same_file(src, &files_dir(dir).join(&e.file))) {
            skipped.push(format!("{fname}: already in the library as \"{}\".", dup.name));
            existing.push(item(dir, dup.clone()));
            continue;
        }
        let id = new_id(&idx.entries);
        let file = format!("{id}.pdf");
        std::fs::copy(src, files_dir(dir).join(&file)).map_err(|e| format!("Cannot copy {fname} into the library: {e}"))?;
        let name = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| fname.clone());
        let mut layers = info.layers;
        let variable_layers = apply_variables(&mut layers, &names.iter().cloned().collect::<Vec<_>>());
        let entry = LibraryEntry {
            id, name, file, detected_w: info.width_mm, detected_h: info.height_mm, page_count: info.page_count,
            box_source: info.box_source, warnings: info.warnings, added_at: now(), layers, variable_layers, ..Default::default()
        };
        idx.entries.push(entry.clone());
        added.push(item(dir, entry));
    }
    if !added.is_empty() { save_index(dir, &idx)?; }
    Ok(AddReport { added, skipped, existing })
}

/// Replaces the editable details of an entry. The PDF, its detected size and the date added
/// always stay as stored; everything else is cleaned up before it is saved.
pub fn update(dir: &Path, new: LibraryEntry) -> Result<LibraryItem, String> {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut warnings = vec![];
    let mut idx = load_index(dir, &mut warnings);
    let slot = idx.entries.iter_mut().find(|e| e.id == new.id).ok_or("This label is no longer in the library.")?;
    let mut e = slot.clone();
    let name = new.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if !name.is_empty() { e.name = name.chars().take(120).collect(); }
    let pos = |v: Option<f64>| v.filter(|x| x.is_finite() && *x >= 1.0 && *x <= 5000.0);
    e.override_w = pos(new.override_w).filter(|v| (v - e.detected_w).abs() > 0.005);
    e.override_h = pos(new.override_h).filter(|v| (v - e.detected_h).abs() > 0.005);
    e.quantity = new.quantity.min(MAX_QTY);
    e.max_extra = new.max_extra.min(MAX_QTY);
    e.can_rotate = new.can_rotate;
    e.required = new.required;
    e.tags = clean_tags(&new.tags);
    e.notes = new.notes.chars().take(2000).collect();
    e.variable_layers = apply_variables(&mut e.layers, &new.variable_layers);
    e.layer_skus = new.layer_skus.iter()
        .filter(|(layer, _)| e.layers.iter().any(|l| l.role == "product" && &l.name == *layer))
        .map(|(layer, sku)| (layer.clone(), sku.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect::<String>()))
        .filter(|(_, sku)| !sku.is_empty()).collect();
    let (w, h) = effective(&e);
    e.whitespace = clean_whitespace(&new.whitespace, w, h);
    *slot = e.clone();
    save_index(dir, &idx)?;
    Ok(item(dir, e))
}

pub fn remove(dir: &Path, ids: &[String]) -> Result<(), String> {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut warnings = vec![];
    let mut idx = load_index(dir, &mut warnings);
    let (gone, keep): (Vec<_>, Vec<_>) = idx.entries.into_iter().partition(|e| ids.contains(&e.id));
    idx.entries = keep;
    save_index(dir, &idx)?; // the index first: a leftover file is harmless, a dangling entry is not
    for e in gone { let _ = std::fs::remove_file(files_dir(dir).join(&e.file)); }
    Ok(())
}

/// Points an entry at a different PDF (its tags and settings are kept).
pub fn replace_file(dir: &Path, id: &str, path: &str) -> Result<LibraryItem, String> {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut warnings = vec![];
    let mut idx = load_index(dir, &mut warnings);
    let chosen: BTreeSet<String> = idx.entries.iter().find(|e| e.id == id).map(|e| e.variable_layers.iter().cloned().collect()).unwrap_or_default();
    let info = pdf_tools::inspect_file_with(Path::new(path), &chosen).map_err(|e| e.to_string())?;
    let e = idx.entries.iter_mut().find(|e| e.id == id).ok_or("This label is no longer in the library.")?;
    let dest = files_dir(dir).join(&e.file);
    std::fs::create_dir_all(files_dir(dir)).map_err(|e| format!("Cannot create the library folder: {e}"))?;
    let tmp = dest.with_extension("new");
    std::fs::copy(path, &tmp).map_err(|err| format!("Cannot copy the PDF into the library: {err}"))?;
    std::fs::rename(&tmp, &dest).map_err(|err| format!("Cannot replace the PDF: {err}"))?;
    e.detected_w = info.width_mm;
    e.detected_h = info.height_mm;
    e.page_count = info.page_count;
    e.box_source = info.box_source;
    e.warnings = info.warnings;
    e.layers = info.layers;
    e.variable_layers = apply_variables(&mut e.layers, &chosen.into_iter().collect::<Vec<_>>());
    e.layer_skus.retain(|layer, _| e.layers.iter().any(|l| l.role == "product" && &l.name == layer));
    let (w, h) = effective(e);
    e.whitespace = clean_whitespace(&e.whitespace, w, h);
    let out = e.clone();
    save_index(dir, &idx)?;
    Ok(item(dir, out))
}

/// Adds and removes tags on several entries at once.
pub fn bulk_tags(dir: &Path, ids: &[String], add: &[String], remove: &[String]) -> Result<Vec<LibraryItem>, String> {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut warnings = vec![];
    let mut idx = load_index(dir, &mut warnings);
    let add = clean_tags(add);
    let remove: Vec<String> = remove.iter().map(|t| t.to_lowercase()).collect();
    let mut changed = vec![];
    for e in idx.entries.iter_mut().filter(|e| ids.contains(&e.id)) {
        let mut tags: Vec<String> = e.tags.iter().filter(|t| !remove.contains(&t.to_lowercase())).cloned().collect();
        tags.extend(add.iter().cloned());
        e.tags = clean_tags(&tags);
        changed.push(e.clone());
    }
    save_index(dir, &idx)?;
    Ok(changed.into_iter().map(|e| item(dir, e)).collect())
}

/// The product layer that stands for `sku`: one mapped to it, else one named exactly like it.
pub fn layer_for_sku(e: &LibraryEntry, sku: &str) -> Result<String, String> {
    let product = |name: &str| e.layers.iter().any(|l| l.role == "product" && l.name == name);
    let mapped = e.layer_skus.iter().find(|(layer, s)| s.as_str() == sku && product(layer)).map(|(layer, _)| layer.clone());
    mapped.or_else(|| product(sku).then(|| sku.to_string())).ok_or_else(|| {
        let have: Vec<&str> = e.layers.iter().filter(|l| l.role == "product").map(|l| l.name.as_str()).collect();
        format!("\"{}\" has no layer for the SKU \"{sku}\". Its product layers are: {}.", e.name, have.join(", "))
    })
}

/// Plugin-wide settings of the library.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LibrarySettings {
    /// Layer names that new artwork takes as variables (its layers with these names and live text).
    pub variable_names: Vec<String>,
}

impl Default for LibrarySettings {
    fn default() -> Self { LibrarySettings { variable_names: pdf_tools::DEFAULT_VARIABLES.iter().map(|s| s.to_string()).collect() } }
}

fn settings_path(dir: &Path) -> PathBuf { dir.join("settings.json") }

pub fn settings(dir: &Path) -> LibrarySettings {
    std::fs::read_to_string(settings_path(dir)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Saves the settings (names trimmed, de-duplicated, never the reserved `visible` / `hidden`). Artwork already in
/// the library keeps its own choices.
pub fn save_settings(dir: &Path, new: LibrarySettings) -> Result<LibrarySettings, String> {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut names: Vec<String> = vec![];
    for n in new.variable_names {
        let n: String = n.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(100).collect();
        if !n.is_empty() && n != pdf_tools::ALWAYS_SHOWN && n != pdf_tools::NEVER_SHOWN && !names.contains(&n) && names.len() < 50 { names.push(n); }
    }
    let saved = LibrarySettings { variable_names: names };
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create the library folder: {e}"))?;
    write_atomic(&settings_path(dir), serde_json::to_string_pretty(&saved).map_err(|e| e.to_string())?.as_bytes())?;
    Ok(saved)
}

/// Makes `wanted` the artwork's variables, keeping only layers that can be: not reserved, and holding live
/// text. Recomputes every layer's role and returns the variables, in layer order.
fn apply_variables(layers: &mut [pdf_tools::LayerInfo], wanted: &[String]) -> Vec<String> {
    let chosen: Vec<String> = layers.iter()
        .filter(|l| wanted.contains(&l.name) && !l.text.trim().is_empty() && l.name != pdf_tools::ALWAYS_SHOWN && l.name != pdf_tools::NEVER_SHOWN)
        .map(|l| l.name.clone()).collect();
    let set: BTreeSet<String> = chosen.iter().cloned().collect();
    for l in layers { l.role = pdf_tools::role(&l.name, &set).into(); }
    chosen
}
