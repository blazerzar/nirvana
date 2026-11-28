mod connections;
mod credentials;
mod error;
mod info;
mod json;
mod profiles;
mod query;
mod slots;
mod tracking;

use std::sync::Arc;

use axum::Router;
use axum::http::StatusCode;
pub(super) use error::Error;
use json::Json;
use nirvana_core::Nirvana;
use query::Query;

pub(super) fn router() -> Router<Arc<Nirvana>> {
    Router::new()
        .merge(info::router())
        .merge(profiles::router())
        .merge(connections::router())
        .merge(credentials::router())
        .merge(tracking::router())
        .fallback(not_found)
}

async fn not_found() -> Error {
    Error::new(StatusCode::NOT_FOUND, "not found")
}
