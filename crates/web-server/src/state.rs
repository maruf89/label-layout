//! State shared by the public (browser) and private (backend) sides, and the helpers both use.

use crate::commands::Dirs;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TICKET_LIFETIME: Duration = Duration::from_secs(300);

pub struct Config {
    /// Password for opening the screens directly (at least 12 characters). Without one, the
    /// screens open only through a one-time link made by the backend.
    pub password: Option<String>,
    /// Key for the private API; without one that API is off. At least 32 characters.
    pub api_key: Option<String>,
    /// Where the screens are reached from outside, e.g. `https://sales.example.com/pll/label-layout/`.
    /// Scopes the login cookie to that path and makes the links the private API returns absolute.
    pub public_url: Option<String>,
    /// Other same-site origins allowed to show the screens in a frame (the page's own origin always is).
    pub embed_origins: Vec<String>,
}

pub struct Shared {
    pub dirs: Dirs,
    pub password: Option<String>,
    pub api_key: Option<String>,
    pub embed_origins: Vec<String>,
    public_url: Option<String>,
    cookie_path: String,
    /// Handed out as a cookie after a correct password or link; new at every start.
    session: String,
    /// One-time links that log a browser in without the password.
    tickets: Mutex<HashMap<String, Instant>>,
    /// Passwords are checked at most once a second, right or wrong, which caps guessing.
    pub gate: Arc<tokio::sync::Mutex<()>>,
}

fn safe(text: &str, extra: &str) -> bool { text.bytes().all(|b| b.is_ascii_alphanumeric() || extra.as_bytes().contains(&b)) }

impl Shared {
    pub fn new(data: &Path, config: Config) -> Result<Arc<Shared>, String> {
        if config.password.is_none() && config.api_key.is_none() {
            return Err("Set LABEL_PASSWORD (to open the screens directly) or LABEL_API_KEY (for a backend that opens them).".into());
        }
        if config.password.as_ref().is_some_and(|p| p.chars().count() < 12) { return Err("LABEL_PASSWORD must be at least 12 characters.".into()); }
        if config.api_key.as_ref().is_some_and(|k| k.chars().count() < 32) { return Err("LABEL_API_KEY must be at least 32 characters.".into()); }
        if let Some(o) = config.embed_origins.iter().find(|o| !(o.starts_with("https://") || o.starts_with("http://")) || !safe(o, ":/.-")) {
            return Err(format!("Not a usable origin in EMBED_ORIGINS: {o}"));
        }
        let public_url = match config.public_url {
            Some(u) if !(u.starts_with("https://") || u.starts_with("http://")) || !safe(&u, ":/._~-") => return Err(format!("Not a usable PUBLIC_URL: {u}")),
            Some(u) => Some(format!("{}/", u.trim_end_matches('/'))),
            None => None,
        };
        // the login cookie belongs to the plugin's path only, so it never reaches (or clobbers) the host site's own
        let cookie_path = public_url.as_ref().and_then(|u| u.split_once("://")).and_then(|(_, rest)| rest.split_once('/'))
            .map(|(_, path)| format!("/{}", path.trim_end_matches('/'))).unwrap_or_else(|| "/".into());
        std::fs::create_dir_all(data).map_err(|e| format!("Cannot create the data folder: {e}"))?;
        let dirs = Dirs { root: data.canonicalize().map_err(|e| format!("Cannot open the data folder: {e}"))? };
        for d in [dirs.library(), dirs.presets(), dirs.projects(), dirs.exports(), dirs.uploads(), dirs.jobs()] {
            std::fs::create_dir_all(&d).map_err(|e| format!("Cannot create {}: {e}", d.display()))?;
        }
        Ok(Arc::new(Shared {
            dirs, password: config.password, api_key: config.api_key, embed_origins: config.embed_origins, public_url, cookie_path,
            session: format!("label_session={}", random_hex(32)?), tickets: Default::default(), gate: Default::default(),
        }))
    }

    pub fn session_name_value(&self) -> &str { &self.session }

    /// The login cookie: this path only, never sent from another site.
    pub fn cookie(&self, headers: &HeaderMap) -> String {
        let https = headers.get("x-forwarded-proto").is_some_and(|v| v == "https") || self.public_url.as_ref().is_some_and(|u| u.starts_with("https://"));
        format!("{}; Path={}; HttpOnly; SameSite=Strict{}", self.session, self.cookie_path, if https { "; Secure" } else { "" })
    }

    /// Origins the page may tell about what happened in it: the allowed frames' origins.
    pub fn host_origins(&self) -> Vec<String> { self.embed_origins.clone() }

    /// A link to the screens: absolute when PUBLIC_URL is known, else just the query for the caller to append.
    pub fn link(&self, query: &str) -> String {
        match &self.public_url { Some(u) => format!("{u}?{query}"), None => format!("?{query}") }
    }

    pub fn new_ticket(&self) -> Result<String, String> {
        let ticket = random_hex(24)?;
        self.tickets.lock().unwrap_or_else(|p| p.into_inner()).insert(ticket.clone(), Instant::now());
        Ok(ticket)
    }

    /// Uses up a one-time link. Links last five minutes and work once.
    pub fn redeem(&self, ticket: &str) -> bool {
        let mut tickets = self.tickets.lock().unwrap_or_else(|p| p.into_inner());
        tickets.retain(|_, made| made.elapsed() < TICKET_LIFETIME);
        tickets.remove(ticket).is_some()
    }
}

pub fn random_hex(bytes: usize) -> Result<String, String> {
    let mut random = vec![0u8; bytes];
    getrandom::fill(&mut random).map_err(|e| format!("Cannot get random numbers: {e}"))?;
    Ok(random.iter().map(|b| format!("{b:02x}")).collect())
}

/// Compares every byte, so the time taken says nothing about how much was right.
pub fn same(a: &[u8], b: &[u8]) -> bool { a.len() == b.len() && a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y)) == 0 }

pub fn bad(message: String) -> Response { (StatusCode::BAD_REQUEST, message).into_response() }

/// Runs file and packing work off the async threads; a crash there answers with an error.
pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(f).await.unwrap_or_else(|_| Err("Something went wrong while processing the request.".into()))
}

#[derive(Deserialize)]
pub struct Name { pub name: String }

#[derive(Deserialize)]
pub struct FilePath { pub path: String }

/// Stores an uploaded PDF under a folder named after its content, so the same file uploaded
/// twice has one path (and the app's duplicate check works as on the desktop).
// shortcut: uploads are never deleted, add a clean-up when disk use matters
pub fn store(dirs: &Dirs, name: &str, bytes: &[u8]) -> Result<String, String> {
    let name: String = name.rsplit(['/', '\\']).next().unwrap_or("").chars()
        .filter(|c| !c.is_control()).collect::<String>().trim_start_matches('.').to_string();
    if !name.to_lowercase().ends_with(".pdf") || name.len() > 200 { return Err("Only PDF files with a reasonably short name can be uploaded.".into()); }
    if !bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-") { return Err(format!("{name} is not a PDF file.")); }
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    let dir = dirs.uploads().join(format!("{:016x}", hash.finish()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot store the upload: {e}"))?;
    let path = dir.join(&name);
    if std::fs::read(&path).ok().as_deref() != Some(bytes) {
        let tmp = dir.join(".part");
        std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, &path)).map_err(|e| format!("Cannot store the upload: {e}"))?;
    }
    Ok(path.to_string_lossy().into_owned())
}

pub fn has_session(headers: &HeaderMap, session: &str) -> bool {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';'))
        .any(|c| same(c.trim().as_bytes(), session.as_bytes()))
}
