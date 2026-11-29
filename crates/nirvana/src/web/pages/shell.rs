use leptos::prelude::*;

use crate::web::PROFILES;
use crate::web::pages::ui::{KeyNotice, Keyed};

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
            <div class="nav">
                <NavItem label="Timesheet" />
                <NavItem label="Tickets" />
                <NavItem label="Profiles" href=PROFILES current />
                <NavItem label="Settings" />
            </div>
        </nav>
    }
}

#[component]
fn NavItem(
    label: &'static str,
    #[prop(optional)] href: Option<&'static str>,
    #[prop(optional_no_strip)] current: Option<&'static str>,
) -> impl IntoView {
    let active = href.is_some() && href == current;
    view! {
        <a class="nav-item" class:active=active href=href>
            {label}
        </a>
    }
}
