mod connection;
mod profiles;
mod setup;
mod shell;
mod timesheet;
mod ui;

use std::sync::Arc;

use axum::extract::State;
use axum::response::Html;
use leptos::prelude::*;
use nirvana_core::Nirvana;

use crate::web::pages::profiles::Profiles;
use crate::web::pages::setup::Setup;
use crate::web::pages::shell::Shell;
use crate::web::pages::timesheet::Timesheet;
use crate::web::{PROFILES, TIMESHEET};

/// Renders a full HTML document with `title`, the page's `styles`, module
/// `scripts` and `body`.
fn page(
    title: &'static str,
    styles: &'static [&'static str],
    scripts: &'static [&'static str],
    body: impl IntoView + 'static,
) -> Html<String> {
    let html = view! {
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <title>{title}</title>
                <link rel="icon" href="/favicon.svg" />
                <script src="/theme.js"></script>
                <link rel="stylesheet" href="/tokens.css" />
                <link rel="stylesheet" href="/app.css" />
                {styles
                    .iter()
                    .map(|href| view! { <link rel="stylesheet" href=*href /> })
                    .collect_view()}
                <script type="module" src="/app.js"></script>
                {scripts
                    .iter()
                    .map(|src| view! { <script type="module" src=*src></script> })
                    .collect_view()}
                <script defer src="/vendor/alpine.js"></script>
            </head>
            <body>{body}</body>
        </html>
    }
    .to_html();
    Html(format!("<!DOCTYPE html>{html}"))
}

pub(super) async fn home() -> Html<String> {
    page("Nirvana", &[], &[], view! { <Shell /> })
}

pub(super) async fn profiles(State(nirvana): State<Arc<Nirvana>>) -> Html<String> {
    let keyring = nirvana.keyring_status().await.is_ok();
    page(
        "Profiles · Nirvana",
        &["/profiles.css"],
        &["/profiles.js"],
        view! {
            <Shell current=PROFILES>
                <Profiles keyring />
            </Shell>
        },
    )
}

pub(super) async fn timesheet() -> Html<String> {
    page(
        "Nirvana",
        &["/timesheet.css"],
        &["/timesheet.js"],
        view! {
            <Shell current=TIMESHEET>
                <Timesheet />
            </Shell>
        },
    )
}

pub(super) async fn setup(State(nirvana): State<Arc<Nirvana>>) -> Html<String> {
    let keyring = nirvana.keyring_status().await.is_ok();
    page(
        "Set up · Nirvana",
        &["/setup.css"],
        &["/setup.js"],
        view! { <Setup keyring /> },
    )
}
