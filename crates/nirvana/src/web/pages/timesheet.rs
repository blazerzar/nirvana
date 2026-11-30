use leptos::prelude::*;

use crate::web::pages::ui::{Button, PageHead};

const VIEWS: [&str; 2] = ["day", "month"];

const LEGEND: [&str; 3] = ["published", "unpublished", "running"];

/// The timesheet of the active profile, by day or by month.
#[component]
pub(super) fn Timesheet() -> impl IntoView {
    view! {
        <div x-data="timesheet" x-cloak x-show="loaded">
            <PageHead title="Timesheet" sub="" sub_text="sub">
                <span class="unpublished-total" x-cloak x-show="unpublished?.slots > 0">
                    <span class="unpublished-dot">"●"</span>
                    <span x-text="`${duration(unpublished?.seconds)} unpublished`"></span>
                    <span class="unpublished-hint">"· publish from the desktop app"</span>
                </span>
            </PageHead>
            <p class="page-error" x-cloak x-show="error" x-text="error"></p>
            <Controls />
        </div>
    }
}

#[component]
fn Controls() -> impl IntoView {
    view! {
        <div class="timesheet-controls">
            <div class="seg">
                {VIEWS
                    .iter()
                    .map(|view| {
                        view! {
                            <button
                                class="seg-option"
                                type="button"
                                x-bind:class=format!("{{ active: view === '{view}' }}")
                                x-on:click=format!("go('{view}', date)")
                            >
                                {*view}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <span class="period">
                <Button label="‹" click="step(-1)" />
                <span class="period-label" x-text="label"></span>
                <Button label="›" click="step(1)" />
            </span>
            <Button label="today" click="go(view, null)" />
            <span class="legend">
                {LEGEND
                    .iter()
                    .map(|kind| {
                        view! {
                            <span>
                                <span class=format!("swatch {kind}")></span>
                                {*kind}
                            </span>
                        }
                    })
                    .collect_view()}
            </span>
        </div>
    }
}
