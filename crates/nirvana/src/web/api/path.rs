use axum::extract::FromRequestParts;

use crate::web::api::Error;

/// Path parameters. Parameters that cannot be read are rejected with an
/// [`Error`].
#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(Error))]
pub(super) struct Path<T>(pub(super) T);
