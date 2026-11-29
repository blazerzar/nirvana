use leptos::prelude::*;

use crate::web::pages::ui::{Button, Field, Input, KeyNotice, Modal};

const STEPS: [&str; 3] = [
    "create a profile",
    "connect Jira or Linear",
    "start tracking",
];

/// The first-run wizard: create a profile, connect Jira or Linear, done.
#[component]
pub(super) fn Setup() -> impl IntoView {
    view! {
        <main class="setup" x-data="setup" x-on:profile-created="step++">
            <KeyNotice />
            <div class="setup-head">
                <img src="/logo.svg" width="32" height="32" alt="" />
                <h1 class="setup-title">"Set up Nirvana"</h1>
            </div>
            <Steps />
            <ProfileStep />
        </main>
    }
}

#[component]
fn Steps() -> impl IntoView {
    view! {
        <ol class="steps">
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
            x-show="step === 0"
            x-data="profileForm({ switch: true })"
            x-on:submit.prevent="submit"
        >
            <Modal
                title="create a profile"
                sub="a profile keeps its own logs, connections and settings. you can add more later."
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
