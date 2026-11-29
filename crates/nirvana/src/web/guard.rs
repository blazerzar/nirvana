use std::sync::Arc;

use axum::body::HttpBody;
use axum::extract::{Request, State};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST, ORIGIN};
use axum::http::{HeaderName, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use secrecy::{ExposeSecret, SecretString};
use subtle::ConstantTimeEq;

use crate::web::api::Error;

/// The `Host` and `Origin` values the server accepts, and the web key that
/// `/api` requests need as a bearer token.
pub(super) struct Guard {
    host: String,
    origin: String,
    key: SecretString,
}

impl Guard {
    pub(super) fn new(port: u16, key: SecretString) -> Self {
        Self {
            host: super::host(port),
            origin: super::url(port),
            key,
        }
    }

    /// Accepts a request with the allowed `Host`. An `/api` request also
    /// needs the web key as a bearer token. A request other than `GET` or
    /// `HEAD` needs the allowed `Origin` when it has one, and a JSON content
    /// type if it has a body.
    fn verify(&self, request: &Request) -> Result<(), Error> {
        let header = |name: HeaderName| {
            request
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
        };

        if header(HOST) != Some(self.host.as_str()) {
            return Err(Error::new(StatusCode::FORBIDDEN, "host not allowed"));
        }
        if is_api(request.uri().path()) {
            let key = header(AUTHORIZATION).and_then(|value| value.strip_prefix("Bearer "));
            if !key.is_some_and(|key| self.is_key(key)) {
                return Err(Error::new(
                    StatusCode::UNAUTHORIZED,
                    "missing or wrong web key",
                ));
            }
        }
        if matches!(*request.method(), Method::GET | Method::HEAD) {
            return Ok(());
        }
        if header(ORIGIN).is_some_and(|origin| origin != self.origin) {
            return Err(Error::new(StatusCode::FORBIDDEN, "origin not allowed"));
        }
        let is_json = header(CONTENT_TYPE)
            .and_then(|value| value.split(';').next())
            .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"));
        let has_body = request.body().size_hint().exact() != Some(0);
        if has_body && !is_json {
            return Err(Error::new(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "content type must be application/json",
            ));
        }
        Ok(())
    }

    fn is_key(&self, key: &str) -> bool {
        key.as_bytes()
            .ct_eq(self.key.expose_secret().as_bytes())
            .into()
    }
}

fn is_api(path: &str) -> bool {
    path == "/api" || path.starts_with("/api/")
}

pub(super) async fn check(
    State(guard): State<Arc<Guard>>,
    request: Request,
    next: Next,
) -> Response {
    match guard.verify(&request) {
        Ok(()) => next.run(request).await,
        Err(error) => error.into_response(),
    }
}
