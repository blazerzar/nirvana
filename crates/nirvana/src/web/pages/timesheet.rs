use leptos::prelude::*;

use crate::web::pages::ui::{Button, Field, Input, Modal, Overlay, PageHead};

const VIEWS: [&str; 2] = ["day", "month"];

const LEGEND: [&str; 3] = ["published", "unpublished", "running"];

/// The timesheet of the active profile, by day or by month.
#[component]
pub(super) fn Timesheet() -> impl IntoView {
    view! {
        <div x-data="timesheet" x-cloak x-show="loaded" x-on:slot-added="added">
            <PageHead title="Timesheet" sub="" sub_text="sub">
                <span class="unpublished-total" x-cloak x-show="unpublished?.slots > 0">
                    <span class="unpublished-dot">"●"</span>
                    <span x-text="`${duration(unpublished?.seconds)} unpublished`"></span>
                    <span class="unpublished-hint">"· publish from the desktop app"</span>
                </span>
                <Button label="+ add log" primary=true click="adding = true" />
            </PageHead>
            <p class="page-error" x-cloak x-show="error" x-text="error"></p>
            <Controls />
            <AddLog />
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

#[component]
fn AddLog() -> impl IntoView {
    view! {
        <Overlay show="adding" data="slotForm(day)" close="adding = false">
            <form x-on:submit.prevent="busy || submit()">
                <Modal
                    title="add log"
                    sub=""
                    sub_text="dayLabel"
                    close="busy || (adding = false)"
                    drawer=true
                    footer=view! {
                        <Button label="cancel" click="busy || (adding = false)" />
                        <Button label="add log" primary=true submit=true disabled="!valid" />
                    }
                >
                    <Field label="ticket">
                        <Input model="ticket" placeholder="e.g. NIR-12" autofocus=true uppercase=true />
                    </Field>
                    <template x-if="connections.length > 1">
                        <Field label="connection">
                            <select class="input" x-model="connection">
                                <option value="">"all connections"</option>
                                <template x-for="connection in connections" x-bind:key="connection.name">
                                    <option x-bind:value="connection.name" x-text="connection.name"></option>
                                </template>
                            </select>
                        </Field>
                    </template>
                    <Field label="day">
                        <input class="input" type="date" x-model="day" />
                    </Field>
                    <div class="slot-times">
                        <Field label="start">
                            <Input model="start" placeholder="hh:mm" />
                        </Field>
                        <Field label="stop">
                            <Input model="stop" placeholder="hh:mm" />
                        </Field>
                        <div class="field">
                            <span class="field-label">"duration"</span>
                            <span class="slot-duration" x-text="durationText"></span>
                        </div>
                    </div>
                    <p class="field-error" x-cloak x-show="timeError" x-text="timeError"></p>
                    <p class="field-error" x-cloak x-show="error" x-text="error"></p>
                </Modal>
            </form>
        </Overlay>
    }
}
