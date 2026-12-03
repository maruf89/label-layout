//! The public side: what a browser may reach. The screens and the calls they make, behind a
//! login (password, or a one-time link made by the backend). Nothing here can mint a link,
//! read the API key, or reach the private API.

use crate::commands::{self, within, Reply};
use crate::state::{bad, blocking, has_session, same, store, FilePath, Name, Shared};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tower_http::services::ServeDir;

pub const MAX_UPLOAD: usize = 100 * 1024 * 1024;
/// Browsers send the password along automatically, even for requests made by other sites. Those
/// cannot add a custom header, so requiring one blocks cross-site requests.
pub const CSRF_HEADER: &str = "x-label-layout";

pub fn router(shared: Arc<Shared>, web: &Path) -> Router {
    Router::new()
        .route("/api/invoke/{cmd}", post(invoke))
        .route("/api/upload", post(upload))
        .route("/api/write_png", post(write_png))
        .route("/api/download", get(download))
        .fallback_service(ServeDir::new(web))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD))
        .layer(middleware::from_fn_with_state(shared.clone(), guard))
        .with_state(shared)
}

fn password_matches(headers: &HeaderMap, password: &str) -> Option<bool> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Basic ")?;
    let decoded = base64::engine::general_purpose::STANDARD.decode(value).ok()?;
    let given = decoded.splitn(2, |c| *c == b':').nth(1)?; // any user name
    Some(same(given, password.as_bytes()))
}

fn unauthorized(password_login: bool) -> Response {
    if password_login {
        (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, "Basic realm=\"Label Layout\", charset=\"UTF-8\"")], "Password required.").into_response()
    } else {
        // no password: only a link from the backend opens this, so do not ask the browser to prompt
        (StatusCode::UNAUTHORIZED, "Open Label Layout from the application that provides it.").into_response()
    }
}

async fn guard(State(s): State<Arc<Shared>>, req: Request, next: Next) -> Response {
    let mut new_session = None;
    let logged_in = has_session(req.headers(), s.session_name_value());
    let query = req.uri().query().unwrap_or("");
    if req.method() == Method::GET {
        if let Some(ticket) = query.split('&').find_map(|p| p.strip_prefix("ticket=")) {
            // used up even by a browser that is already logged in, so a link only ever works once
            if s.redeem(ticket) || logged_in {
                // log in, then drop the ticket from the address. The redirect is relative, so it keeps whatever
                // path the plugin is mounted at.
                let rest: Vec<&str> = query.split('&').filter(|p| !p.starts_with("ticket=")).collect();
                let last = req.uri().path().rsplit('/').next().filter(|l| !l.is_empty()).unwrap_or("./");
                let to = if rest.is_empty() { last.to_string() } else { format!("{last}?{}", rest.join("&")) };
                let mut res = (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response();
                if let Ok(cookie) = HeaderValue::from_str(&s.cookie(req.headers())) { res.headers_mut().insert(header::SET_COOKIE, cookie); }
                return res;
            }
        }
    }
    if !logged_in {
        let Some(password) = &s.password else { return unauthorized(false) };
        let Some(ok) = password_matches(req.headers(), password) else { return unauthorized(true) };
        let turn = s.gate.clone().lock_owned().await;
        // held by its own task, so hanging up early does not shorten the wait for the next guess
        tokio::spawn(async move { tokio::time::sleep(Duration::from_secs(1)).await; drop(turn) });
        if !ok { return unauthorized(true); }
        new_session = Some(s.cookie(req.headers()));
    }
    if req.method() != Method::GET && req.method() != Method::HEAD && !req.headers().contains_key(CSRF_HEADER) {
        return (StatusCode::FORBIDDEN, "Request refused.").into_response();
    }
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    let ancestors = if s.embed_origins.is_empty() { "'self'".to_string() } else { format!("'self' {}", s.embed_origins.join(" ")) };
    if let Ok(csp) = HeaderValue::from_str(&format!(
        "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self' blob:; connect-src 'self'; frame-ancestors {ancestors}; base-uri 'none'")) {
        h.insert(header::CONTENT_SECURITY_POLICY, csp);
    }
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("same-origin"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    if let Some(Ok(cookie)) = new_session.map(|c| HeaderValue::from_str(&c)) { h.insert(header::SET_COOKIE, cookie); }
    res
}

async fn invoke(State(s): State<Arc<Shared>>, UrlPath(cmd): UrlPath<String>, Json(args): Json<serde_json::Value>) -> Response {
    match blocking(move || commands::call(&s.dirs, &s.host_origins(), &cmd, &args)).await {
        Ok(Reply::Json(v)) => Json(v).into_response(),
        Ok(Reply::Bytes(b)) => ([(header::CONTENT_TYPE, "application/pdf")], b).into_response(),
        Err(e) => bad(e),
    }
}

async fn upload(State(s): State<Arc<Shared>>, Query(q): Query<Name>, body: Bytes) -> Response {
    match blocking(move || store(&s.dirs, &q.name, &body)).await {
        Ok(path) => Json(path).into_response(),
        Err(e) => bad(e),
    }
}

async fn write_png(State(s): State<Arc<Shared>>, Query(q): Query<FilePath>, body: Bytes) -> Response {
    let done = blocking(move || {
        let p = within(&s.dirs.exports(), &q.path)?;
        if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) { return Err("Only .png files can be written here.".into()); }
        if body.len() < 8 || &body[1..4] != b"PNG" { return Err("The data is not a PNG image.".into()); }
        std::fs::write(&p, &body).map_err(|e| format!("Cannot save the image: {e}"))
    }).await;
    match done { Ok(()) => Json(()).into_response(), Err(e) => bad(e) }
}

/// Sends a finished export to the browser.
async fn download(State(s): State<Arc<Shared>>, Query(q): Query<FilePath>) -> Response {
    let path = match within(&s.dirs.exports(), &q.path) { Ok(p) => p, Err(e) => return bad(e) };
    let Ok(bytes) = tokio::fs::read(&path).await else { return (StatusCode::NOT_FOUND, "That export no longer exists.").into_response() };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let encoded: String = name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    ([(header::CONTENT_TYPE, "application/octet-stream".to_string()),
      (header::CONTENT_DISPOSITION, format!("attachment; filename*=UTF-8''{encoded}"))], bytes).into_response()
}
