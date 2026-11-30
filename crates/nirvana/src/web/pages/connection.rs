use leptos::prelude::*;

use crate::web::pages::ui::{Field, Input, SecretInput, Seg, Toggle};

const KINDS: &[(&str, &str)] = &[
    ("jira-cloud", "Jira Cloud"),
    ("jira-dc", "Jira Data Center"),
    ("linear", "Linear"),
];
const STORAGES: &[(&str, &str)] = &[("keyring", "OS keyring"), ("plaintext", "plain text")];

/// The token storages to offer, without the keyring when it is unavailable.
pub(super) fn storages(keyring: bool) -> &'static [(&'static str, &'static str)] {
    if keyring { STORAGES } else { &STORAGES[1..] }
}

/// The fields of a new Jira or Linear connection, bound to `connectionForm`.
#[component]
pub(super) fn ConnectionFields(storages: &'static [(&'static str, &'static str)]) -> impl IntoView {
    view! {
        <Seg label="service" model="kind" options=KINDS />
        <template x-if="jira">
            <div>
                <JiraFields storages />
            </div>
        </template>
        <template x-if="!jira">
            <div>
                <LinearFields storages />
            </div>
        </template>
        <p class="form-warning" x-cloak x-show="storage === 'plaintext'">
            "saved in plain text in the database."
        </p>
        <div class="section-label">"connection settings"</div>
        <ConnectionSettings />
    }
}

/// The settings toggles of a Jira or Linear connection.
#[component]
pub(super) fn ConnectionSettings() -> impl IntoView {
    view! {
        <template x-if="jira">
            <div>
                <JiraSettings />
            </div>
        </template>
        <template x-if="!jira">
            <div>
                <LinearSettings />
            </div>
        </template>
    }
    .into_any()
}

#[component]
fn JiraFields(storages: &'static [(&'static str, &'static str)]) -> impl IntoView {
    view! {
        <div class="field-row">
            <Field label="name">
                <Input model="name" placeholder="e.g. acme" />
            </Field>
            <Field label="Jira base url">
                <Input model="host" placeholder="https://you.atlassian.net" />
            </Field>
        </div>
        <div class="field-row">
            <template x-if="kind === 'jira-cloud'">
                <Field label="email">
                    <Input model="identity" placeholder="joe@acme.example" />
                </Field>
            </template>
            <template x-if="kind === 'jira-cloud'">
                <Field label="API token">
                    <SecretInput model="token" placeholder="paste token" />
                </Field>
            </template>
            <template x-if="kind === 'jira-dc'">
                <Field label="personal access token">
                    <SecretInput model="token" placeholder="paste token" />
                </Field>
            </template>
        </div>
        <Seg label="store the token in" model="storage" options=storages />
    }
}

#[component]
fn LinearFields(storages: &'static [(&'static str, &'static str)]) -> impl IntoView {
    view! {
        <div class="field-row">
            <Field label="name">
                <Input model="name" placeholder="e.g. lumen" />
            </Field>
            <Field label="workspace url">
                <Input model="host" placeholder="https://linear.app/workspace" />
            </Field>
        </div>
        <div class="field-row">
            <Field label="personal API key">
                <SecretInput model="token" placeholder="lin_api_…" />
            </Field>
        </div>
        <Seg label="store the API key in" model="storage" options=storages />
    }
}

/// The publish and squash toggles of a Jira connection, ignoring clicks while `busy`.
#[component]
fn JiraSettings() -> impl IntoView {
    view! {
        <Toggle
            label="publish worklogs to Jira"
            sub="off: logs stay local. ticket names still sync from this connection."
            model="publish"
            busy="busy"
        />
        <Toggle
            label="squash worklogs"
            sub="one worklog per ticket per day instead of one per slot."
            model="squash"
            disabled="!publish"
            busy="busy"
        />
    }
}

/// The publish and squash toggles of a Linear connection, ignoring clicks while `busy`.
#[component]
fn LinearSettings() -> impl IntoView {
    view! {
        <Toggle
            label="publish time to Linear"
            sub="off: ticket names only. Linear has no worklogs, so time is posted as a comment on the issue."
            model="publish"
            busy="busy"
        />
        <Toggle
            label="squash comments"
            sub="one comment per ticket per day instead of one per slot."
            model="squash"
            disabled="!publish"
            busy="busy"
        />
    }
}

/// The test result of `connectionForm` and the button that runs the test.
#[component]
pub(super) fn ConnectionTest() -> impl IntoView {
    view! {
        <span class="test-status" x-cloak x-show="test === 'testing'">
            <span class="pulse"></span>
            "testing · signing in…"
        </span>
        <span
            class="test-status success"
            x-cloak
            x-show="test === 'ok' && !error"
            x-text="`✓ connected · ${ms} ms`"
        ></span>
        <span class="test-status danger" x-cloak x-show="error" x-text="`× ${error}`"></span>
        <button
            class="button"
            type="button"
            x-on:click="runTest"
            x-bind:disabled="!filled || test === 'testing'"
            x-text="test === 'testing' ? 'testing…' : test === 'fail' ? 'test again' : 'test'"
        >
            "test"
        </button>
    }
}
