use axum::extract::FromRequestParts;

use crate::web::api::Error;

/// Query parameters. Parameters that cannot be read are rejected with an
/// [`Error`].
#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(Error))]
pub(super) struct Query<T>(pub(super) T);
