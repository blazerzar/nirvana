use axum::Router;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::routing::get;

use crate::tokens::tokens_css;

/// Path, content type and contents of each embedded file.
const FILES: [(&str, &str, &[u8]); 20] = [
    (
        "/app.css",
        "text/css",
        include_bytes!("../../assets/web/app.css"),
    ),
    (
        "/app.js",
        "text/javascript",
        include_bytes!("../../assets/web/app.js"),
    ),
    (
        "/api.js",
        "text/javascript",
        include_bytes!("../../assets/web/api.js"),
    ),
    (
        "/forms/connection.js",
        "text/javascript",
        include_bytes!("../../assets/web/forms/connection.js"),
    ),
    (
        "/forms/profile.js",
        "text/javascript",
        include_bytes!("../../assets/web/forms/profile.js"),
    ),
    (
        "/profiles.css",
        "text/css",
        include_bytes!("../../assets/web/profiles.css"),
    ),
    (
        "/profiles.js",
        "text/javascript",
        include_bytes!("../../assets/web/profiles.js"),
    ),
    (
        "/setup.css",
        "text/css",
        include_bytes!("../../assets/web/setup.css"),
    ),
    (
        "/setup.js",
        "text/javascript",
        include_bytes!("../../assets/web/setup.js"),
    ),
    (
        "/theme.js",
        "text/javascript",
        include_bytes!("../../assets/web/theme.js"),
    ),
    (
        "/timesheet.css",
        "text/css",
        include_bytes!("../../assets/web/timesheet.css"),
    ),
    (
        "/timesheet.js",
        "text/javascript",
        include_bytes!("../../assets/web/timesheet.js"),
    ),
    (
        "/logo.svg",
        "image/svg+xml",
        include_bytes!("../../assets/logo.svg"),
    ),
    (
        "/favicon.svg",
        "image/svg+xml",
        include_bytes!("../../assets/favicon.svg"),
    ),
    (
        "/vendor/alpine.js",
        "text/javascript",
        include_bytes!("../../assets/web/vendor/alpine-3.17.5.min.js"),
    ),
    (
        "/fonts/Inter/Bold.ttf",
        "font/ttf",
        include_bytes!("../../assets/fonts/Inter/Bold.ttf"),
    ),
    (
        "/fonts/JetBrainsMono/Regular.ttf",
        "font/ttf",
        include_bytes!("../../assets/fonts/JetBrainsMono/Regular.ttf"),
    ),
    (
        "/fonts/JetBrainsMono/Medium.ttf",
        "font/ttf",
        include_bytes!("../../assets/fonts/JetBrainsMono/Medium.ttf"),
    ),
    (
        "/fonts/JetBrainsMono/SemiBold.ttf",
        "font/ttf",
        include_bytes!("../../assets/fonts/JetBrainsMono/SemiBold.ttf"),
    ),
    (
        "/fonts/JetBrainsMono/Bold.ttf",
        "font/ttf",
        include_bytes!("../../assets/fonts/JetBrainsMono/Bold.ttf"),
    ),
];

/// Lets the browser keep fonts and images for a day, so a page load can use
/// them before its first paint. Scripts and styles are checked on every load,
/// so a new version applies right away.
fn cache_control(content_type: &str) -> &'static str {
    if content_type.starts_with("font/") || content_type.starts_with("image/") {
        "max-age=86400"
    } else {
        "no-cache"
    }
}

pub(super) fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    let tokens = Router::new().route(
        "/tokens.css",
        get(|| async { ([(CONTENT_TYPE, "text/css")], tokens_css()) }),
    );
    FILES
        .into_iter()
        .fold(tokens, |router, (path, content_type, contents)| {
            router.route(
                path,
                get(move || async move {
                    let headers = [
                        (CONTENT_TYPE, content_type),
                        (CACHE_CONTROL, cache_control(content_type)),
                    ];
                    (headers, contents)
                }),
            )
        })
}
