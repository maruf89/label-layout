//! Project files (`*.labellayout`): JSON with the labels, settings and the last layout.
//!
//! Source PDFs are referenced by path. Saving can copy them into `<project>_files/`
//! next to the project file and store relative paths, which makes the project portable.

use layout_core::{validate, LabelSpec, Layout, Margins, Settings};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "label-layout-project";
pub const VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLabel {
    pub id: u32,
    /// Absolute in memory; relative to the project file on disk when it lives next to it.
    pub path: String,
    pub name: String,
    pub detected_w: f64,
    pub detected_h: f64,
    pub override_w: Option<f64>,
    pub override_h: Option<f64>,
    pub quantity: u32,
    pub can_rotate: bool,
    pub required: bool,
    #[serde(default)]
    pub max_extra: u32,
    /// Blank space inside the trim per side, mm (may overlap the paper margin).
    #[serde(default)]
    pub whitespace: Margins,
    /// The library entry this label came from, if any.
    #[serde(default)]
    pub library_id: Option<String>,
    /// Layered artwork: the product layer to show, and the text for its variable layers.
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub variables: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFile {
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub version: u32,
    pub labels: Vec<ProjectLabel>,
    pub settings: Settings,
    #[serde(default)]
    pub layout: Option<Layout>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResult {
    /// Label id -> absolute path now in use (the copies, when files were copied).
    pub paths: Vec<(u32, String)>,
    pub copied: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadResult {
    pub project: ProjectFile,
    pub warnings: Vec<String>,
}

fn files_dir(project: &Path) -> PathBuf {
    let stem = project.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "project".into());
    project.with_file_name(format!("{stem}_files"))
}

fn relative_to(base: &Path, p: &Path) -> Option<String> {
    p.strip_prefix(base).ok().map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/"))
}

pub fn save(path: &Path, mut project: ProjectFile, copy_files: bool) -> Result<SaveResult, String> {
    let mut path = path.to_path_buf();
    if path.extension().map_or(true, |e| !e.eq_ignore_ascii_case("labellayout")) { path.set_extension("labellayout"); }
    let dir = path.parent().ok_or("Invalid project path.")?.to_path_buf();
    project.format = FORMAT.into();
    project.version = VERSION;

    let mut copied = 0;
    let mut abs_paths = vec![];
    if copy_files {
        let fd = files_dir(&path);
        std::fs::create_dir_all(&fd).map_err(|e| format!("Cannot create {}: {e}", fd.display()))?;
        // Names already taken by labels living in the folder, whatever their order in the list.
        let mut used: Vec<String> = project.labels.iter().filter_map(|l| relative_to(&fd, Path::new(&l.path))).collect();
        for l in &mut project.labels {
            let src = PathBuf::from(&l.path);
            if relative_to(&fd, &src).is_some() {
                abs_paths.push((l.id, src.to_string_lossy().into_owned()));
                continue;
            }
            let base = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| format!("label-{}.pdf", l.id));
            let mut name = base.clone();
            let mut n = 2;
            while used.contains(&name) {
                let (stem, ext) = base.rsplit_once('.').map(|(a, b)| (a.to_string(), format!(".{b}"))).unwrap_or((base.clone(), String::new()));
                name = format!("{stem}-{n}{ext}");
                n += 1;
            }
            let dest = fd.join(&name);
            std::fs::copy(&src, &dest).map_err(|e| format!("Cannot copy {} into the project folder: {e}", src.display()))?;
            copied += 1;
            used.push(name);
            l.path = dest.to_string_lossy().into_owned();
            abs_paths.push((l.id, l.path.clone()));
        }
    } else {
        abs_paths = project.labels.iter().map(|l| (l.id, l.path.clone())).collect();
    }
    // Store a relative path whenever the PDF lives inside the project's own folder tree.
    let on_disk = ProjectFile {
        labels: project.labels.iter().map(|l| {
            let mut l = l.clone();
            if let Some(rel) = relative_to(&dir, Path::new(&l.path)) { l.path = rel; }
            l
        }).collect(),
        ..project.clone()
    };
    let json = serde_json::to_string_pretty(&on_disk).map_err(|e| e.to_string())?;
    crate::library::write_atomic(&path, json.as_bytes())?;
    Ok(SaveResult { paths: abs_paths, copied })
}

pub fn load(path: &Path) -> Result<LoadResult, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("Cannot read the project file: {e}"))?;
    let mut project: ProjectFile = serde_json::from_str(&text).map_err(|e| format!("This is not a valid project file: {e}"))?;
    if project.format != FORMAT { return Err("This file is not a Label Layout project.".into()); }
    if project.version > VERSION { return Err("This project was saved by a newer version of the app.".into()); }
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut warnings = vec![];
    for l in &mut project.labels {
        let p = Path::new(&l.path);
        if p.is_relative() { l.path = dir.join(p).to_string_lossy().into_owned(); }
        if !Path::new(&l.path).exists() {
            warnings.push(format!("The PDF for \"{}\" was not found at {}. Use Replace to point it at the file.", l.name, l.path));
        }
    }
    // A stored layout is only kept if it is still geometrically valid for the stored inputs.
    if let Some(layout) = &project.layout {
        let specs: Vec<LabelSpec> = project.labels.iter().map(|l| LabelSpec {
            id: l.id, width: l.override_w.unwrap_or(l.detected_w), height: l.override_h.unwrap_or(l.detected_h),
            quantity: l.quantity, can_rotate: l.can_rotate, required: l.required, max_extra: l.max_extra, whitespace: l.whitespace,
        }).collect();
        if !validate(&layout.placements, &specs, &project.settings).is_empty() {
            project.layout = None;
            warnings.push("The saved layout is no longer valid for these settings, so it was dropped. Click Optimize to create a new one.".into());
        }
    }
    Ok(LoadResult { project, warnings })
}
