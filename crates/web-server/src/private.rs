//! The private side: for the backend of the application that hosts the plugin, never for a
//! browser. It lives on its own port, so nothing proxied to the public port can reach it, and
//! every call needs the API key. It owns the artwork and sheet settings (by id), prints jobs,
//! and mints the one-time links that let a signed-in user of the host open the screens.

use crate::results;
use crate::state::{bad, blocking, random_hex, same, store, Name, Shared};
use app_core::job::{self, Job};
use app_core::library::{self, LibraryEntry, LibraryItem};
use app_core::presets;
use layout_core::Settings;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// Bumped when a call changes in a way that breaks callers.
pub const API_VERSION: u32 = 1;

pub fn router(shared: Arc<Shared>) -> Router {
    Router::new()
        .route("/v1/info", get(info))
        .route("/v1/settings", get(settings).put(save_settings))
        .route("/v1/presets", get(presets_list))
        .route("/v1/presets/{name}", get(preset).put(save_preset).delete(delete_preset))
        .route("/v1/default-preset", put(default_preset))
        .route("/v1/artwork", get(list).post(add))
        .route("/v1/artwork/{id}", put(replace))
        .route("/v1/artwork/{id}/skus", put(skus))
        .route("/v1/artwork/{id}/variables", put(variables))
        .route("/v1/print", post(print))
        .route("/v1/jobs", post(job_link))
        .route("/v1/jobs/{id}", get(job_results))
        .route("/v1/preview", get(preview))
        .route("/v1/sessions", post(session_link))
        .layer(DefaultBodyLimit::max(crate::public::MAX_UPLOAD))
        .layer(middleware::from_fn_with_state(shared.clone(), guard))
        .with_state(shared)
}

async fn guard(State(s): State<Arc<Shared>>, req: Request, next: Next) -> Response {
    let key = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    match (&s.api_key, key) {
        (Some(want), Some(got)) if same(got.as_bytes(), want.as_bytes()) => next.run(req).await,
        _ => (StatusCode::UNAUTHORIZED, "A valid API key is required.").into_response(),
    }
}

/// What this plugin is and how it reads artwork, so a caller need not hard-code either.
async fn info(State(s): State<Arc<Shared>>) -> Response {
    Json(serde_json::json!({
        "name": "label-layout",
        "version": env!("CARGO_PKG_VERSION"),
        "api": API_VERSION,
        // additions a caller can test for; `api` only changes when something existing changes meaning
        "features": ["fillers", "skuSessions", "jobResults", "preview", "presets"],
        // constants are fixed; which other layers are variables is chosen per artwork, starting from `settings.variableNames`
        "vocabulary": {
            "constants": { pdf_tools::ALWAYS_SHOWN: "always shown", pdf_tools::NEVER_SHOWN: "never shown" },
            "captionSuffix": pdf_tools::CAPTION_SUFFIX,
        },
        "settings": library::settings(&s.dirs.library()),
    })).into_response()
}

/// The plugin-wide settings: which layer names new artwork takes as variables.
async fn settings(State(s): State<Arc<Shared>>) -> Response { Json(library::settings(&s.dirs.library())).into_response() }

async fn save_settings(State(s): State<Arc<Shared>>, Json(new): Json<library::LibrarySettings>) -> Response {
    match blocking(move || library::save_settings(&s.dirs.library(), new)).await { Ok(v) => Json(v).into_response(), Err(e) => bad(e) }
}

/// Sheet settings saved by name, and which one is the default.
async fn presets_list(State(s): State<Arc<Shared>>) -> Response {
    reply(blocking(move || {
        let dir = s.dirs.presets();
        Ok(serde_json::json!({ "presets": presets::list(&dir), "default": presets::default_preset(&dir)?.map(|d| d.name) }))
    }).await)
}

async fn preset(State(s): State<Arc<Shared>>, UrlPath(name): UrlPath<String>) -> Response {
    reply(blocking(move || presets::load(&s.dirs.presets(), &name)).await)
}

/// Saves under the name (cleaned of unusual characters); answers with the name used.
async fn save_preset(State(s): State<Arc<Shared>>, UrlPath(name): UrlPath<String>, Json(new): Json<Settings>) -> Response {
    reply(blocking(move || presets::save(&s.dirs.presets(), &name, &new).map(|name| serde_json::json!({ "name": name }))).await)
}

async fn delete_preset(State(s): State<Arc<Shared>>, UrlPath(name): UrlPath<String>) -> Response {
    reply(blocking(move || presets::delete(&s.dirs.presets(), &name).map(|_| serde_json::json!({}))).await)
}

#[derive(serde::Deserialize)]
struct DefaultName { name: Option<String> }

async fn default_preset(State(s): State<Arc<Shared>>, Json(d): Json<DefaultName>) -> Response {
    reply(blocking(move || presets::set_default(&s.dirs.presets(), d.name.as_deref()).map(|_| serde_json::json!({ "default": d.name }))).await)
}

fn reply<T: serde::Serialize>(done: Result<T, String>) -> Response {
    match done { Ok(v) => Json(v).into_response(), Err(e) => bad(e) }
}

/// Chooses which layers of the artwork are variables: `["batch-date", "batch-ref"]`. Layers that are reserved or hold no live text are ignored.
async fn variables(State(s): State<Arc<Shared>>, UrlPath(id): UrlPath<String>, Json(names): Json<Vec<String>>) -> Response {
    let done = blocking(move || {
        let mut entry: LibraryEntry = library::list(&s.dirs.library()).items.into_iter().map(|i| i.entry).find(|e| e.id == id)
            .ok_or("This artwork is no longer in the library.")?;
        entry.variable_layers = names;
        library::update(&s.dirs.library(), entry)
    }).await;
    match done { Ok(i) => item(i), Err(e) => bad(e) }
}

async fn list(State(s): State<Arc<Shared>>) -> Response {
    match blocking(move || Ok(library::list(&s.dirs.library()))).await { Ok(l) => Json(l).into_response(), Err(e) => bad(e) }
}

fn item(item: LibraryItem) -> Response { Json(item).into_response() }

/// Adds artwork. The same PDF again returns the entry it already has.
async fn add(State(s): State<Arc<Shared>>, Query(q): Query<Name>, body: Bytes) -> Response {
    let done = blocking(move || {
        let path = store(&s.dirs, &q.name, &body)?;
        let report = library::add(&s.dirs.library(), &[path])?;
        report.added.into_iter().chain(report.existing).next().ok_or_else(|| report.skipped.join("\n"))
    }).await;
    match done { Ok(i) => item(i), Err(e) => bad(e) }
}

/// Replaces an entry's PDF (new artwork version); its tags and SKU names stay.
async fn replace(State(s): State<Arc<Shared>>, UrlPath(id): UrlPath<String>, Query(q): Query<Name>, body: Bytes) -> Response {
    let done = blocking(move || {
        let path = store(&s.dirs, &q.name, &body)?;
        library::replace_file(&s.dirs.library(), &id, &path)
    }).await;
    match done { Ok(i) => item(i), Err(e) => bad(e) }
}

/// Sets which SKU each product layer stands for: `{"layer name": "sku"}`.
async fn skus(State(s): State<Arc<Shared>>, UrlPath(id): UrlPath<String>, Json(map): Json<BTreeMap<String, String>>) -> Response {
    let done = blocking(move || {
        let mut entry: LibraryEntry = library::list(&s.dirs.library()).items.into_iter().map(|i| i.entry).find(|e| e.id == id)
            .ok_or("This artwork is no longer in the library.")?;
        entry.layer_skus = map;
        library::update(&s.dirs.library(), entry)
    }).await;
    match done { Ok(i) => item(i), Err(e) => bad(e) }
}

/// Packs and exports a job and returns the verified PDF.
async fn print(State(s): State<Arc<Shared>>, Json(job): Json<Job>) -> Response {
    match blocking(move || job::print(&s.dirs.library(), &s.dirs.presets(), &job)).await {
        Ok((pdf, report)) => ([
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"labels.pdf\"".to_string()),
            (header::HeaderName::from_static("x-label-layout-pages"), report.pages.to_string()),
            (header::HeaderName::from_static("x-label-layout-labels"), report.placements.to_string()),
        ], pdf).into_response(),
        Err(e) => bad(e),
    }
}

/// Stores a job for the screens and returns a link that opens it, logged in, with its preview.
async fn job_link(State(s): State<Arc<Shared>>, Json(job): Json<Job>) -> Response {
    let done = blocking(move || {
        job::resolve(&s.dirs.library(), &job)?; // refuse a job the screens could not open
        job::settings(&s.dirs.presets(), &job)?;
        // shortcut: stored jobs are only cleaned up when a new one is made; fine for a few a day
        for old in std::fs::read_dir(s.dirs.jobs()).into_iter().flatten().flatten() {
            let keep = if old.file_name().to_string_lossy().ends_with(results::SUFFIX) { results::KEEP } else { Duration::from_secs(7 * 86400) };
            if old.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e > keep)) { let _ = std::fs::remove_file(old.path()); }
        }
        let id = random_hex(16)?;
        std::fs::write(s.dirs.jobs().join(format!("{id}.json")), serde_json::to_vec(&job).map_err(|e| e.to_string())?).map_err(|e| format!("Cannot store the job: {e}"))?;
        results::start(&s.dirs, &id)?;
        Ok(serde_json::json!({ "id": id, "url": s.link(&format!("job={id}&ticket={}", s.new_ticket()?)) }))
    }).await;
    match done { Ok(v) => Json(v).into_response(), Err(e) => bad(e) }
}

/// What a job opened in the screens has exported so far.
async fn job_results(State(s): State<Arc<Shared>>, UrlPath(id): UrlPath<String>) -> Response {
    match results::read(&s.dirs, &id) {
        Some(v) => Json(v).into_response(),
        None => (StatusCode::NOT_FOUND, "There is no such label job; results are kept for 90 days.").into_response(),
    }
}

#[derive(serde::Deserialize)]
struct PreviewQuery { artwork: String, sku: String }

/// One label of a SKU as it prints, its variables showing the artwork's sample text.
async fn preview(State(s): State<Arc<Shared>>, Query(q): Query<PreviewQuery>) -> Response {
    let done = blocking(move || {
        let item = library::list(&s.dirs.library()).items.into_iter().find(|i| i.entry.id == q.artwork && !i.missing)
            .ok_or("This artwork is not in the library.")?;
        let entry = &item.entry;
        let layer = library::layer_for_sku(entry, &q.sku)?;
        job::preview_sample(&item.path, Some(layer), entry.variable_layers.clone())
    }).await;
    match done { Ok(pdf) => ([(header::CONTENT_TYPE, "application/pdf")], pdf).into_response(), Err(e) => bad(e) }
}

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct SessionRequest { sku: Option<String> }

/// A one-time link that opens the screens, logged in. With `{"sku": "..."}` they open on the
/// library, at the artwork holding that SKU. The body is optional.
async fn session_link(State(s): State<Arc<Shared>>, body: Bytes) -> Response {
    let request: SessionRequest = if body.is_empty() { Default::default() } else {
        match serde_json::from_slice(&body) { Ok(r) => r, Err(e) => return bad(format!("Bad request: {e}")) }
    };
    // these characters need no escaping in the link
    let valid = |k: &str| !k.is_empty() && k.len() <= 100 && k.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b));
    if request.sku.as_deref().is_some_and(|k| !valid(k)) {
        return bad("A SKU for a link may hold up to 100 letters, digits, dots, dashes and underscores.".into());
    }
    let sku = request.sku.map(|k| format!("sku={k}&")).unwrap_or_default();
    match s.new_ticket() { Ok(t) => Json(serde_json::json!({ "url": s.link(&format!("{sku}ticket={t}")) })).into_response(), Err(e) => bad(e) }
}
