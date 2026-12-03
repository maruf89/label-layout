//! The same commands as the desktop shell (`src-tauri`), for the web version. The difference:
//! the caller is across a network, so **every path it sends is confined to the data folder**.

use crate::results;
use app_core::library::LibraryEntry;
use app_core::project::ProjectFile;
use app_core::{library, presets, project, ExportRequest, LabelInput};
use layout_core::{Placement, Settings, TemplateRequest};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Dirs { pub root: PathBuf }

impl Dirs {
    pub fn library(&self) -> PathBuf { self.root.join("library") }
    pub fn presets(&self) -> PathBuf { self.root.join("presets") }
    pub fn projects(&self) -> PathBuf { self.root.join("projects") }
    pub fn exports(&self) -> PathBuf { self.root.join("exports") }
    pub fn uploads(&self) -> PathBuf { self.root.join("uploads") }
    pub fn jobs(&self) -> PathBuf { self.root.join("jobs") }
}

pub enum Reply { Json(Value), Bytes(Vec<u8>) }

/// `path` if it names something strictly inside `base`.
pub fn within(base: &Path, path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    if p != base && p.starts_with(base) && !p.components().any(|c| c == Component::ParentDir) { Ok(p) }
    else { Err("That file is outside the app's data folder.".into()) }
}

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null)).map_err(|e| format!("Bad request ({name}): {e}"))
}

fn out<T: Serialize>(v: T) -> Result<Reply, String> { serde_json::to_value(v).map(Reply::Json).map_err(|e| e.to_string()) }

fn check_labels(d: &Dirs, labels: &[LabelInput]) -> Result<(), String> {
    labels.iter().filter_map(|l| l.path.as_deref()).try_for_each(|p| within(&d.root, p).map(drop))
}

fn labels(d: &Dirs, args: &Value) -> Result<Vec<LabelInput>, String> {
    let l: Vec<LabelInput> = arg(args, "labels")?;
    check_labels(d, &l)?;
    Ok(l)
}

fn paths(d: &Dirs, args: &Value) -> Result<Vec<String>, String> {
    let p: Vec<String> = arg(args, "paths")?;
    p.iter().try_for_each(|p| within(&d.root, p).map(drop))?;
    Ok(p)
}

fn project_path(d: &Dirs, args: &Value) -> Result<PathBuf, String> {
    let p = within(&d.projects(), &arg::<String>(args, "path")?)?;
    if p.extension().is_some_and(|e| e == "labellayout") { Ok(p) } else { Err("Not a project file.".into()) }
}

pub fn call(d: &Dirs, embed_origins: &[String], cmd: &str, a: &Value) -> Result<Reply, String> {
    match cmd {
        "server_info" => out(json!({ "projects": d.projects(), "exports": d.exports(), "embedOrigins": embed_origins })),
        "load_job" => {
            let id: String = arg(a, "id")?;
            if !results::is_job_id(&id) { return Err("This job no longer exists.".into()); }
            let text = std::fs::read(d.jobs().join(format!("{id}.json"))).map_err(|_| "This job no longer exists.".to_string())?;
            let job: app_core::job::Job = serde_json::from_slice(&text).map_err(|e| e.to_string())?;
            out(json!({ "id": id, "labels": app_core::job::resolve(&d.library(), &job)?, "settings": app_core::job::settings(&d.presets(), &job)? }))
        }
        "list_projects" => {
            let mut names: Vec<String> = std::fs::read_dir(d.projects()).into_iter().flatten().flatten()
                .map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "labellayout"))
                .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).collect();
            names.sort_by_key(|s| s.to_lowercase());
            out(names)
        }
        "inspect_pdfs" => out(app_core::inspect(&paths(d, a)?)),
        "read_pdf_bytes" => {
            let p = within(&d.root, &arg::<String>(a, "path")?)?;
            if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) { return Err("Only PDF files can be read.".into()); }
            std::fs::read(&p).map(Reply::Bytes).map_err(|e| format!("Cannot read the PDF: {e}"))
        }
        "preview_label" => {
            let p = within(&d.root, &arg::<String>(a, "path")?)?;
            app_core::job::preview_label(&p.to_string_lossy(), arg(a, "layer")?, arg(a, "texts")?, arg::<Option<Vec<String>>>(a, "variableLayers")?.unwrap_or_default()).map(Reply::Bytes)
        }
        "optimize" => out(app_core::optimize(&labels(d, a)?, &arg(a, "settings")?)?),
        "reoptimize" => out(app_core::reoptimize(&labels(d, a)?, &arg(a, "settings")?, &arg::<Vec<Placement>>(a, "pinned")?)?),
        "check_layout" => out(app_core::check_layout(&labels(d, a)?, &arg(a, "settings")?, &arg::<Vec<Placement>>(a, "placements")?)),
        "export_pdf" => {
            let req: ExportRequest = arg(a, "request")?;
            check_labels(d, &req.labels)?;
            within(&d.exports(), &req.output_path)?;
            let job: Option<String> = arg(a, "job")?;
            let report = app_core::export(&req)?;
            if let Some(job) = job { results::record(d, &job, &req)?; }
            out(report)
        }
        "recommend_templates" => out(app_core::recommend_templates(&arg(a, "settings")?, &arg::<TemplateRequest>(a, "request")?)?),
        "write_svg" => {
            let p = within(&d.exports(), &arg::<String>(a, "path")?)?;
            let content: String = arg(a, "content")?;
            if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) { return Err("Only .svg files can be written here.".into()); }
            if !content.trim_start().starts_with("<?xml") && !content.trim_start().starts_with("<svg") { return Err("The data is not an SVG image.".into()); }
            std::fs::write(&p, content).map_err(|e| format!("Cannot save the SVG: {e}"))?;
            out(())
        }
        "save_project" => {
            let path = project_path(d, a)?;
            let file: ProjectFile = arg(a, "project")?;
            file.labels.iter().try_for_each(|l| within(&d.root, &l.path).map(drop))?;
            out(project::save(&path, file, arg(a, "copyFiles")?)?)
        }
        "load_project" => {
            let loaded = project::load(&project_path(d, a)?)?;
            loaded.project.labels.iter().try_for_each(|l| within(&d.root, &l.path).map(drop))?;
            out(loaded)
        }
        "list_presets" => out(presets::list(&d.presets())),
        "save_preset" => out(presets::save(&d.presets(), &arg::<String>(a, "name")?, &arg::<Settings>(a, "settings")?)?),
        "load_preset" => out(presets::load(&d.presets(), &arg::<String>(a, "name")?)?),
        "default_preset" => out(presets::default_preset(&d.presets())?),
        "set_default_preset" => out(presets::set_default(&d.presets(), arg::<Option<String>>(a, "name")?.as_deref())?),
        "delete_preset" => out(presets::delete(&d.presets(), &arg::<String>(a, "name")?)?),
        "library_list" => out(library::list(&d.library())),
        "library_settings" => out(library::settings(&d.library())),
        "library_save_settings" => out(library::save_settings(&d.library(), arg(a, "settings")?)?),
        "library_add" => out(library::add(&d.library(), &paths(d, a)?)?),
        "library_update" => out(library::update(&d.library(), arg::<LibraryEntry>(a, "entry")?)?),
        "library_remove" => out(library::remove(&d.library(), &arg::<Vec<String>>(a, "ids")?)?),
        "library_replace" => {
            let path = within(&d.root, &arg::<String>(a, "path")?)?;
            out(library::replace_file(&d.library(), &arg::<String>(a, "id")?, &path.to_string_lossy())?)
        }
        "library_bulk_tags" => out(library::bulk_tags(&d.library(), &arg::<Vec<String>>(a, "ids")?, &arg::<Vec<String>>(a, "add")?, &arg::<Vec<String>>(a, "remove")?)?),
        _ => Err(format!("Unknown command: {cmd}")),
    }
}
