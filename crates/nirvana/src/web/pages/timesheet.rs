use leptos::prelude::*;

use crate::web::pages::ui::{Button, Field, Input, Modal, Overlay, PageHead};

const VIEWS: [&str; 2] = ["day", "month"];

const LEGEND: [&str; 3] = ["published", "unpublished", "running"];

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

const HOURS: std::ops::Range<u32> = 8..20;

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
            <Day />
            <Month />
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

/// The days of the shown week, the timeline of the shown day and its summary.
#[component]
fn Day() -> impl IntoView {
    view! {
        <template x-if="view === 'day'">
            <div>
                <div class="week-strip">
                    <template x-for="cell in week" x-bind:key="cell.key">
                        <button
                            class="week-day"
                            type="button"
                            x-bind:class="{ active: cell.shown }"
                            x-bind:aria-current="cell.shown && 'date'"
                            x-on:click="go('day', cell.today ? null : cell.date)"
                        >
                            <span x-text="shortDay(cell.date)"></span>
                            <span class="week-day-today" x-show="cell.today">
                                "today"
                            </span>
                        </button>
                    </template>
                </div>
                <div class="day-body">
                    <div class="timeline" x-bind:class="{ weekend }">
                        <div class="timeline-hours">
                            {HOURS
                                .map(|hour| view! { <span class="timeline-hour">{format!("{hour:02}:00")}</span> })
                                .collect_view()}
                        </div>
                        <div class="timeline-lane">
                            <div class="now-line" x-show="now !== null" x-bind:style="{ top: `${now}%` }"></div>
                        </div>
                    </div>
                    <div class="day-rail">
                        <div class="day-card">
                            <div class="section-label" x-text="caption"></div>
                        </div>
                        <button class="day-add" type="button" x-on:click="adding = true"
                            x-text="`+ add log to ${shortDay(day)}`"
                        ></button>
                    </div>
                </div>
            </div>
        </template>
    }
}

/// The days of the shown month by week, each going to its day view.
#[component]
fn Month() -> impl IntoView {
    view! {
        <template x-if="view === 'month'">
            <div class="month">
                <div class="month-row month-head">
                    {WEEKDAYS.iter().map(|weekday| view! { <span>{*weekday}</span> }).collect_view()}
                    <span class="month-week">"week"</span>
                </div>
                <template x-for="week in weeks" x-bind:key="week[0].key">
                    <div class="month-row">
                        <template x-for="(cell, index) in week" x-bind:key="cell.key">
                            <button
                                class="month-day"
                                type="button"
                                x-bind:class="{ outside: !cell.inMonth, weekend: index >= 5 }"
                                x-on:click="go('day', cell.today ? null : cell.date)"
                            >
                                <span class="month-day-head">
                                    <span
                                        class="month-date"
                                        x-bind:class="{ today: cell.today }"
                                        x-text="cell.date.getDate()"
                                    ></span>
                                    <span class="month-dot" x-show="totals[cell.key]?.unpublished">
                                        "●"
                                    </span>
                                </span>
                                <template x-if="totals[cell.key]">
                                    <span class="month-hours">
                                        <span x-text="duration(totals[cell.key].seconds)"></span>
                                        <span class="month-bar">
                                            <span
                                                class="month-bar-fill"
                                                x-bind:class="{ unpublished: totals[cell.key].unpublished }"
                                                x-bind:style="{ width: `${barWidth(totals[cell.key].seconds)}%` }"
                                            ></span>
                                        </span>
                                    </span>
                                </template>
                            </button>
                        </template>
                        <span class="month-week-total" x-text="weekTotal(week)"></span>
                    </div>
                </template>
                <div class="month-footer">
                    <span x-text="`${monthName} total`"></span>
                    <span class="month-footer-total" x-text="duration(monthSeconds)"></span>
                </div>
            </div>
        </template>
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
