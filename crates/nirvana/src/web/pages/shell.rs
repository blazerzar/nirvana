use leptos::prelude::*;

use crate::web::pages::ui::{KeyNotice, Keyed};
use crate::web::{PROFILES, TIMESHEET};

/// The sidebar and the content pane around a page, with the nav link to the
/// `current` path marked.
#[component]
pub(super) fn Shell(
    #[prop(optional)] current: Option<&'static str>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    view! {
       <div class="shell">
            <Sidebar current />
            <main class="content">
                <KeyNotice />
                {children.map(|children| view! { <Keyed>{children()}</Keyed> })}
            </main>
        </div>
    }
}

#[component]
fn Sidebar(current: Option<&'static str>) -> impl IntoView {
    view! {
        <nav class="sidebar">
            <div class="brand">
                <img src="/logo.svg" width="24" height="24" alt="" />
                <span class="wordmark">"nirvana"</span>
                <span class="tag">"web"</span>
            </div>
            <div class="menu">
                <div class="nav">
                    <NavItem label="Timesheet" href=TIMESHEET current />
                    <NavItem label="Profiles" href=PROFILES current />
                </div>
                <div class="sidebar-footer">
                    <ThemeToggle />
                </div>
            </div>
        </nav>
    }
}

/// System, light and dark theme buttons, saved in this browser.
#[component]
fn ThemeToggle() -> impl IntoView {
    view! {
        <div class="theme-toggle" role="radiogroup" aria-label="theme" x-data>
            <ThemeOption theme="system" title="theme: follow system">
                <circle
                    cx="8"
                    cy="8"
                    r="5.5"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.5"
                />
                <path d="M8 2.5a5.5 5.5 0 0 1 0 11z" fill="currentColor" />
            </ThemeOption>
            <ThemeOption theme="light" title="theme: light">
                <circle cx="8" cy="8" r="3" fill="currentColor" />
                <path
                    d="M13 8h1.6M3 8H1.4M8 13v1.6M8 3V1.4M11.54 11.54l1.13 1.13M4.46 4.46 3.33 3.33M11.54 4.46l1.13-1.13M4.46 11.54l-1.13 1.13"
                    stroke="currentColor"
                    stroke-width="1.5"
                    stroke-linecap="round"
                />
            </ThemeOption>
            <ThemeOption theme="dark" title="theme: dark">
                <path d="M13 9.6A5.5 5.5 0 1 1 6.4 3a4.4 4.4 0 0 0 6.6 6.6z" fill="currentColor" />
            </ThemeOption>
        </div>
    }
}

#[component]
fn ThemeOption(theme: &'static str, title: &'static str, children: Children) -> impl IntoView {
    let selected = format!("$store.theme.value === '{theme}'");
    view! {
        <button
            type="button"
            class="theme-option"
            role="radio"
            title=title
            aria-label=title
            x-bind:class=format!("{{ active: {selected} }}")
            x-bind:aria-checked=selected
            x-on:click=format!("$store.theme.set('{theme}')")
        >
            <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
                {children()}
            </svg>
        </button>
    }
}

#[component]
fn NavItem(
    label: &'static str,
    href: &'static str,
    #[prop(optional_no_strip)] current: Option<&'static str>,
) -> impl IntoView {
    let active = current == Some(href);
    view! {
        <a class="nav-item" class:active=active href=href>
            {label}
        </a>
    }
}
