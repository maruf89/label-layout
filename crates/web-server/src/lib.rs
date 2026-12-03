//! The web version of Label Layout: the desktop app's screens and Rust code behind a server,
//! packaged to be mounted inside another application (see docs/PLUGIN.md).
//!
//! Two sides, on two ports, so the separation is structural rather than a convention:
//!
//! * **public** (`public.rs`): the screens and the calls they make. Reached by browsers, usually
//!   through the host's reverse proxy at some path. Logged in by password or one-time link.
//! * **private** (`private.rs`): the host backend's API (`/v1`), behind an API key, never proxied.

pub mod commands;
mod private;
mod results;
mod public;
mod state;

pub use private::API_VERSION;
pub use public::CSRF_HEADER;
pub use state::Config;

use axum::Router;
use std::path::Path;

pub struct Apps {
    pub public: Router,
    /// Absent when no API key is set.
    pub private: Option<Router>,
}

pub fn apps(data: &Path, web: &Path, config: Config) -> Result<Apps, String> {
    let shared = state::Shared::new(data, config)?;
    Ok(Apps { private: shared.api_key.is_some().then(|| private::router(shared.clone())), public: public::router(shared, web) })
}
