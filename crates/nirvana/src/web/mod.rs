//! nirvana web and the REST API, served on `127.0.0.1`.

mod api;
mod assets;
mod guard;
mod pages;
#[cfg(test)]
mod testing;

use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::Arc;

use axum::routing::get;
use axum::{Router, middleware};
use nirvana_core::Nirvana;
use secrecy::{ExposeSecret, SecretString};
use tokio::net::TcpListener;
use tracing::info;

use crate::web::guard::Guard;

const ADDRESS: Ipv4Addr = Ipv4Addr::LOCALHOST;

/// Returns the `Host` of the server on `port`.
fn host(port: u16) -> String {
    SocketAddrV4::new(ADDRESS, port).to_string()
}

/// Returns the URL of nirvana web on `port`.
pub(crate) fn url(port: u16) -> String {
    format!("http://{}", host(port))
}

/// The path of the home page.
pub(crate) const HOME: &str = "/";

/// The path of the profiles page.
pub(crate) const PROFILES: &str = "/profiles";

/// The route of the profiles page with a profile.
const PROFILE: &str = "/profiles/{name}";

/// The path of the timesheet.
pub(crate) const TIMESHEET: &str = "/timesheet";

/// The route of a timesheet view.
const TIMESHEET_VIEW: &str = "/timesheet/{view}";

/// The path of the setup wizard.
pub(crate) const SETUP: &str = "/setup";

/// Returns the URL of `path` on nirvana web on `port` with the web `key`,
/// which the page keeps and sends to the API.
pub(crate) fn keyed_url(port: u16, path: &str, key: &SecretString) -> String {
    format!("{}{path}#key={}", url(port), key.expose_secret())
}

/// Binds `127.0.0.1:port`.
pub(crate) async fn bind(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((ADDRESS, port))
        .await
        .map_err(|e| match e.kind() {
            ErrorKind::AddrInUse => io::Error::new(
                ErrorKind::AddrInUse,
                format!("port {port} is already in use"),
            ),
            _ => e,
        })
}

/// Serves on `listener` until `shutdown` resolves. `/api` requests need `key`.
pub(crate) async fn run(
    listener: TcpListener,
    nirvana: Arc<Nirvana>,
    key: SecretString,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let port = listener.local_addr()?.port();
    info!(url = url(port), "web server started");
    axum::serve(listener, router(nirvana, port, key))
        .with_graceful_shutdown(shutdown)
        .await?;
    info!("web server stopped");
    Ok(())
}

fn router(nirvana: Arc<Nirvana>, port: u16, key: SecretString) -> Router {
    Router::new()
        .nest("/api", api::router())
        .merge(assets::router())
        .route(PROFILES, get(pages::profiles))
        .route(PROFILE, get(pages::profiles))
        .route(HOME, get(pages::timesheet))
        .route(TIMESHEET, get(pages::timesheet))
        .route(TIMESHEET_VIEW, get(pages::timesheet))
        .route(SETUP, get(pages::setup))
        .fallback(get(pages::home))
        .layer(middleware::from_fn_with_state(
            Arc::new(Guard::new(port, key)),
            guard::check,
        ))
        .with_state(nirvana)
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, CONTENT_TYPE, HOST, ORIGIN};
    use axum::http::{Request, StatusCode};
    use axum::response::Response;
    use tower::ServiceExt;

    use super::*;

    const PORT: u16 = 5167;
    const HOST_VALUE: &str = "127.0.0.1:5167";
    const ORIGIN_VALUE: &str = "http://127.0.0.1:5167";
    const KEY: &str = "test-key";
    const BEARER: &str = "Bearer test-key";

    async fn send(request: Request<Body>) -> Response {
        let dir = tempfile::tempdir().unwrap();
        let nirvana = Nirvana::open_in(dir.path()).await.unwrap();
        router(Arc::new(nirvana), PORT, SecretString::from(KEY))
            .oneshot(request)
            .await
            .unwrap()
    }

    async fn get(host: &str, path: &str) -> Response {
        send(
            Request::get(path)
                .header(HOST, host)
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    async fn get_api(authorization: Option<&str>) -> Response {
        let mut request = Request::get("/api/nope").header(HOST, HOST_VALUE);
        if let Some(authorization) = authorization {
            request = request.header(AUTHORIZATION, authorization);
        }
        send(request.body(Body::empty()).unwrap()).await
    }

    async fn post(origin: Option<&str>, content_type: &str) -> Response {
        let mut request = Request::post("/api/nope")
            .header(HOST, HOST_VALUE)
            .header(AUTHORIZATION, BEARER)
            .header(CONTENT_TYPE, content_type);
        if let Some(origin) = origin {
            request = request.header(ORIGIN, origin);
        }
        send(request.body(Body::from("{}")).unwrap()).await
    }

    async fn body(response: Response) -> String {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[test]
    fn keyed_url_opens_path_with_key() {
        let key = SecretString::from(KEY);

        assert_eq!(
            keyed_url(PORT, HOME, &key),
            "http://127.0.0.1:5167/#key=test-key"
        );
        assert_eq!(
            keyed_url(PORT, SETUP, &key),
            "http://127.0.0.1:5167/setup#key=test-key"
        );
    }

    #[tokio::test]
    async fn rejects_foreign_host() {
        for host in [
            "example.com",
            "example.com:5167",
            "localhost:5167",
            "127.0.0.1:8080",
        ] {
            let response = get(host, "/").await;

            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{host}");
        }
    }

    #[tokio::test]
    async fn accepts_local_host() {
        let response = get(HOST_VALUE, "/").await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn rejects_post_from_foreign_origin() {
        for origin in [
            "http://example.com",
            "http://localhost:5167",
            "http://127.0.0.1:8080",
        ] {
            let response = post(Some(origin), "application/json").await;

            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{origin}");
        }
    }

    #[tokio::test]
    async fn accepts_post_without_origin() {
        let response = post(None, "application/json").await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn rejects_api_without_key() {
        for authorization in [
            None,
            Some("Bearer wrong"),
            Some(KEY),
            Some("Basic test-key"),
        ] {
            let response = get_api(authorization).await;

            assert_eq!(
                response.status(),
                StatusCode::UNAUTHORIZED,
                "{authorization:?}"
            );
            assert_eq!(
                body(response).await,
                r#"{"error":"missing or wrong web key"}"#
            );
        }
    }

    #[tokio::test]
    async fn serves_pages_and_assets_without_key() {
        for path in [
            "/",
            "/anything",
            "/setup",
            "/profiles",
            "/profiles/work",
            "/app.css",
            "/tokens.css",
            "/api.js",
            "/forms/connection.js",
            "/forms/profile.js",
            "/profiles.css",
            "/profiles.js",
            "/setup.css",
            "/setup.js",
            "/theme.js",
            "/timesheet",
            "/timesheet/day",
            "/timesheet/week",
            "/timesheet/month",
            "/timesheet.css",
            "/timesheet.js",
        ] {
            let response = get(HOST_VALUE, path).await;

            assert_eq!(response.status(), StatusCode::OK, "{path}");
        }
    }

    #[tokio::test]
    async fn rejects_post_without_json() {
        let response = post(Some(ORIGIN_VALUE), "text/plain").await;

        assert_eq!(response.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }

    #[tokio::test]
    async fn accepts_json_post_from_local_origin() {
        let response = post(Some(ORIGIN_VALUE), "application/json; charset=utf-8").await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn renders_shell_for_any_path() {
        for path in ["/", "/anything"] {
            let response = get(HOST_VALUE, path).await;

            assert_eq!(response.status(), StatusCode::OK, "{path}");
            let html = body(response).await;
            assert!(html.starts_with("<!DOCTYPE html>"), "{html}");
            assert!(html.contains(r#"class="sidebar""#), "{html}");
            assert!(
                html.contains(r#"<a href="/profiles" class="nav-item">"#),
                "{html}"
            );
            assert!(
                html.contains(r#"<script type="module" src="/app.js"></script>"#),
                "{html}"
            );
            assert!(html.contains(r#"x-show="$store.auth.missing""#), "{html}");
            assert!(
                html.contains(r#"<script src="/theme.js"></script>"#),
                "{html}"
            );
            assert!(
                html.contains(r#"x-on:click="$store.theme.set('dark')""#),
                "{html}"
            );
        }
    }

    #[tokio::test]
    async fn renders_profiles_in_shell() {
        for path in [PROFILES, "/profiles/work"] {
            let response = get(HOST_VALUE, path).await;

            assert_eq!(response.status(), StatusCode::OK, "{path}");
            let html = body(response).await;
            assert!(html.contains(r#"class="sidebar""#), "{html}");
            assert!(
                html.contains(r#"<a href="/profiles" class="nav-item active">"#),
                "{html}"
            );
            assert!(
                html.contains(r#"<script type="module" src="/profiles.js"></script>"#),
                "{html}"
            );
            assert!(
                html.contains(r#"<link rel="stylesheet" href="/profiles.css">"#),
                "{html}"
            );
            assert!(html.contains(r#"x-data="profiles""#), "{html}");
            assert!(html.contains(r#"<template x-if="creating">"#), "{html}");
            assert!(
                html.contains(r#"x-data="profileForm({ switch: true })""#),
                "{html}"
            );
            assert!(html.contains(r#"<template x-if="deleting">"#), "{html}");
            assert!(
                html.contains(r#"x-data="deleteProfile(viewing)""#),
                "{html}"
            );
            assert!(
                html.contains(r#"x-for="connection in connections ?? []""#),
                "{html}"
            );
            assert!(html.contains(r#"x-data="connectionCard""#), "{html}");
            assert!(
                html.contains(r#"x-on:click="busy || loading || save()""#),
                "{html}"
            );
            assert!(
                html.contains(r#"x-on:click="busy || renameProfile()""#),
                "{html}"
            );
            assert!(
                html.contains(r#"x-data="removeConnection(removing)""#),
                "{html}"
            );
            assert!(
                html.contains(r#"x-data="connectionForm({ requireTest: false, storage: '"#),
                "{html}"
            );
            assert!(html.contains(r#"x-show="$store.auth.missing""#), "{html}");
            assert!(
                html.contains(r#"<template x-if="!$store.auth.missing">"#),
                "{html}"
            );
        }
    }

    #[tokio::test]
    async fn renders_timesheet_in_shell() {
        for path in [
            HOME,
            TIMESHEET,
            "/timesheet/day",
            "/timesheet/week",
            "/timesheet/month",
        ] {
            let response = get(HOST_VALUE, path).await;

            assert_eq!(response.status(), StatusCode::OK, "{path}");
            let html = body(response).await;
            assert!(html.contains(r#"class="sidebar""#), "{html}");
            assert!(
                html.contains(r#"<a href="/timesheet" class="nav-item active">"#),
                "{html}"
            );
            assert!(
                html.contains(r#"<script type="module" src="/timesheet.js"></script>"#),
                "{html}"
            );
            assert!(
                html.contains(r#"<link rel="stylesheet" href="/timesheet.css">"#),
                "{html}"
            );
            assert!(
                html.contains(r#"x-data="timesheet" x-cloak x-show="loaded""#),
                "{html}"
            );
            assert!(html.contains(r#"x-on:click="go('day', date)""#), "{html}");
            assert!(html.contains(r#"x-on:click="go('week', date)""#), "{html}");
            assert!(html.contains(r#"x-on:click="go('month', date)""#), "{html}");
            assert!(html.contains(r#"x-text="label""#), "{html}");
            assert!(html.contains(r#"x-on:slot-changed="changed""#), "{html}");
            assert!(html.contains(r#"x-on:click="adding = true""#), "{html}");
            assert!(
                html.contains(r#"<template x-if="adding || editing">"#),
                "{html}"
            );
            assert!(
                html.contains(r#"x-data="slotForm(day, editing)""#),
                "{html}"
            );
            assert!(
                html.contains(r#"x-on:click="block.kind === 'running' || (editing = block.slot)""#),
                "{html}"
            );
            assert!(html.contains(r#"x-bind:disabled="readOnly""#), "{html}");
            assert!(html.contains(r#"x-bind:disabled="ticketLocked""#), "{html}");
            assert!(html.contains(r#"x-on:input="durationTyped()""#), "{html}");
            assert!(html.contains(r#"x-on:click="busy || remove()""#), "{html}");
            assert!(
                html.contains(r#"<template x-if="connections.length &gt; 1">"#),
                "{html}"
            );
            assert!(html.contains(r#"x-model="connection""#), "{html}");
            assert!(html.contains(r#"class="input uppercase""#), "{html}");
            assert!(
                html.contains(r#"<template x-if="view === 'month'">"#),
                "{html}"
            );
            assert!(html.contains(r#"x-for="week in weeks""#), "{html}");
            assert!(
                html.contains(r#"<template x-if="view === 'week'">"#),
                "{html}"
            );
            assert!(html.contains(r#"x-for="(cell, index) in week""#), "{html}");
            assert!(html.contains(r#"x-text="weekTotal(week)""#), "{html}");
            assert!(html.contains(r#"x-for="block in shape(cell)""#), "{html}");
            assert!(
                html.contains(r#"<template x-if="totals[cell.key]">"#),
                "{html}"
            );
            assert!(html.contains(r#"x-text="weekTotal(week)""#), "{html}");
            assert!(
                html.contains(r#"x-text="duration(monthSeconds)""#),
                "{html}"
            );
            assert!(
                html.contains(r#"x-on:click="go('day', cell.today ? null : cell.date)""#),
                "{html}"
            );
            assert!(html.contains(r#"class="modal drawer""#), "{html}");
            assert!(html.contains(r#"x-show="$store.auth.missing""#), "{html}");
        }
    }

    #[tokio::test]
    async fn renders_setup_without_sidebar() {
        let response = get(HOST_VALUE, "/setup").await;

        assert_eq!(response.status(), StatusCode::OK);
        let html = body(response).await;
        assert!(!html.contains(r#"class="sidebar""#), "{html}");
        assert!(
            html.contains(r#"<script type="module" src="/setup.js"></script>"#),
            "{html}"
        );
        assert!(
            html.contains(r#"<link rel="stylesheet" href="/setup.css">"#),
            "{html}"
        );
        assert!(html.contains(r#"x-data="setup""#), "{html}");
        assert!(
            html.contains(r#"x-data="profileForm({ switch: true })""#),
            "{html}"
        );
        assert!(
            html.contains(r#"x-data="connectionForm({ requireTest: true, storage: '"#),
            "{html}"
        );
        assert!(html.contains(r#"x-show="step === 2""#), "{html}");
        assert!(
            html.contains(r#"<ol x-cloak x-show="step !== null" class="steps">"#),
            "{html}"
        );
        assert!(html.contains(r#"x-show="$store.auth.missing""#), "{html}");
        assert!(
            html.contains(r#"<template x-if="!$store.auth.missing">"#),
            "{html}"
        );
    }

    #[tokio::test]
    async fn returns_json_404_for_unknown_api_path() {
        let response = get_api(Some(BEARER)).await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(body(response).await, r#"{"error":"not found"}"#);
    }

    #[tokio::test]
    async fn lets_browser_keep_fonts_and_images() {
        for path in ["/fonts/Inter/Bold.ttf", "/logo.svg"] {
            let response = get(HOST_VALUE, path).await;

            assert_eq!(response.headers()[CACHE_CONTROL], "max-age=86400", "{path}");
        }
        for path in ["/app.css", "/app.js", "/timesheet.js"] {
            let response = get(HOST_VALUE, path).await;

            assert_eq!(response.headers()[CACHE_CONTROL], "no-cache", "{path}");
        }
    }

    #[tokio::test]
    async fn serves_tokens_css() {
        let response = get(HOST_VALUE, "/tokens.css").await;

        assert_eq!(response.headers()[CONTENT_TYPE], "text/css");
        assert!(body(response).await.contains("--bg-default:"));
    }
}
