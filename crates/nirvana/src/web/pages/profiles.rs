use leptos::prelude::*;

use crate::web::pages::ui::{Button, Field, Input, Modal, Overlay, PageHead};

const DELETE_HINT: &str =
    "`removes ${viewing}'s slots, tickets and connections from this machine.`";

/// The profiles and the detail of the viewed one.
#[component]
pub(super) fn Profiles() -> impl IntoView {
    view! {
        <div
            x-data="profiles"
            x-on:profile-created="created($event.detail.name)"
            x-on:profile-deleted="deleted"
        >
            <PageHead
                title="Profiles"
                sub="each profile keeps its own slots, connections and settings."
            >
                <Button label="+ new profile" click="creating = true" />
            </PageHead>
            <p class="page-error" x-cloak x-show="error" x-text="error"></p>
            <div class="profiles" x-cloak x-show="viewing !== null">
                <ProfileList />
                <ProfileDetail />
            </div>
            <NewProfile />
            <DeleteProfile />
        </div>
    }
}

#[component]
fn ProfileList() -> impl IntoView {
    view! {
        <div class="profile-list">
            <template x-for="profile in profiles" x-bind:key="profile.name">
                <a
                    class="profile-item"
                    x-bind:href="href(profile.name)"
                    x-bind:class="{ selected: profile.name === selected }"
                    x-on:click="open($event, profile.name)"
                >
                    <span class="avatar" x-text="[...profile.name][0].toUpperCase()"></span>
                    <span class="profile-name" x-text="profile.name"></span>
                    <span class="active-badge" x-show="profile.active">
                        "active"
                    </span>
                </a>
            </template>
        </div>
    }
}

#[component]
fn ProfileDetail() -> impl IntoView {
    view! {
        <section class="profile-detail">
            <div class="profile-head">
                <h2 class="profile-title" x-text="viewing"></h2>
                <span class="profile-status" x-show="viewed?.active">
                    "active on this machine"
                </span>
                <template x-if="!viewed?.active">
                    <Button
                        label="switch to this profile"
                        primary=true
                        disabled="busy"
                        click="switchTo(viewing)"
                    />
                </template>
            </div>
            <Connections />
            <div class="profile-delete">
                <span class="profile-delete-hint" x-text=DELETE_HINT></span>
                <Button
                    label="delete profile"
                    danger=true
                    click="busy || loading || (deleting = true)"
                />
            </div>
        </section>
    }
}

#[component]
fn Connections() -> impl IntoView {
    view! {
        <div class="profile-body">
            <div class="section-label">"connections"</div>
            <p class="connections-empty" x-cloak x-show="connections?.length === 0">
                "no connections yet. slots in "
                <b x-text="viewing"></b>
                " stay local until you add one."
            </p>
            <div class="connections">
                <template x-for="connection in connections ?? []" x-bind:key="connection.name">
                    <div class="connection">
                        <span class="connection-name">
                            <b x-text="connection.name"></b>
                            <span class="provider-tag" x-text="provider(connection)"></span>
                        </span>
                        <span class="connection-info">
                            <span class="connection-sign-in" x-text="signIn(connection)"></span>
                            <span class="connection-meta">
                                <span x-text="mode(connection)"></span>
                                <span
                                    class="connection-warning"
                                    x-show="connection.storage === 'plaintext'"
                                    x-text="`· ${secret(connection)} in plain text`"
                                ></span>
                            </span>
                        </span>
                    </div>
                </template>
            </div>
        </div>
    }
}

#[component]
fn NewProfile() -> impl IntoView {
    view! {
        <Overlay
            show="creating"
            data="profileForm({ switch: true })"
            close="creating = false"
        >
            <form x-on:submit.prevent="submit">
                <Modal
                    title="new profile"
                    sub="a separate set of slots, connections and settings."
                    close="creating = false"
                    disabled="busy"
                    footer=view! {
                        <Button label="cancel" disabled="busy" click="creating = false" />
                        <Button
                            label="create profile"
                            primary=true
                            submit=true
                            disabled="!valid || busy"
                        />
                    }
                >
                    <Field label="name" error="error">
                        <Input model="name" placeholder="e.g. personal" autofocus=true />
                    </Field>
                </Modal>
            </form>
        </Overlay>
    }
}

#[component]
fn DeleteProfile() -> impl IntoView {
    view! {
        <Overlay show="deleting" data="deleteProfile(viewing)" close="deleting = false">
            <form x-on:submit.prevent="submit">
                <Modal
                    title="delete profile?"
                    title_text="`delete ${name}?`"
                    sub="this can't be undone."
                    close="deleting = false"
                    disabled="busy"
                    footer=view! {
                        <Button label="cancel" disabled="busy" click="deleting = false" />
                        <Button
                            label="delete profile"
                            primary=true
                            danger=true
                            submit=true
                            disabled="!confirmed || busy"
                        />
                    }
                >
                    <div class="section-label">"removed from this machine"</div>
                    <ul class="removed-list">
                        <li>"slots"</li>
                        <li>"tickets"</li>
                        <li>"connections and their stored tokens"</li>
                    </ul>
                    <label class="field">
                        <span class="field-label" x-text="`type ${name} to confirm`"></span>
                        <input
                            class="input"
                            type="text"
                            x-model="typed"
                            x-bind:placeholder="name"
                            x-init="$nextTick(() => $el.focus())"
                        />
                        <span class="field-error" x-cloak x-show="error" x-text="error"></span>
                    </label>
                </Modal>
            </form>
        </Overlay>
    }
}
