//! Named settings presets, stored as one JSON file each in a directory the caller
//! chooses (the desktop app passes its config dir).

use layout_core::Settings;
use std::path::{Path, PathBuf};

fn clean(name: &str) -> Result<String, String> {
    let n: String = name.trim().chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '(' | ')') { c } else { '_' })
        .collect();
    let n = n.trim_matches('.').trim().to_string();
    if n.is_empty() { Err("Please give the preset a name.".into()) } else { Ok(n.chars().take(80).collect()) }
}

fn file(dir: &Path, name: &str) -> Result<PathBuf, String> { Ok(dir.join(format!("{}.json", clean(name)?))) }

pub fn list(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .filter_map(|e| {
            let p = e.path();
            (p.extension().is_some_and(|x| x == "json")).then(|| p.file_stem().map(|s| s.to_string_lossy().into_owned())).flatten()
        }).collect();
    v.sort_by_key(|s| s.to_lowercase());
    v
}

pub fn save(dir: &Path, name: &str, settings: &Settings) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create the presets folder: {e}"))?;
    let path = file(dir, name)?;
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    crate::library::write_atomic(&path, json.as_bytes())?;
    Ok(path.file_stem().unwrap().to_string_lossy().into_owned())
}

pub fn load(dir: &Path, name: &str) -> Result<Settings, String> {
    let path = file(dir, name)?;
    let text = std::fs::read_to_string(&path).map_err(|_| format!("The preset \"{name}\" no longer exists."))?;
    serde_json::from_str(&text).map_err(|e| format!("The preset \"{name}\" is damaged: {e}"))
}

/// The preset the screens start with, and that jobs naming no settings use.
#[derive(serde::Serialize)]
pub struct DefaultPreset { pub name: String, pub settings: Settings }

/// Not `.json`, so it is never listed as a preset.
const DEFAULT: &str = "default-preset";

pub fn default_preset(dir: &Path) -> Result<Option<DefaultPreset>, String> {
    let Ok(name) = std::fs::read_to_string(dir.join(DEFAULT)) else { return Ok(None) };
    if !file(dir, &name)?.exists() { return Ok(None) }
    Ok(Some(DefaultPreset { settings: load(dir, &name)?, name }))
}

/// `None` goes back to the built-in settings.
pub fn set_default(dir: &Path, name: Option<&str>) -> Result<(), String> {
    let Some(name) = name else { return remove(&dir.join(DEFAULT)) };
    load(dir, name)?; // only a preset that can be read
    crate::library::write_atomic(&dir.join(DEFAULT), clean(name)?.as_bytes())
}

pub fn delete(dir: &Path, name: &str) -> Result<(), String> {
    // a later preset with the same name must not silently become the default
    if std::fs::read_to_string(dir.join(DEFAULT)).ok() == Some(clean(name)?) { set_default(dir, None)?; }
    remove(&file(dir, name)?)
}

fn remove(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Cannot delete the preset: {e}")),
    }
}
