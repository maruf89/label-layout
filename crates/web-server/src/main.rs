use std::path::PathBuf;

#[tokio::main]
async fn main() {
    let var = |name: &str| std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let config = web_server::Config {
        password: var("LABEL_PASSWORD"),
        api_key: var("LABEL_API_KEY"),
        public_url: var("PUBLIC_URL"),
        embed_origins: var("EMBED_ORIGINS").unwrap_or_default().split_whitespace().map(|o| o.trim_end_matches('/').to_string()).collect(),
    };
    let data = PathBuf::from(var("DATA_DIR").unwrap_or_else(|| "data".into()));
    let web = PathBuf::from(var("STATIC_DIR").unwrap_or_else(|| "dist-web".into()));
    let apps = web_server::apps(&data, &web, config).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(1) });

    let serve = |name: &'static str, listen: String, app: axum::Router| async move {
        let listener = tokio::net::TcpListener::bind(&listen).await.unwrap_or_else(|e| { eprintln!("Cannot listen on {listen}: {e}"); std::process::exit(1) });
        println!("Label Layout {name} side is listening on {listen}");
        axum::serve(listener, app).await.expect("server stopped");
    };
    let public = tokio::spawn(serve("public", var("LISTEN").unwrap_or_else(|| "127.0.0.1:8090".into()), apps.public));
    if let Some(private) = apps.private {
        tokio::spawn(serve("private", var("PRIVATE_LISTEN").unwrap_or_else(|| "127.0.0.1:8091".into()), private));
    }
    let _ = public.await;
}
