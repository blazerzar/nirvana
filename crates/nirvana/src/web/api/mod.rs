mod connections;
mod credentials;
mod error;
mod info;
mod json;
mod path;
mod profiles;
mod publish;
mod query;
mod slots;
mod tickets;
mod tracking;

use std::sync::Arc;

use axum::Router;
use axum::http::StatusCode;
pub(super) use error::Error;
use json::Json;
use nirvana_core::Nirvana;
use path::Path;
use query::Query;

pub(super) fn router() -> Router<Arc<Nirvana>> {
    Router::new()
        .merge(info::router())
        .merge(profiles::router())
        .merge(connections::router())
        .merge(credentials::router())
        .merge(tracking::router())
        .merge(slots::router())
        .merge(tickets::router())
        .merge(publish::router())
        .fallback(not_found)
}

async fn not_found() -> Error {
    Error::new(StatusCode::NOT_FOUND, "not found")
}
