use std::ops::{Deref, DerefMut};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST, ORIGIN};
use axum::http::{Method, Request, StatusCode};
use nirvana_core::{TestConnection, TestService};
use secrecy::SecretString;
use serde_json::Value;
use tower::ServiceExt;

const PORT: u16 = 5167;

/// A router over a [`TestService`], which keeps its state across requests.
/// Setup goes through the service, requests through the router.
pub(super) struct TestServer {
    router: Router,
    service: TestService,
}

const KEY: &str = "test-key";

impl Deref for TestServer {
    type Target = TestService;

    fn deref(&self) -> &Self::Target {
        &self.service
    }
}

impl DerefMut for TestServer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.service
    }
}

impl TestServer {
    /// Returns a server with the active profile "test" and `connections`.
    pub(super) async fn new(connections: &[TestConnection]) -> Self {
        Self::serve(TestService::new(connections).await)
    }

    /// Returns a server without profiles.
    pub(super) async fn empty() -> Self {
        Self::serve(TestService::empty().await)
    }

    fn serve(service: TestService) -> Self {
        Self {
            router: super::router(service.nirvana(), PORT, SecretString::from(KEY)),
            service,
        }
    }

    pub(super) async fn get(&self, path: &str) -> (StatusCode, Value) {
        self.send(Method::GET, path, None).await
    }

    pub(super) async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.send(Method::POST, path, Some(body.to_string())).await
    }

    pub(super) async fn put(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.send(Method::PUT, path, Some(body.to_string())).await
    }

    pub(super) async fn patch(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.send(Method::PATCH, path, Some(body.to_string())).await
    }

    pub(super) async fn delete(&self, path: &str) -> (StatusCode, Value) {
        self.send(Method::DELETE, path, None).await
    }

    /// Sends a request with the allowed `Host` and the web key, with the
    /// allowed `Origin` unless it is a `GET`, and with a JSON content type if
    /// it has a body. An empty response body gives `Value::Null`.
    pub(super) async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(&method)
            .uri(path)
            .header(HOST, super::host(PORT))
            .header(AUTHORIZATION, format!("Bearer {KEY}"));
        if method != Method::GET {
            request = request.header(ORIGIN, super::url(PORT));
        }
        if body.is_some() {
            request = request.header(CONTENT_TYPE, "application/json");
        }
        let body = body.map_or_else(Body::empty, Body::from);
        let response = self
            .router
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();

        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body = match bytes.is_empty() {
            true => Value::Null,
            false => serde_json::from_slice(&bytes).unwrap(),
        };
        (status, body)
    }
}
