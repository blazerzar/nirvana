use leptos::prelude::*;

use crate::web::HOME;
use crate::web::pages::connection::{ConnectionFields, ConnectionTest, storages};
use crate::web::pages::ui::{Button, Field, Input, KeyNotice, Modal};

const STEPS: [&str; 3] = [
    "create a profile",
    "connect Jira or Linear",
    "start tracking",
];

/// The first-run wizard: create a profile, connect Jira or Linear, done.
#[component]
pub(super) fn Setup(keyring: bool) -> impl IntoView {
    view! {
        <main
            class="setup"
            x-data="setup"
            x-on:profile-created="profile = $event.detail; step++"
            x-on:connection-added="connections.push($event.detail); step++"
        >
            <KeyNotice />
            <div class="setup-head">
                <img src="/logo.svg" width="32" height="32" alt="" />
                <h1 class="setup-title">"Set up Nirvana"</h1>
            </div>
            <p
                class="field-error"
                x-cloak
                x-show="error && !$store.auth.missing"
                x-text="error"
            ></p>
            <Steps />
            <ProfileStep />
            <ConnectStep keyring />
            <DoneStep />
        </main>
    }
}

#[component]
fn Steps() -> impl IntoView {
    view! {
        <ol class="steps" x-cloak x-show="step !== null">
            {STEPS
                .iter()
                .enumerate()
                .map(|(index, label)| {
                    let number = index + 1;
                    view! {
                        <li class="step" x-bind:class=format!("stepState({index})")>
                            <span
                                class="step-number"
                                x-text=format!("step > {index} ? '✓' : '{number}'")
                            >
                                {number}
                            </span>
                            {*label}
                        </li>
                    }
                })
                .collect_view()}
        </ol>
    }
}

#[component]
fn ProfileStep() -> impl IntoView {
    view! {
        <form
            x-cloak
            x-show="step === 0"
            x-data="profileForm({ switch: true })"
            x-on:submit.prevent="submit"
        >
            <Modal
                title="create a profile"
                sub="a profile keeps its own slots, connections and settings. you can add more later."
                footer=view! {
                    <Button label="create profile" primary=true submit=true disabled="!valid || busy" />
                }
            >
                <Field label="name" error="error">
                    <Input model="name" placeholder="e.g. work" />
                </Field>
            </Modal>
        </form>
    }
}

#[component]
fn ConnectStep(keyring: bool) -> impl IntoView {
    let storages = storages(keyring);
    let (storage, _) = storages[0];
    view! {
        <template x-if="step === 1">
            <form
                x-data=format!("connectionForm({{ requireTest: true, storage: '{storage}' }})")
                x-on:submit.prevent="save"
            >
                <Modal
                    title="connect Jira or Linear"
                    sub="required. nirvana reads ticket names and descriptions from here. tokens and keys go to your OS keyring unless you choose plain text."
                    footer=view! {
                        <ConnectionTest />
                        <Button
                            label="save and continue"
                            primary=true
                            submit=true
                            disabled="!canSave"
                        />
                    }
                >
                    <ConnectionFields storages />
                </Modal>
            </form>
        </template>
    }
}

#[component]
fn DoneStep() -> impl IntoView {
    view! {
        <div x-cloak x-show="step === 2">
            <Modal
                title="you're set"
                sub="the desktop app picked up the new profile."
                footer=view! {
                    <Button label="add another connection" click="step = 1" />
                    <a class="button primary" href=HOME>
                        "open timesheet"
                    </a>
                }
            >
                <ul class="done-list">
                    <li>
                        <span class="check">"✓"</span>
                        "profile "
                        <b x-text="profile?.name"></b>
                    </li>
                    <template x-for="connection in connections" x-bind:key="connection.name">
                        <li>
                            <span class="check">"✓"</span>
                            "connection "
                            <b x-text="connection.name"></b>
                            <span
                                class="badge"
                                x-show="connection.ms !== undefined"
                                x-text="`connected · ${connection.ms} ms`"
                            ></span>
                        </li>
                    </template>
                </ul>
                <p class="done-note">
                    "back in the desktop app, press "
                    <kbd class="key">"s"</kbd>
                    " and type a ticket key to start tracking."
                </p>
            </Modal>
        </div>
    }
}
