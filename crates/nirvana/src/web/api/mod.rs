mod error;
mod info;
mod json;
mod profiles;

use std::sync::Arc;

use axum::Router;
use axum::http::StatusCode;
pub(super) use error::Error;
use json::Json;
use nirvana_core::Nirvana;

pub(super) fn router() -> Router<Arc<Nirvana>> {
    Router::new()
        .merge(info::router())
        .merge(profiles::router())
        .fallback(not_found)
}

async fn not_found() -> Error {
    Error::new(StatusCode::NOT_FOUND, "not found")
}
