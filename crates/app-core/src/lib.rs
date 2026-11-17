//! app-core: the thin, UI-agnostic application layer shared by the desktop app
//! (src-tauri) and the `labelctl` command-line tool.

use layout_core::{validate, LabelSpec, Layout, Placement, Settings};
use pdf_tools::{ComposeInput, ComposeLabel, ExportReport, PdfInfo, PlacementIn};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelInput {
    #[serde(flatten)]
    pub spec: LabelSpec,
    /// Source PDF (required for export).
    pub path: Option<String>,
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

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub labels: Vec<LabelInput>,
    pub settings: Settings,
    pub pages: u32,
    pub placements: Vec<Placement>,
    pub output_path: String,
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
    let mut out = PathBuf::from(&req.output_path);
    if out.extension().map_or(true, |e| !e.eq_ignore_ascii_case("pdf")) { out.set_extension("pdf"); }

    let mut labels = vec![];
    for l in &req.labels {
        let Some(p) = &l.path else { continue };
        if let (Ok(a), Ok(b)) = (std::fs::canonicalize(p), std::fs::canonicalize(&out)) {
            if a == b { return Err("The export would overwrite one of your source label PDFs. Choose a different file name.".into()); }
        }
        labels.push(ComposeLabel { id: l.spec.id, path: PathBuf::from(p), cell_w_mm: l.spec.width, cell_h_mm: l.spec.height });
    }
    let input = ComposeInput {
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
