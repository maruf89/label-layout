//! app-core: the thin, UI-agnostic application layer shared by the desktop app
//! (src-tauri) and the `labelctl` command-line tool.

use layout_core::{validate, Analysis, LabelSpec, Layout, Placement, Settings, TemplateReport, TemplateRequest};
use pdf_tools::{ComposeInput, ComposeLabel, ExportReport, MarkIn, PdfInfo, PlacementIn};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelInput {
    #[serde(flatten)]
    pub spec: LabelSpec,
    /// Source PDF (required for export).
    pub path: Option<String>,
    /// Display name (used on the summary page).
    #[serde(default)]
    pub name: Option<String>,
    /// Layered artwork: the product layer to show.
    #[serde(default)]
    pub layer: Option<String>,
    /// Layered artwork: new text per text layer (e.g. batch-date).
    #[serde(default)]
    pub texts: BTreeMap<String, String>,
    /// Layered artwork: its layers chosen as variables.
    #[serde(default)]
    pub variable_layers: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectResult {
    pub path: String,
    pub name: String,
    pub info: Option<PdfInfo>,
    pub error: Option<String>,
}

pub fn inspect(paths: &[String]) -> Vec<InspectResult> {
    paths.iter().map(|p| {
        let path = Path::new(p);
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone());
        match pdf_tools::inspect_file(path) {
            Ok(info) => InspectResult { path: p.clone(), name, info: Some(info), error: None },
            Err(e) => InspectResult { path: p.clone(), name, info: None, error: Some(e.to_string()) },
        }
    }).collect()
}

pub fn optimize(labels: &[LabelInput], settings: &Settings) -> Result<Layout, String> {
    let specs: Vec<LabelSpec> = labels.iter().map(|l| l.spec.clone()).collect();
    layout_core::optimize(&specs, settings)
}

/// Re-optimizes around fixed placements (labels the user placed by hand).
pub fn reoptimize(labels: &[LabelInput], settings: &Settings, pinned: &[Placement]) -> Result<Layout, String> {
    let specs: Vec<LabelSpec> = labels.iter().map(|l| l.spec.clone()).collect();
    layout_core::optimize_with_pins(&specs, settings, pinned)
}

/// Validation, marks and statistics for a hand-edited set of placements.
pub fn check_layout(labels: &[LabelInput], settings: &Settings, placements: &[Placement]) -> Analysis {
    let specs: Vec<LabelSpec> = labels.iter().map(|l| l.spec.clone()).collect();
    layout_core::analyze(&specs, placements, settings)
}

/// Label sizes (within the requested ranges) that use the sheet best, every one validated.
pub fn recommend_templates(settings: &Settings, request: &TemplateRequest) -> Result<TemplateReport, String> {
    layout_core::recommend(settings, request)
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub labels: Vec<LabelInput>,
    pub settings: Settings,
    pub pages: u32,
    pub placements: Vec<Placement>,
    pub output_path: String,
    /// Append a page with counts per label and per sheet.
    #[serde(default)]
    pub include_summary: bool,
}

fn summary_lines(req: &ExportRequest) -> Vec<String> {
    let s = &req.settings;
    let name = |id: u32| req.labels.iter().find(|l| l.spec.id == id)
        .map(|l| l.name.clone().unwrap_or_else(|| format!("Label {id}"))).unwrap_or_else(|| format!("Label {id}"));
    let size = |id: u32| req.labels.iter().find(|l| l.spec.id == id).map(|l| format!("{:.1} x {:.1} mm", l.spec.width, l.spec.height)).unwrap_or_default();
    let total = req.placements.len();
    let extra = req.placements.iter().filter(|p| !p.required).count();
    let usable = s.usable();
    let area: f64 = req.placements.iter().map(|p| p.w * p.h).sum();
    let mut out = vec![
        "Label layout summary".to_string(),
        format!("{} sheet(s), {:.1} x {:.1} mm   |   {} labels ({} required, {} extra)", req.pages, s.sheet.width, s.sheet.height, total, total - extra, extra),
        format!("Utilisation of printable area: {:.1}%   |   spacing {:.1} x {:.1} mm   |   bleed {:.1} mm",
            if req.pages > 0 && usable.area() > 0.0 { area / (usable.area() * req.pages as f64) * 100.0 } else { 0.0 }, s.gap_x(), s.gap_y(), s.bleed_mm()),
        String::new(),
        "# Totals per label".to_string(),
    ];
    let mut ids: Vec<u32> = req.placements.iter().map(|p| p.label_id).collect();
    ids.sort();
    ids.dedup();
    for id in &ids {
        let (r, e, rot) = req.placements.iter().filter(|p| p.label_id == *id).fold((0, 0, 0), |a, p| (a.0 + p.required as u32, a.1 + !p.required as u32, a.2 + p.rotated as u32));
        out.push(format!("{}  ({})  -  {} required{}{}", name(*id), size(*id), r,
            if e > 0 { format!(" + {e} extra") } else { String::new() },
            if rot > 0 { format!(", {rot} rotated") } else { String::new() }));
    }
    for page in 0..req.pages {
        out.push(String::new());
        out.push(format!("# Sheet {}", page + 1));
        for id in &ids {
            let (r, e) = req.placements.iter().filter(|p| p.page == page && p.label_id == *id).fold((0, 0), |a, p| (a.0 + p.required as u32, a.1 + !p.required as u32));
            if r + e > 0 {
                out.push(format!("{}  -  {}{}", name(*id), r, if e > 0 { format!(" + {e} extra") } else { String::new() }));
            }
        }
    }
    out.push(String::new());
    out.push("This page is only a summary. Do not print it with the sheets.".into());
    out
}

/// Validates the layout again from scratch, composes the PDF, then verifies the
/// written file. An invalid layout is never exported.
pub fn export(req: &ExportRequest) -> Result<ExportReport, String> {
    let specs: Vec<LabelSpec> = req.labels.iter().map(|l| l.spec.clone()).collect();
    let violations = validate(&req.placements, &specs, &req.settings);
    if let Some(v) = violations.first() {
        return Err(format!("The layout is not valid ({} problem(s)); first: {} - {}", violations.len(), v.kind, v.detail));
    }
    if req.placements.is_empty() {
        return Err("There is nothing to export. Run Optimize first.".into());
    }
    // Validation catches too many copies; a short run (e.g. a label that did not fit) is caught here.
    for l in req.labels.iter().filter(|l| l.spec.required) {
        let placed = req.placements.iter().filter(|p| p.label_id == l.spec.id && p.required).count() as u32;
        if placed < l.spec.quantity {
            let name = l.name.clone().unwrap_or_else(|| format!("Label {}", l.spec.id));
            return Err(format!("\"{name}\" needs {} copies but only {placed} are on the sheets, so the export was stopped. Make the label fit the printable area or lower its quantity, then Optimize again.", l.spec.quantity));
        }
    }
    let mut out = PathBuf::from(&req.output_path);
    if out.extension().map_or(true, |e| !e.eq_ignore_ascii_case("pdf")) { out.set_extension("pdf"); }

    let mut labels = vec![];
    for l in &req.labels {
        let Some(p) = &l.path else { continue };
        if let (Ok(a), Ok(b)) = (std::fs::canonicalize(p), std::fs::canonicalize(&out)) {
            if a == b { return Err("The export would overwrite one of your source label PDFs. Choose a different file name.".into()); }
        }
        labels.push(ComposeLabel { id: l.spec.id, path: PathBuf::from(p), cell_w_mm: l.spec.width, cell_h_mm: l.spec.height, layer: l.layer.clone(), texts: l.texts.clone(), variable_layers: l.variable_layers.iter().cloned().collect(), show_samples: false });
    }
    // Marks come from the same function the preview and the validator use.
    let mut all_marks = layout_core::cuts::marks(&req.placements, &req.settings);
    if req.settings.cut.outline { all_marks.extend(layout_core::cuts::outlines(&req.placements, &req.settings)); }
    let marks: Vec<MarkIn> = all_marks.into_iter()
        .map(|m| MarkIn { page: m.page, x1: m.x1, y1: m.y1, x2: m.x2, y2: m.y2 }).collect();
    let input = ComposeInput {
        bleed_mm: req.settings.bleed_mm(),
        marks,
        mark_width_mm: req.settings.cut.thickness.max(0.01),
        mark_rgb: req.settings.cut.rgb(),
        summary: req.include_summary.then(|| summary_lines(req)),
        clip_mm: req.settings.cut.hide_in_margins.then(|| {
            let u = req.settings.sheet.usable();
            [u.x, u.y, u.w, u.h]
        }),
        sheet_w_mm: req.settings.sheet.width,
        sheet_h_mm: req.settings.sheet.height,
        pages: req.pages,
        labels,
        placements: req.placements.iter().map(|p| PlacementIn {
            label_id: p.label_id, page: p.page, x: p.x, y: p.y, w: p.w, h: p.h, rotated: p.rotated,
        }).collect(),
    };
    pdf_tools::compose(&input, &out).map_err(|e| e.to_string())
}

pub mod job;
pub mod library;
pub mod presets;
pub mod project;

/// The only images the shells write for the screens: a PNG or JPG whose bytes match its name.
pub fn check_image(path: &std::path::Path, data: &[u8]) -> Result<(), String> {
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    let magic: &[u8] = match ext.as_deref() {
        Some("png") => b"\x89PNG",
        Some("jpg") => b"\xff\xd8\xff",
        _ => return Err("Only .png and .jpg files can be written here.".into()),
    };
    if !data.starts_with(magic) { return Err("The data is not an image of that type.".into()); }
    Ok(())
}
