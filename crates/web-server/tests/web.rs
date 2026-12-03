use axum::body::{to_bytes, Body};
use axum::http::{HeaderMap, Request, StatusCode};
use axum::Router;
use base64::Engine;
use pdf_tools::testutil::{make_label_pdf, make_layered_label_pdf, SampleSpec};
use serde_json::{json, Value};
use std::path::PathBuf;
use tower::ServiceExt;
use web_server::Config;

const PASSWORD: &str = "correct horse battery";
const KEY: &str = "0123456789abcdef0123456789abcdef-key";
const PUBLIC_URL: &str = "https://sales.example.com/pll/label-layout/";

struct Rig { public: Router, private: Option<Router>, root: PathBuf }

fn rig_with(name: &str, config: impl FnOnce(&mut Config)) -> Rig {
    let d = std::env::temp_dir().join(format!("labellayout-web-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let mut c = Config { password: Some(PASSWORD.into()), api_key: Some(KEY.into()), public_url: None, embed_origins: vec![] };
    config(&mut c);
    let apps = web_server::apps(&d.join("data"), &d.join("web"), c).unwrap();
    Rig { public: apps.public, private: apps.private, root: d.join("data").canonicalize().unwrap() }
}
fn rig(name: &str) -> Rig { rig_with(name, |_| {}) }

fn auth(password: &str) -> String { format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("me:{password}"))) }

async fn call(app: &Router, req: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
    let res = app.clone().oneshot(req).await.unwrap();
    let (status, headers) = (res.status(), res.headers().clone());
    (status, headers, to_bytes(res.into_body(), usize::MAX).await.unwrap().to_vec())
}

/// Logs in with the password and returns the session cookie, as a browser keeps it.
async fn login(app: &Router) -> String {
    let req = Request::builder().uri("/").header("authorization", auth(PASSWORD)).body(Body::empty()).unwrap();
    call(app, req).await.1["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_string()
}

async fn send(app: &Router, cookie: &str, method: &str, uri: &str, body: Vec<u8>) -> (StatusCode, Vec<u8>) {
    let req = Request::builder().method(method).uri(uri).header("cookie", cookie)
        .header(web_server::CSRF_HEADER, "1").header("content-type", "application/json").body(Body::from(body)).unwrap();
    let (status, _, body) = call(app, req).await;
    (status, body)
}

async fn invoke(app: &Router, cookie: &str, cmd: &str, args: Value) -> (StatusCode, Value) {
    let (status, body) = send(app, cookie, "POST", &format!("/api/invoke/{cmd}"), args.to_string().into_bytes()).await;
    (status, serde_json::from_slice(&body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&body).into_owned())))
}

/// A request as the host's backend makes it: the API key, no cookie.
async fn private(r: &Rig, method: &str, uri: &str, key: &str, content_type: &str, body: Vec<u8>) -> (StatusCode, HeaderMap, Vec<u8>) {
    let req = Request::builder().method(method).uri(uri).header("authorization", format!("Bearer {key}")).header("content-type", content_type).body(Body::from(body)).unwrap();
    call(r.private.as_ref().expect("private side"), req).await
}

fn layered_pdf() -> Vec<u8> {
    let mut pdf = vec![];
    make_layered_label_pdf("0123456789-/LOT").save_to(&mut pdf).unwrap();
    pdf
}

// ---- public side ------------------------------------------------------------------------------

#[tokio::test]
async fn nothing_works_without_the_password_or_from_another_site() {
    let r = rig("auth");
    let app = &r.public;
    let status = |req: Request<Body>| async move { call(app, req).await.0 };
    let post = || Request::builder().method("POST").uri("/api/invoke/library_list").header("content-type", "application/json");
    assert_eq!(status(post().body(Body::from("{}")).unwrap()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(status(Request::builder().uri("/").body(Body::empty()).unwrap()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(status(post().header("authorization", auth("wrong password!!")).body(Body::from("{}")).unwrap()).await, StatusCode::UNAUTHORIZED);
    // right password, but no custom header: what a form on another website could send
    assert_eq!(status(post().header("authorization", auth(PASSWORD)).body(Body::from("{}")).unwrap()).await, StatusCode::FORBIDDEN);
    assert_eq!(status(post().header("cookie", "label_session=guess").body(Body::from("{}")).unwrap()).await, StatusCode::UNAUTHORIZED);
    let cookie = login(app).await;
    assert_eq!(invoke(app, &cookie, "library_list", json!({})).await.0, StatusCode::OK);
}

#[tokio::test]
async fn password_guesses_cannot_be_sped_up_by_hanging_up() {
    let r = rig("guessing");
    let guess = || Request::builder().uri("/").header("authorization", auth("wrong password!!")).body(Body::empty()).unwrap();
    let start = std::time::Instant::now();
    for _ in 0..3 {
        // give up on each answer quickly, as an attacker would
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), r.public.clone().oneshot(guess())).await;
    }
    assert!(start.elapsed().as_millis() >= 1900, "{:?}", start.elapsed());
}

#[tokio::test]
async fn with_no_password_only_a_link_from_the_backend_opens_the_screens() {
    let r = rig_with("link-only", |c| c.password = None);
    let (status, headers, _) = call(&r.public, Request::builder().uri("/").body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!headers.contains_key("www-authenticate"), "the browser must not prompt for a password that does not exist");
    let (_, _, body) = private(&r, "POST", "/v1/sessions", KEY, "application/json", vec![]).await;
    let url = serde_json::from_slice::<Value>(&body).unwrap()["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("?ticket="), "{url}");
    let (status, headers, _) = call(&r.public, Request::builder().uri(format!("/{url}")).body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(headers["location"], "./");
}

#[tokio::test]
async fn paths_outside_the_data_folder_are_refused() {
    let r = rig("paths");
    let (app, root) = (&r.public, &r.root);
    let c = &login(app).await;
    let outside = root.parent().unwrap().join("secret.pdf");
    make_label_pdf(&SampleSpec::new("S", 40.0, 30.0, (0.1, 0.1, 0.1))).save(&outside).unwrap();
    let sneaky = format!("{}/uploads/../../secret.pdf", root.display());
    let label = |p: &str| json!([{ "id": 1, "width": 40.0, "height": 30.0, "quantity": 1, "canRotate": true, "required": true, "path": p, "name": "S" }]);
    let settings = serde_json::to_value(layout_core::Settings::default()).unwrap();
    for p in [outside.to_str().unwrap(), sneaky.as_str(), "/etc/passwd"] {
        for (cmd, args) in [
            ("inspect_pdfs", json!({ "paths": [p] })),
            ("read_pdf_bytes", json!({ "path": p })),
            ("preview_label", json!({ "path": p, "layer": null, "texts": {} })),
            ("library_add", json!({ "paths": [p] })),
            ("library_replace", json!({ "id": "x", "path": p })),
            ("optimize", json!({ "labels": label(p), "settings": settings })),
            ("export_pdf", json!({ "request": { "labels": label(p), "settings": settings, "pages": 1, "placements": [], "outputPath": format!("{}/exports/a.pdf", root.display()) } })),
            ("export_pdf", json!({ "request": { "labels": [], "settings": settings, "pages": 1, "placements": [], "outputPath": p } })),
            ("write_svg", json!({ "path": p, "content": "<svg/>" })),
            ("load_project", json!({ "path": p })),
            ("save_project", json!({ "path": p, "copyFiles": false, "project": { "labels": [], "settings": settings } })),
        ] {
            let (status, body) = invoke(app, c, cmd, args).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{cmd} {p}");
            assert!(body.as_str().unwrap().contains("outside"), "{cmd} {p}: {body}");
        }
        assert_eq!(send(app, c, "GET", &format!("/api/download?path={p}"), vec![]).await.0, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn upload_optimize_export_download_and_projects() {
    let r = rig("flow");
    let (app, root) = (&r.public, &r.root);
    let c = &login(app).await;
    let mut pdf = vec![];
    make_label_pdf(&SampleSpec::new("A", 60.0, 40.0, (0.9, 0.3, 0.3))).save_to(&mut pdf).unwrap();
    let (status, body) = send(app, c, "POST", "/api/upload?name=My%20label.pdf", pdf.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let path: String = serde_json::from_slice(&body).unwrap();
    assert!(path.starts_with(root.to_str().unwrap()) && path.ends_with("My label.pdf"), "{path}");
    assert_eq!(send(app, c, "POST", "/api/upload?name=again/My%20label.pdf", pdf).await.1, body, "same file, same path");
    assert_eq!(send(app, c, "POST", "/api/upload?name=x.pdf", b"hello".to_vec()).await.0, StatusCode::BAD_REQUEST);

    let settings = serde_json::to_value(layout_core::Settings::default()).unwrap();
    let labels = json!([{ "id": 1, "width": 60.0, "height": 40.0, "quantity": 4, "canRotate": true, "required": true, "path": path, "name": "A" }]);
    let (status, layout) = invoke(app, c, "optimize", json!({ "labels": labels, "settings": settings })).await;
    assert_eq!(status, StatusCode::OK, "{layout}");
    let output = format!("{}/exports/job.pdf", root.display());
    let (status, report) = invoke(app, c, "export_pdf", json!({ "request": { "labels": labels, "settings": settings,
        "pages": layout["pages"], "placements": layout["placements"], "outputPath": output } })).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    let (status, file) = send(app, c, "GET", &format!("/api/download?path={output}"), vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(file.starts_with(b"%PDF-"));

    let project = format!("{}/projects/job.labellayout", root.display());
    let saved = json!({ "labels": [{ "id": 1, "path": path, "name": "A", "detectedW": 60.0, "detectedH": 40.0, "overrideW": null, "overrideH": null,
        "quantity": 4, "canRotate": true, "required": true }], "settings": settings });
    assert_eq!(invoke(app, c, "save_project", json!({ "path": project, "copyFiles": true, "project": saved })).await.0, StatusCode::OK);
    assert_eq!(invoke(app, c, "list_projects", json!({})).await.1, json!(["job"]));
    let (status, loaded) = invoke(app, c, "load_project", json!({ "path": project })).await;
    assert_eq!(status, StatusCode::OK, "{loaded}");
    assert!(loaded["warnings"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn the_screens_may_be_framed_by_their_own_site_and_by_named_ones_only() {
    let csp = |r: Rig| async move {
        let req = Request::builder().uri("/").header("authorization", auth(PASSWORD)).body(Body::empty()).unwrap();
        call(&r.public, req).await.1["content-security-policy"].to_str().unwrap().to_string()
    };
    assert!(csp(rig("frame-default")).await.contains("frame-ancestors 'self';"));
    assert!(csp(rig_with("frame-named", |c| c.embed_origins = vec!["https://other.example.com".into()])).await.contains("frame-ancestors 'self' https://other.example.com;"));
    let d = std::env::temp_dir().join(format!("labellayout-web-{}-frame-bad", std::process::id()));
    let bad = Config { password: Some(PASSWORD.into()), api_key: None, public_url: None, embed_origins: vec!["https://x.com; script-src *".into()] };
    assert!(web_server::apps(&d.join("data"), &d.join("web"), bad).is_err());
}

// ---- private side -----------------------------------------------------------------------------

#[tokio::test]
async fn the_private_api_is_a_separate_side_that_needs_its_key() {
    let r = rig("sides");
    assert_eq!(private(&r, "GET", "/v1/artwork", "wrong", "x", vec![]).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(private(&r, "GET", "/v1/artwork", PASSWORD, "x", vec![]).await.0, StatusCode::UNAUTHORIZED, "the password is not the key");
    assert_eq!(private(&r, "GET", "/v1/artwork", KEY, "x", vec![]).await.0, StatusCode::OK);
    let (_, _, info) = private(&r, "GET", "/v1/info", KEY, "x", vec![]).await;
    let info: Value = serde_json::from_slice(&info).unwrap();
    assert_eq!((info["name"].clone(), info["api"].clone()), (json!("label-layout"), json!(1)));
    assert_eq!(info["features"], json!(["fillers", "skuSessions", "jobResults", "preview", "presets"]));
    assert_eq!(info["vocabulary"]["constants"], json!({ "visible": "always shown", "hidden": "never shown" }));
    assert_eq!(info["vocabulary"]["captionSuffix"], "-label");
    assert_eq!(info["settings"]["variableNames"], json!(["batch-date", "batch-ref"]), "the defaults, until set");

    // the public side does not have these routes, with or without the key or a login
    let (status, _, _) = call(&r.public, Request::builder().uri("/v1/artwork").header("authorization", format!("Bearer {KEY}")).body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let cookie = login(&r.public).await;
    assert_eq!(send(&r.public, &cookie, "GET", "/v1/artwork", vec![]).await.0, StatusCode::NOT_FOUND);

    // no key: there is no private side at all; a short key is refused at start
    assert!(rig_with("sides-off", |c| c.api_key = None).private.is_none());
    let d = std::env::temp_dir().join(format!("labellayout-web-{}-sides-short", std::process::id()));
    let short = Config { password: Some(PASSWORD.into()), api_key: Some("short".into()), public_url: None, embed_origins: vec![] };
    assert!(web_server::apps(&d.join("data"), &d.join("web"), short).is_err());
    let none = Config { password: None, api_key: None, public_url: None, embed_origins: vec![] };
    assert!(web_server::apps(&d.join("data"), &d.join("web"), none).is_err());
}

#[tokio::test]
async fn the_backend_uploads_prints_and_opens_the_screens_for_a_user_at_the_mount_path() {
    let r = rig_with("mounted", |c| { c.password = None; c.public_url = Some(PUBLIC_URL.into()); });
    let (status, _, body) = private(&r, "POST", "/v1/artwork?name=Honey.pdf", KEY, "application/pdf", layered_pdf()).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let art: Value = serde_json::from_slice(&body).unwrap();
    let id = art["id"].as_str().unwrap().to_string();
    let products: Vec<&str> = art["layers"].as_array().unwrap().iter().filter(|l| l["role"] == "product").map(|l| l["name"].as_str().unwrap()).collect();
    assert_eq!(products, ["sku-a", "sku-b"]);
    let again: Value = serde_json::from_slice(&private(&r, "POST", "/v1/artwork?name=Honey.pdf", KEY, "application/pdf", layered_pdf()).await.2).unwrap();
    assert_eq!(again["id"], art["id"], "the same file is the same entry");

    // hook a layer up to a SKU with a different name
    let (status, _, body) = private(&r, "PUT", &format!("/v1/artwork/{id}/skus"), KEY, "application/json", json!({ "sku-b": "alma-rosa-110g" }).to_string().into_bytes()).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let job = json!({ "labels": [{ "artwork": id, "sku": "alma-rosa-110g", "quantity": 6,
        "variables": { "batch-date": "01/12/2027", "batch-ref": "LOT 261201-1" } }] });

    let (status, headers, pdf) = private(&r, "POST", "/v1/print", KEY, "application/json", job.to_string().into_bytes()).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&pdf));
    assert!(pdf.starts_with(b"%PDF-"));
    assert_eq!(headers["x-label-layout-labels"], "6");
    let unknown = json!({ "labels": [{ "artwork": id, "sku": "nope", "quantity": 1 }] });
    let (status, _, msg) = private(&r, "POST", "/v1/print", KEY, "application/json", unknown.to_string().into_bytes()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(String::from_utf8_lossy(&msg).contains("no layer for the SKU"));

    // a job for the screens: the link is absolute at the mount path; following it logs the browser in once
    let (status, _, body) = private(&r, "POST", "/v1/jobs", KEY, "application/json", job.to_string().into_bytes()).await;
    assert_eq!(status, StatusCode::OK);
    let url = serde_json::from_slice::<Value>(&body).unwrap()["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("https://sales.example.com/pll/label-layout/?job=") && url.contains("&ticket="), "{url}");
    // the reverse proxy removes the mount path, so the app sees the query on "/"
    let inside = format!("/{}", url.strip_prefix(PUBLIC_URL).unwrap());
    let follow = |uri: String, cookie: Option<String>| { let app = r.public.clone(); async move {
        let mut req = Request::builder().uri(uri);
        if let Some(c) = cookie { req = req.header("cookie", c); }
        call(&app, req.body(Body::empty()).unwrap()).await
    } };
    let (status, headers, _) = follow(inside.clone(), None).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let location = headers["location"].to_str().unwrap().to_string();
    assert!(location.starts_with("./?job=") && !location.contains("ticket"), "relative, so the mount path is kept: {location}");
    let set_cookie = headers["set-cookie"].to_str().unwrap().to_string();
    assert!(set_cookie.contains("Path=/pll/label-layout;") && set_cookie.contains("SameSite=Strict") && set_cookie.contains("Secure") && set_cookie.contains("HttpOnly"), "{set_cookie}");
    let cookie = set_cookie.split(';').next().unwrap().to_string();
    assert_eq!(follow(inside, None).await.0, StatusCode::UNAUTHORIZED, "a link works once");

    let job_id = location.trim_start_matches("./?job=").to_string();
    let (status, loaded) = invoke(&r.public, &cookie, "load_job", json!({ "id": job_id })).await;
    assert_eq!(status, StatusCode::OK, "{loaded}");
    assert_eq!(loaded["labels"][0]["layer"], "sku-b");
    assert_eq!(loaded["labels"][0]["variables"]["batch-ref"], "LOT 261201-1");
    assert_eq!(invoke(&r.public, &cookie, "load_job", json!({ "id": "../../etc/passwd" })).await.0, StatusCode::BAD_REQUEST);
    // the label preview is made by the server too
    let path = loaded["labels"][0]["item"]["path"].as_str().unwrap();
    let (status, preview) = send(&r.public, &cookie, "POST", "/api/invoke/preview_label", json!({ "path": path, "layer": "sku-a", "texts": {} }).to_string().into_bytes()).await;
    assert_eq!((status, &preview[..5]), (StatusCode::OK, &b"%PDF-"[..]));
}

#[tokio::test]
async fn links_are_just_the_query_when_the_public_address_is_not_known() {
    let r = rig("relative-link");
    let (_, _, body) = private(&r, "POST", "/v1/sessions", KEY, "application/json", vec![]).await;
    assert!(serde_json::from_slice::<Value>(&body).unwrap()["url"].as_str().unwrap().starts_with("?ticket="));
    let c = r.public.clone().oneshot(Request::builder().uri("/").header("authorization", auth(PASSWORD)).body(Body::empty()).unwrap()).await.unwrap();
    assert!(c.headers()["set-cookie"].to_str().unwrap().contains("Path=/;"));
}

#[tokio::test]
async fn the_backend_decides_which_layers_are_variables_and_what_a_job_may_fill() {
    let r = rig("variables");
    let put = |uri: String, body: Value| { let r = &r; async move { private(r, "PUT", &uri, KEY, "application/json", body.to_string().into_bytes()).await } };
    let (_, _, body) = private(&r, "POST", "/v1/artwork?name=Honey.pdf", KEY, "application/pdf", layered_pdf()).await;
    let art: Value = serde_json::from_slice(&body).unwrap();
    let id = art["id"].as_str().unwrap().to_string();
    assert_eq!(art["variableLayers"], json!(["batch-date", "batch-ref"]), "from the plugin settings");

    // choose another set for this artwork: only layers with live text count, never the reserved ones
    let (status, _, body) = put(format!("/v1/artwork/{id}/variables"), json!(["batch-ref", "sku-a", "visible"])).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let art: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(art["variableLayers"], json!(["batch-ref"]));
    let role = |name: &str| art["layers"].as_array().unwrap().iter().find(|l| l["name"] == name).unwrap()["role"].clone();
    assert_eq!((role("batch-ref"), role("batch-date"), role("sku-a")), (json!("variable"), json!("product"), json!("product")));

    // a job may fill only what the artwork has chosen, and is told which those are
    let job = |vars: Value| json!({ "labels": [{ "artwork": id, "sku": "sku-a", "quantity": 2, "variables": vars }] }).to_string().into_bytes();
    let (status, _, msg) = private(&r, "POST", "/v1/print", KEY, "application/json", job(json!({ "batch-date": "01/12/2027" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let msg = String::from_utf8_lossy(&msg).to_string();
    assert!(msg.contains("no variable layer called \"batch-date\"") && msg.contains("batch-ref"), "{msg}");
    assert_eq!(private(&r, "POST", "/v1/print", KEY, "application/json", job(json!({ "batch-ref": "LOT 261201-1" }))).await.0, StatusCode::OK);
    assert_eq!(private(&r, "POST", "/v1/print", KEY, "application/json", job(json!({}))).await.0, StatusCode::OK, "a variable not given stays hidden");

    // plugin-wide settings: cleaned, and kept
    let (status, _, body) = put("/v1/settings".into(), json!({ "variableNames": [" batch-date ", "visible", "expiry", "expiry"] })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["variableNames"], json!(["batch-date", "expiry"]));
    let (_, _, got) = private(&r, "GET", "/v1/settings", KEY, "x", vec![]).await;
    assert_eq!(serde_json::from_slice::<Value>(&got).unwrap()["variableNames"], json!(["batch-date", "expiry"]));
}

#[tokio::test]
async fn a_link_is_used_up_even_by_a_browser_that_is_already_logged_in() {
    let r = rig("consumed");
    let cookie = login(&r.public).await;
    let (_, _, body) = private(&r, "POST", "/v1/sessions", KEY, "application/json", vec![]).await;
    let url = serde_json::from_slice::<Value>(&body).unwrap()["url"].as_str().unwrap().to_string();
    let (status, headers, _) = call(&r.public, Request::builder().uri(format!("/{url}")).header("cookie", cookie).body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "the ticket is dropped from the address");
    assert_eq!(headers["location"], "./");
    let (status, _, _) = call(&r.public, Request::builder().uri(format!("/{url}")).body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "a link works once");
}

#[tokio::test]
async fn a_session_link_can_point_at_a_sku_and_still_works_once() {
    let r = rig_with("sku-link", |c| c.password = None);
    let session = |body: Vec<u8>| { let r = &r; async move { private(r, "POST", "/v1/sessions", KEY, "application/json", body).await } };
    let (status, _, body) = session(json!({ "sku": "alma-rosa_110g.v2" }).to_string().into_bytes()).await;
    assert_eq!(status, StatusCode::OK);
    let url = serde_json::from_slice::<Value>(&body).unwrap()["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("?sku=alma-rosa_110g.v2&ticket="), "{url}");
    let open = || Request::builder().uri(format!("/{url}")).body(Body::empty()).unwrap();
    let (status, headers, _) = call(&r.public, open()).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(headers["location"], "./?sku=alma-rosa_110g.v2", "the SKU stays, the ticket goes");
    assert_eq!(call(&r.public, open()).await.0, StatusCode::UNAUTHORIZED);

    for bad in [json!({ "sku": "a b" }), json!({ "sku": "a&job=x" }), json!({ "sku": "" }), json!({ "sku": "x".repeat(101) }), json!({ "sku": 5 })] {
        assert_eq!(session(bad.to_string().into_bytes()).await.0, StatusCode::BAD_REQUEST, "{bad}");
    }
    assert_eq!(session(b"{}".to_vec()).await.0, StatusCode::OK);
    assert_eq!(session(vec![]).await.0, StatusCode::OK, "no body, as before");
}

async fn json_of(r: &Rig, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
    let (status, _, body) = private(r, method, uri, KEY, "application/json", body.to_string().into_bytes()).await;
    (status, serde_json::from_slice(&body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&body).into_owned())))
}

#[tokio::test]
async fn the_backend_reads_what_a_job_exported_and_previews_one_label() {
    let r = rig("results");
    let art: Value = serde_json::from_slice(&private(&r, "POST", "/v1/artwork?name=Honey.pdf", KEY, "application/pdf", layered_pdf()).await.2).unwrap();
    let id = art["id"].as_str().unwrap();
    private(&r, "PUT", &format!("/v1/artwork/{id}/skus"), KEY, "application/json", br#"{"sku-b":"alma"}"#.to_vec()).await;

    let (status, headers, pdf) = private(&r, "GET", &format!("/v1/preview?artwork={id}&sku=alma"), KEY, "", vec![]).await;
    assert_eq!((status, headers["content-type"].to_str().unwrap()), (StatusCode::OK, "application/pdf"), "{}", String::from_utf8_lossy(&pdf));
    assert!(pdf.starts_with(b"%PDF-"));
    for bad in [format!("artwork={id}&sku=nope"), "artwork=nope&sku=alma".to_string()] {
        let (status, _, msg) = private(&r, "GET", &format!("/v1/preview?{bad}"), KEY, "", vec![]).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}: {}", String::from_utf8_lossy(&msg));
    }

    let job = json!({ "fill": "priority", "labels": [
        { "artwork": id, "sku": "alma", "quantity": 4, "maxExtra": 2 },
        { "artwork": id, "sku": "sku-a", "quantity": 3, "optional": true }] });
    let (_, made) = json_of(&r, "POST", "/v1/jobs", job).await;
    let job_id = made["id"].as_str().unwrap();
    let results = format!("/v1/jobs/{job_id}");
    let (status, empty) = json_of(&r, "GET", &results, json!(null)).await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    assert_eq!((empty["id"].as_str(), empty["exports"].as_array().unwrap().len()), (Some(job_id), 0));
    assert!(empty["createdAt"].as_str().unwrap().ends_with('Z'));

    // export as the screens do
    let cookie = login(&r.public).await;
    let (_, loaded) = invoke(&r.public, &cookie, "load_job", json!({ "id": job_id })).await;
    assert_eq!(loaded["id"], job_id);
    let labels: Vec<Value> = loaded["labels"].as_array().unwrap().iter().enumerate().map(|(i, l)| {
        let e = &l["item"];
        json!({ "id": i + 1, "width": e["detectedW"], "height": e["detectedH"], "quantity": l["quantity"], "canRotate": true,
            "required": !l["optional"].as_bool().unwrap(), "maxExtra": l["maxExtra"], "path": e["path"], "name": l["name"],
            "layer": l["layer"], "texts": {}, "variableLayers": e["variableLayers"] })
    }).collect();
    let (status, layout) = invoke(&r.public, &cookie, "optimize", json!({ "labels": labels, "settings": loaded["settings"] })).await;
    assert_eq!(status, StatusCode::OK, "{layout}");
    let (_, info) = invoke(&r.public, &cookie, "server_info", json!({})).await;
    let export = json!({ "job": job_id, "request": { "labels": labels, "settings": loaded["settings"], "pages": layout["pages"],
        "placements": layout["placements"], "outputPath": format!("{}/labels.pdf", info["exports"].as_str().unwrap()), "includeSummary": false } });
    for _ in 0..2 {
        let (status, done) = invoke(&r.public, &cookie, "export_pdf", export.clone()).await;
        assert_eq!(status, StatusCode::OK, "{done}");
    }

    let (_, got) = json_of(&r, "GET", &results, json!(null)).await;
    let exports = got["exports"].as_array().unwrap();
    assert_eq!(exports.len(), 2);
    assert_ne!(exports[0]["id"], exports[1]["id"]);
    assert_eq!((exports[0]["file"].as_str(), &exports[0]["pages"]), (Some("labels.pdf"), &layout["pages"]));
    assert!(exports[0]["at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(exports[0]["labels"][0], json!({ "sku": "alma", "layer": "sku-b", "name": loaded["labels"][0]["name"], "required": 4, "extra": 2, "fillers": 0 }));
    assert_eq!(exports[0]["labels"][1], json!({ "sku": "sku-a", "layer": "sku-a", "name": loaded["labels"][1]["name"], "required": 0, "extra": 0, "fillers": 3 }));
    assert_eq!(json_of(&r, "GET", &results, json!(null)).await.1, got, "ids are stable");

    for unknown in ["0123456789abcdef0123456789abcdef", "nope", "..%2Fx"] {
        assert_eq!(json_of(&r, "GET", &format!("/v1/jobs/{unknown}"), json!(null)).await.0, StatusCode::NOT_FOUND, "{unknown}");
    }
    let (_, about) = json_of(&r, "GET", "/v1/info", json!(null)).await;
    assert_eq!(about["features"], json!(["fillers", "skuSessions", "jobResults", "preview", "presets"]));
}

#[tokio::test]
async fn the_host_adjusts_sheet_settings_and_the_screens_and_jobs_start_with_the_default() {
    let r = rig("presets");
    let (status, saved) = json_of(&r, "PUT", "/v1/presets/Wide%20gap", json!({ "spacingX": 7.0 })).await;
    assert_eq!((status, &saved), (StatusCode::OK, &json!({ "name": "Wide gap" })));
    assert_eq!(json_of(&r, "GET", "/v1/presets", json!(null)).await.1, json!({ "presets": ["Wide gap"], "default": null }));
    assert_eq!(json_of(&r, "PUT", "/v1/default-preset", json!({ "name": "nope" })).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(json_of(&r, "PUT", "/v1/default-preset", json!({ "name": "Wide gap" })).await.0, StatusCode::OK);

    let cookie = login(&r.public).await;
    let (_, d) = invoke(&r.public, &cookie, "default_preset", json!({})).await;
    assert_eq!((&d["name"], &d["settings"]["spacingX"]), (&json!("Wide gap"), &json!(7.0)));

    // a job that names no settings gets them
    let art: Value = serde_json::from_slice(&private(&r, "POST", "/v1/artwork?name=Honey.pdf", KEY, "application/pdf", layered_pdf()).await.2).unwrap();
    let (_, made) = json_of(&r, "POST", "/v1/jobs", json!({ "labels": [{ "artwork": art["id"], "sku": "sku-a" }] })).await;
    let (_, loaded) = invoke(&r.public, &cookie, "load_job", json!({ "id": made["id"] })).await;
    assert_eq!(loaded["settings"]["spacingX"], 7.0);

    // deleting it forgets the default, also for a later preset of the same name
    assert_eq!(json_of(&r, "DELETE", "/v1/presets/Wide%20gap", json!(null)).await.0, StatusCode::OK);
    json_of(&r, "PUT", "/v1/presets/Wide%20gap", json!({})).await;
    assert_eq!(invoke(&r.public, &cookie, "default_preset", json!({})).await.1, Value::Null);
}

/// Job files go after 7 days, what they exported after 90.
#[tokio::test]
async fn print_results_outlive_their_job_file() {
    let r = rig("retention");
    let art: Value = serde_json::from_slice(&private(&r, "POST", "/v1/artwork?name=Honey.pdf", KEY, "application/pdf", layered_pdf()).await.2).unwrap();
    let job = json!({ "labels": [{ "artwork": art["id"], "sku": "sku-a" }] });
    let (_, old) = json_of(&r, "POST", "/v1/jobs", job.clone()).await;
    let id = old["id"].as_str().unwrap();
    let age = |name: String, days: u64| {
        let f = std::fs::File::options().write(true).open(r.root.join("jobs").join(name)).unwrap();
        f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86400)).unwrap();
    };
    age(format!("{id}.json"), 8);
    age(format!("{id}.results.json"), 8);
    json_of(&r, "POST", "/v1/jobs", job.clone()).await;
    assert!(!r.root.join("jobs").join(format!("{id}.json")).exists());
    assert_eq!(json_of(&r, "GET", &format!("/v1/jobs/{id}"), json!(null)).await.0, StatusCode::OK);
    age(format!("{id}.results.json"), 91);
    json_of(&r, "POST", "/v1/jobs", job).await;
    assert_eq!(json_of(&r, "GET", &format!("/v1/jobs/{id}"), json!(null)).await.0, StatusCode::NOT_FOUND);
}
