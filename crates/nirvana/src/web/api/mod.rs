mod error;
mod json;
mod profiles;

use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
pub(super) use error::Error;
use json::Json;
use nirvana_core::Nirvana;
use serde::Serialize;

pub(super) fn router() -> Router<Arc<Nirvana>> {
    Router::new()
        .route("/info", get(info))
        .merge(profiles::router())
        .fallback(not_found)
}

async fn not_found() -> Error {
    Error::new(StatusCode::NOT_FOUND, "not found")
}

#[derive(Serialize)]
struct Info {
    version: String,
    is_dev: bool,
    sqlite_version: String,
    keyring: Keyring,
    config_file: PathBuf,
    db_file: PathBuf,
    log_file: PathBuf,
}

/// The keyring backend, or why the keyring is unavailable.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Keyring {
    Backend(String),
    Error(String),
}

async fn info(State(nirvana): State<Arc<Nirvana>>) -> Result<Json<Info>, Error> {
    let info = nirvana.info().await?;
    Ok(Json(Info {
        version: info.version,
        is_dev: info.is_dev,
        sqlite_version: info.sqlite_version,
        keyring: match info.keyring {
            Ok(backend) => Keyring::Backend(backend),
            Err(reason) => Keyring::Error(reason),
        },
        config_file: info.config_file,
        db_file: info.db_file,
        log_file: info.log_file,
    }))
}
