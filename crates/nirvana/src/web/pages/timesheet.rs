use leptos::prelude::*;

use crate::web::pages::ui::{Button, Field, Input, Modal, Overlay, PageHead};

const VIEWS: [&str; 3] = ["day", "week", "month"];

const LEGEND: [&str; 3] = ["published", "unpublished", "running"];

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

const HOURS: std::ops::Range<u32> = 0..24;

/// The timesheet of the active profile, by day, by week or by month.
#[component]
pub(super) fn Timesheet() -> impl IntoView {
    view! {
        <div
            x-data="timesheet"
            x-cloak
            x-show="loaded"
            x-on:slot-changed="changed"
            x-effect="document.title = pageTitle"
        >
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
            <Week />
            <Month />
            <SlotDrawer />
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
            <template x-if="view === 'day'">
                <div class="icon-toggle" role="radiogroup" aria-label="day layout">
                    <LayoutOption layout="timeline">
                        <rect x="2" y="2" width="12" height="4" rx="1" fill="currentColor" />
                        <rect
                            x="2"
                            y="8"
                            width="12"
                            height="6"
                            rx="1"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.4"
                        />
                    </LayoutOption>
                    <LayoutOption layout="list">
                        <path
                            d="M2 3h12M2 8h12M2 13h12"
                            stroke="currentColor"
                            stroke-width="1.6"
                            stroke-linecap="round"
                        />
                    </LayoutOption>
                </div>
            </template>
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
fn LayoutOption(layout: &'static str, children: Children) -> impl IntoView {
    let selected = format!("layout === '{layout}'");
    view! {
        <button
            type="button"
            class="icon-option"
            role="radio"
            title=layout
            aria-label=layout
            x-bind:class=format!("{{ active: {selected} }}")
            x-bind:aria-checked=selected
            x-on:click=format!("layout = '{layout}'")
        >
            <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
                {children()}
            </svg>
        </button>
    }
}

/// The days of the shown week, the timeline or the list of the shown day
/// and its summary.
#[component]
fn Day() -> impl IntoView {
    view! {
        <template x-if="view === 'day'">
            <div>
                <WeekStrip />
                <div class="day-body">
                    <template x-if="layout === 'timeline'">
                        <Timeline />
                    </template>
                    <template x-if="layout === 'list'">
                        <DayList />
                    </template>
                    <DayRail />
                </div>
            </div>
        </template>
    }
}

/// The days of the shown week with their totals and the shape of their
/// slots, each going to its day view.
#[component]
fn WeekStrip() -> impl IntoView {
    view! {
        <div class="week-strip">
            <template x-for="cell in week" x-bind:key="cell.key">
                <button
                    class="week-day"
                    type="button"
                    x-bind:class="{ active: cell.shown }"
                    x-bind:aria-current="cell.shown && 'date'"
                    x-on:click="go('day', cell.today ? null : cell.date)"
                >
                    <span class="week-day-head">
                        <span x-text="shortDay(cell.date)"></span>
                        <span class="week-day-today" x-show="cell.today">
                            "today"
                        </span>
                        <span
                            class="week-day-mark"
                            x-show="totals[cell.key]"
                            x-bind:class="{ unpublished: totals[cell.key]?.unpublished }"
                            x-text="totals[cell.key]?.unpublished ? '●' : '✓'"
                        ></span>
                    </span>
                    <span
                        class="week-day-total"
                        x-text="totals[cell.key] ? duration(totals[cell.key].seconds) : ''"
                    ></span>
                    <span class="day-shape">
                        <template x-for="part in shape(cell)" x-bind:key="part.slot.id">
                            <span
                                x-bind:class="part.kind"
                                x-bind:style="{ left: `${part.offset}%`, width: `${part.size}%` }"
                            ></span>
                        </template>
                    </span>
                </button>
            </template>
        </div>
    }
}

/// The hours of the shown day with its slots and the now line.
#[component]
fn Timeline() -> impl IntoView {
    view! {
        <div
            class="timeline"
            x-init="openTimeline($el); $watch('opening', () => openTimeline($el))"
        >
            <Hours />
            <div class="timeline-lane" x-bind:class="{ weekend }">
                <template x-for="block in blocks" x-bind:key="block.slot.id">
                    <div
                        class="block"
                        x-bind:class="[block.kind, block.minutes >= 40 ? 'tall' : '']"
                        x-on:click="editing = block.slot"
                        x-bind:style="{ top: `${block.offset}%`, height: `calc(${block.size}% - 2px)` }"
                    >
                        <span class="block-row">
                            <span class="block-key" x-text="block.slot.ticket.key"></span>
                            <span class="block-title" x-text="block.slot.ticket.title"></span>
                            <span
                                class="block-time"
                                x-show="block.minutes < 40"
                                x-text="timeRange(block.slot)"
                            ></span>
                            <span class="block-duration" x-text="duration(seconds(block.slot))"></span>
                        </span>
                        <template x-if="block.minutes >= 40">
                            <span class="block-row block-sub">
                                <span class="block-time" x-text="timeRange(block.slot)"></span>
                                <span
                                    class="block-state"
                                    x-show="block.kind !== 'running'"
                                    x-text="block.kind === 'published' ? '✓ published' : '● unpublished'"
                                ></span>
                            </span>
                        </template>
                    </div>
                </template>
                <div class="now-line" x-show="now !== null" x-bind:style="{ top: `${now}%` }"></div>
            </div>
        </div>
    }
}

/// The slots of the shown day from the newest, with the untracked gaps
/// between them.
#[component]
fn DayList() -> impl IntoView {
    view! {
        <div class="day-list">
            <template x-for="row in rows" x-bind:key="row.key">
                <div>
                    <template x-if="row.gap">
                        <button class="log-gap" type="button" x-on:click="adding = true">
                            <span x-text="row.time"></span>
                            <span class="log-gap-line"></span>
                            <span x-text="row.untracked"></span>
                        </button>
                    </template>
                    <template x-if="!row.gap">
                        <div
                            class="log-card"
                            x-bind:class="[row.kind, editing?.id === row.slot.id ? 'selected' : '']"
                            x-on:click="editing = row.slot"
                        >
                            <span class="log-card-row log-card-head">
                                <span class="log-card-time" x-text="timeRange(row.slot)"></span>
                                <span
                                    class="log-card-state"
                                    x-show="row.kind !== 'running'"
                                    x-text="row.kind === 'published' ? '✓ published' : '● unpublished'"
                                ></span>
                                <span class="block-duration" x-text="duration(seconds(row.slot))"></span>
                            </span>
                            <span class="log-card-row">
                                <span class="block-key" x-text="row.slot.ticket.key"></span>
                                <span class="block-title" x-text="row.slot.ticket.title"></span>
                            </span>
                        </div>
                    </template>
                </div>
            </template>
            <div class="day-list-empty" x-show="rows.length === 0">
                <span x-text="`nothing logged on ${shortDay(day)}`"></span>
                <span class="day-list-hint">"add a log or start tracking."</span>
            </div>
        </div>
    }
}

/// The hours of a day timeline.
#[component]
fn Hours() -> impl IntoView {
    view! {
        <div class="timeline-hours">
            {HOURS
                .map(|hour| view! { <span class="timeline-hour">{format!("{hour:02}:00")}</span> })
                .collect_view()}
        </div>
    }
}

/// The days of the shown week side by side.
#[component]
fn Week() -> impl IntoView {
    view! {
        <template x-if="view === 'week'">
            <div class="week">
                <WeekHead />
                <WeekBody />
            </div>
        </template>
    }
}

/// The total of the shown week and its days with their totals, each going to
/// its day view.
#[component]
fn WeekHead() -> impl IntoView {
    view! {
        <div class="week-head">
            <span class="week-total" x-text="weekTotal(week)"></span>
            <template x-for="cell in week" x-bind:key="cell.key">
                <button
                    class="week-head-day"
                    type="button"
                    x-bind:class="{ today: cell.today }"
                    x-on:click="go('day', cell.today ? null : cell.date)"
                >
                    <span class="week-day-head">
                        <span x-text="shortDay(cell.date)"></span>
                        <span class="week-day-today" x-show="cell.today">
                            "today"
                        </span>
                    </span>
                    <span class="week-head-facts">
                        <span
                            class="week-day-total"
                            x-bind:class="{ empty: !totals[cell.key] }"
                            x-text="totals[cell.key] ? duration(totals[cell.key].seconds) : '—'"
                        ></span>
                        <span
                            class="week-day-mark"
                            x-show="totals[cell.key]"
                            x-bind:class="{ unpublished: totals[cell.key]?.unpublished }"
                            x-text="totals[cell.key]?.unpublished ? '● unpublished' : '✓'"
                        ></span>
                    </span>
                </button>
            </template>
        </div>
    }
}

/// The hours of the days of the shown week with their slots and the now line.
#[component]
fn WeekBody() -> impl IntoView {
    view! {
        <div
            class="week-body"
            x-init="openTimeline($el); $watch('opening', () => openTimeline($el))"
        >
            <Hours />
            <template x-for="(cell, index) in week" x-bind:key="cell.key">
                <div class="timeline-lane" x-bind:class="{ weekend: index >= 5 }">
                    <WeekBlocks />
                    <div
                        class="now-line"
                        x-show="cell.today && nowOffset !== null"
                        x-bind:style="{ top: `${nowOffset}%` }"
                    ></div>
                </div>
            </template>
        </div>
    }
}

/// The slots of the day of `cell`, each opening the edit drawer.
#[component]
fn WeekBlocks() -> impl IntoView {
    view! {
        <template x-for="block in shape(cell)" x-bind:key="block.slot.id">
            <div
                class="block week-block"
                x-bind:class="[block.kind, block.minutes >= 30 ? 'tall' : '']"
                x-bind:title="`${block.slot.ticket.key} ${block.slot.ticket.title} · ${timeRange(block.slot)}`"
                x-on:click="editing = block.slot"
                x-bind:style="{ top: `${block.offset}%`, height: `calc(${block.size}% - 2px)` }"
            >
                <span class="block-row">
                    <span class="block-key" x-text="block.slot.ticket.key"></span>
                    <span class="block-time" x-text="timeRange(block.slot)"></span>
                </span>
                <template x-if="block.minutes >= 30">
                    <span class="week-block-title" x-text="block.slot.ticket.title"></span>
                </template>
            </div>
        </template>
    }
}

/// The total, the logs, the gaps and the tickets of the shown day.
#[component]
fn DayRail() -> impl IntoView {
    view! {
        <div class="day-rail">
            <div class="day-card">
                <div class="section-label" x-text="caption"></div>
                <div class="day-total" x-text="duration(summary.total)"></div>
                <div class="day-facts">
                    <span x-text="summary.facts"></span>
                    <span class="day-fact" x-show="summary.unpublished > 0">
                        <span class="unpublished-dot">"●"</span>
                        <span x-text="`${duration(summary.unpublished)} unpublished`"></span>
                    </span>
                    <span class="day-fact" x-show="summary.allPublished">
                        <span class="day-check">"✓"</span>
                        <span>"all published"</span>
                    </span>
                    <span class="day-gaps" x-show="summary.gaps" x-text="summary.gaps"></span>
                </div>
            </div>
            <div class="day-card">
                <div class="section-label">"by ticket"</div>
                <p class="day-empty" x-show="summary.tickets.length === 0">
                    "nothing logged"
                </p>
                <template x-for="ticket in summary.tickets" x-bind:key="ticket.id">
                    <div class="day-ticket">
                        <span class="day-ticket-head">
                            <span
                                class="day-ticket-key"
                                x-bind:class="{ running: ticket.running }"
                                x-text="ticket.key"
                            ></span>
                            <span class="day-ticket-title" x-text="ticket.title"></span>
                            <span x-text="duration(ticket.seconds)"></span>
                        </span>
                        <span class="day-ticket-foot">
                            <span class="day-ticket-bar">
                                <span class="published" x-bind:style="{ width: `${ticket.published}%` }"></span>
                                <span class="unpublished" x-bind:style="{ width: `${ticket.share}%` }"></span>
                            </span>
                            <span class="day-ticket-logs" x-text="ticket.facts"></span>
                        </span>
                    </div>
                </template>
            </div>
            <button class="day-add" type="button" x-on:click="adding = true"
                x-text="`+ add log to ${shortDay(day)}`"
            ></button>
        </div>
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

/// The drawer that adds a log, or edits or deletes the clicked one. A
/// published log is read-only.
#[component]
fn SlotDrawer() -> impl IntoView {
    view! {
        <Overlay
            show="adding || editing"
            data="slotForm(day, editing)"
            close="adding = false, editing = null"
        >
            <form x-on:submit.prevent="busy || readOnly || submit()">
                <Modal
                    title=""
                    title_text="title"
                    sub=""
                    sub_text="dayLabel"
                    close="busy || (adding = false, editing = null)"
                    drawer=true
                    footer=view! {
                        <template x-if="slot && !readOnly">
                            <span class="slot-delete">
                                <Button label="delete log" danger=true click="busy || remove()" />
                            </span>
                        </template>
                        <Button
                            label="cancel"
                            text="readOnly ? 'close' : 'cancel'"
                            click="busy || (adding = false, editing = null)"
                        />
                        <template x-if="!readOnly">
                            <Button
                                label="add log"
                                text="slot ? 'save' : 'add log'"
                                primary=true
                                submit=true
                                disabled="!valid"
                            />
                        </template>
                    }
                >
                    <p class="slot-notice" x-show="readOnly">
                        <span class="day-check">"✓"</span>
                        <span x-text="publishedText"></span>
                    </p>
                    <fieldset class="slot-fields" x-bind:disabled="readOnly">
                        <fieldset class="slot-fields" x-bind:disabled="ticketLocked">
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
                        </fieldset>
                        <Field label="day">
                            <input class="input" type="date" x-model="day" />
                        </Field>
                        <div class="slot-times">
                            <Field label="start">
                                <Input model="start" placeholder="hh:mm" input="startTyped()" />
                            </Field>
                            <Field label="stop">
                                <Input model="stop" placeholder="hh:mm" input="stopTyped()" />
                            </Field>
                            <Field label="duration">
                                <Input model="duration" placeholder="1h 30m" input="durationTyped()" />
                            </Field>
                        </div>
                    </fieldset>
                    <p class="field-error" x-cloak x-show="!readOnly && timeError" x-text="timeError"></p>
                    <p class="field-error" x-cloak x-show="error" x-text="error"></p>
                </Modal>
            </form>
        </Overlay>
    }
}
