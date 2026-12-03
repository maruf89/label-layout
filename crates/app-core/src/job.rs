//! A print job as another program describes it: artwork from the library (by id), which SKU
//! (layer) to show, the variables to fill in, and how many. Used by the web version's plugin
//! interface; the screens build the same thing by hand.

use crate::library::{self, LibraryItem};
use crate::{ExportRequest, LabelInput};
use layout_core::{LabelSpec, Settings};
use pdf_tools::ExportReport;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_LABELS: usize = 200;
const MAX_QTY: u32 = 100_000;
const MAX_EXTRA: u32 = 1000;

fn one() -> u32 { 1 }

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobLabel {
    /// Library id of the artwork PDF.
    pub artwork: String,
    /// Product to show; found through the artwork's SKU names (or a layer with that name).
    pub sku: Option<String>,
    /// Product layer to show, when the caller already knows it (instead of `sku`).
    pub layer: Option<String>,
    #[serde(default = "one")]
    pub quantity: u32,
    /// Text for the artwork's variable layers, e.g. `batch-date`.
    #[serde(default)]
    pub variables: BTreeMap<String, String>,
    pub name: Option<String>,
    /// A filler: `quantity` is its cap, it only takes leftover space and never opens a page.
    #[serde(default)]
    pub optional: bool,
    /// Required labels only: extra copies that may fill leftover space.
    #[serde(default)]
    pub max_extra: u32,
}

/// How leftover space is filled, overriding the sheet settings.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Fill {
    /// No fillers and no extra copies.
    Off,
    /// In job order; one that does not fit is skipped and the next is tried.
    Priority,
    /// The engine picks what covers the space best.
    BestFit,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub labels: Vec<JobLabel>,
    /// Name of a saved settings preset; ignored when `settings` is given. Neither: defaults.
    pub preset: Option<String>,
    pub settings: Option<Settings>,
    #[serde(default)]
    pub include_summary: bool,
    pub fill: Option<Fill>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedLabel {
    pub item: LibraryItem,
    pub layer: Option<String>,
    pub variables: BTreeMap<String, String>,
    pub quantity: u32,
    pub name: String,
    pub optional: bool,
    pub max_extra: u32,
}

pub fn resolve(library_dir: &Path, job: &Job) -> Result<Vec<ResolvedLabel>, String> {
    if job.labels.is_empty() || job.labels.len() > MAX_LABELS { return Err(format!("A job needs 1 to {MAX_LABELS} labels.")); }
    if job.labels.iter().all(|l| l.optional) { return Err("A job needs at least one label that is not optional: fillers never open a sheet.".into()); }
    let items = library::list(library_dir).items;
    job.labels.iter().map(|l| {
        let item = items.iter().find(|i| i.entry.id == l.artwork).filter(|i| !i.missing)
            .ok_or_else(|| format!("The artwork \"{}\" is not in the library.", l.artwork))?;
        if l.quantity == 0 || l.quantity > MAX_QTY { return Err(format!("\"{}\": the quantity must be from 1 to {MAX_QTY}.", item.entry.name)); }
        if l.max_extra > MAX_EXTRA { return Err(format!("\"{}\": maxExtra can be at most {MAX_EXTRA}.", item.entry.name)); }
        if l.variables.iter().any(|(k, v)| k.len() > 100 || v.len() > 200) { return Err("A variable name or value is too long.".into()); }
        if let Some(unknown) = l.variables.keys().find(|k| !item.entry.variable_layers.contains(k)) {
            return Err(format!("\"{}\" has no variable layer called \"{unknown}\". Its variables are: {}.", item.entry.name,
                if item.entry.variable_layers.is_empty() { "none".to_string() } else { item.entry.variable_layers.join(", ") }));
        }
        let products = || item.entry.layers.iter().filter(|x| x.role == "product");
        let layer = match (&l.layer, &l.sku) {
            (Some(layer), _) if products().any(|x| &x.name == layer) => Some(layer.clone()),
            (Some(layer), _) => return Err(format!("\"{}\" has no product layer called \"{layer}\".", item.entry.name)),
            (None, Some(sku)) => Some(library::layer_for_sku(&item.entry, sku)?),
            (None, None) if products().next().is_some() =>
                return Err(format!("\"{}\" holds several products: say which SKU to print.", item.entry.name)),
            (None, None) => None,
        };
        let name = l.name.clone().unwrap_or_else(|| match (&l.sku, &layer) {
            (Some(s), _) | (None, Some(s)) => format!("{} · {s}", item.entry.name),
            _ => item.entry.name.clone(),
        });
        Ok(ResolvedLabel {
            item: item.clone(), layer, variables: l.variables.clone(), quantity: l.quantity, name,
            optional: l.optional, max_extra: if l.optional { 0 } else { l.max_extra },
        })
    }).collect()
}

pub fn settings(presets_dir: &Path, job: &Job) -> Result<Settings, String> {
    let mut s = match (&job.settings, &job.preset) {
        (Some(s), _) => s.clone(),
        (None, Some(name)) => crate::presets::load(presets_dir, name)?,
        (None, None) => crate::presets::default_preset(presets_dir)?.map(|d| d.settings).unwrap_or_default(),
    };
    if let Some(fill) = job.fill {
        s.fill_leftover = !matches!(fill, Fill::Off);
        s.auto_fill = matches!(fill, Fill::BestFit);
    }
    Ok(s)
}

pub fn inputs(resolved: &[ResolvedLabel]) -> Vec<LabelInput> {
    resolved.iter().enumerate().map(|(i, r)| {
        let e = &r.item.entry;
        LabelInput {
            spec: LabelSpec {
                id: i as u32 + 1, width: e.override_w.unwrap_or(e.detected_w), height: e.override_h.unwrap_or(e.detected_h),
                quantity: r.quantity, can_rotate: e.can_rotate, required: !r.optional, max_extra: r.max_extra, whitespace: e.whitespace,
            },
            path: Some(r.item.path.clone()), name: Some(r.name.clone()), layer: r.layer.clone(), texts: r.variables.clone(),
            variable_layers: e.variable_layers.clone(),
        }
    }).collect()
}

fn temp(name: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!("label-layout-{}-{}-{name}.pdf", std::process::id(), N.fetch_add(1, Ordering::Relaxed)))
}

/// Packs and exports a job. The PDF has passed the same checks as one exported from the screens.
pub fn print(library_dir: &Path, presets_dir: &Path, job: &Job) -> Result<(Vec<u8>, ExportReport), String> {
    let labels = inputs(&resolve(library_dir, job)?);
    let settings = settings(presets_dir, job)?;
    let layout = crate::optimize(&labels, &settings)?;
    let out = temp("job");
    let report = crate::export(&ExportRequest {
        labels, settings, pages: layout.pages, placements: layout.placements,
        output_path: out.to_string_lossy().into_owned(), include_summary: job.include_summary,
    });
    let bytes = report.and_then(|r| std::fs::read(&out).map(|b| (b, r)).map_err(|e| format!("Cannot read the export: {e}")));
    let _ = std::fs::remove_file(&out);
    bytes
}

/// One label of the artwork as it will print (chosen layer, variables filled in), as a PDF the
/// size of the label. The preview in the screens is made from this, so it shows what prints.
pub fn preview_label(path: &str, layer: Option<String>, texts: BTreeMap<String, String>, variable_layers: Vec<String>) -> Result<Vec<u8>, String> {
    one_label(path, layer, texts, variable_layers, false)
}

/// The same with every variable showing the sample text already in the artwork, which is left
/// untouched: re-typing it would lose accented letters and the designer's letter spacing.
pub fn preview_sample(path: &str, layer: Option<String>, variable_layers: Vec<String>) -> Result<Vec<u8>, String> {
    one_label(path, layer, BTreeMap::new(), variable_layers, true)
}

fn one_label(path: &str, layer: Option<String>, texts: BTreeMap<String, String>, variable_layers: Vec<String>, show_samples: bool) -> Result<Vec<u8>, String> {
    use pdf_tools::{compose, ComposeInput, ComposeLabel, PlacementIn};
    let info = pdf_tools::inspect_file(Path::new(path)).map_err(|e| e.to_string())?;
    let (w, h) = (info.width_mm, info.height_mm);
    let out = temp("preview");
    let input = ComposeInput {
        sheet_w_mm: w, sheet_h_mm: h, pages: 1,
        labels: vec![ComposeLabel { id: 1, path: PathBuf::from(path), cell_w_mm: w, cell_h_mm: h, layer, texts, variable_layers: variable_layers.into_iter().collect(), show_samples }],
        placements: vec![PlacementIn { label_id: 1, page: 0, x: 0.0, y: 0.0, w, h, rotated: false }],
        ..Default::default()
    };
    let done = compose(&input, &out).map_err(|e| e.to_string()).and_then(|_| std::fs::read(&out).map_err(|e| e.to_string()));
    let _ = std::fs::remove_file(&out);
    done
}
