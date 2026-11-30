use leptos::prelude::*;

use crate::web::pages::connection::{
    ConnectionFields, ConnectionSettings, ConnectionTest, storages,
};
use crate::web::pages::ui::{
    Button, Field, Input, Modal, Overlay, PageHead, SecretInput, Seg, Toggle,
};

const DELETE_HINT: &str =
    "`removes ${viewing}'s slots, tickets and connections from this machine.`";

/// The profiles and the detail of the viewed one.
#[component]
pub(super) fn Profiles(keyring: bool) -> impl IntoView {
    let storages = storages(keyring);
    view! {
        <div
            x-data="profiles"
            x-on:profile-created="created($event.detail.name)"
            x-on:profile-deleted="deleted"
            x-on:connection-removed="removed"
            x-on:connection-added="added"
        >
            <PageHead
                title="Profiles"
                sub="each profile keeps its own slots, connections and settings."
            >
                <Button label="+ new profile" click="loading || (creating = true)" />
            </PageHead>
            <p class="page-error" x-cloak x-show="error" x-text="error"></p>
            <div class="profiles" x-cloak x-show="viewing !== null">
                <ProfileList />
                <ProfileDetail storages />
            </div>
            <NewProfile />
            <DeleteProfile />
            <RemoveConnection />
            <AddConnection storages />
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
fn ProfileDetail(storages: &'static [(&'static str, &'static str)]) -> impl IntoView {
    view! {
        <section class="profile-detail">
            <div class="profile-head">
                <ProfileName />
                <span class="profile-status" x-show="renaming === null && viewed?.active">
                    "active on this machine"
                </span>
                <template x-if="renaming === null && !viewed?.active">
                    <Button
                        label="switch to this profile"
                        primary=true
                        click="busy || switchTo(viewing)"
                    />
                </template>
            </div>
            <Connections storages />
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
fn ProfileName() -> impl IntoView {
    view! {
        <template x-if="renaming === null">
            <div class="profile-name-row">
                <h2 class="profile-title" x-text="viewing"></h2>
                <button
                    class="link"
                    type="button"
                    x-on:click="busy || loading || (renaming = viewing)"
                >
                    "rename"
                </button>
            </div>
        </template>
        <template x-if="renaming !== null">
            <div class="profile-rename">
                <div class="profile-rename-row">
                    <input
                        class="input"
                        type="text"
                        x-model="renaming"
                        x-init="$nextTick(() => $el.select())"
                        x-on:keydown.enter="busy || renameProfile()"
                        x-on:keydown.escape="busy || (renaming = null)"
                    />
                    <Button
                        label="save"
                        primary=true
                        disabled="renaming.trim() === '' || renaming.trim() === viewing"
                        click="busy || renameProfile()"
                    />
                    <Button label="cancel" click="busy || (renaming = null)" />
                </div>
                <span class="field-error" x-cloak x-show="renameError" x-text="renameError"></span>
            </div>
        </template>
    }
    .into_any()
}

#[component]
fn Connections(storages: &'static [(&'static str, &'static str)]) -> impl IntoView {
    view! {
        <div class="profile-body">
            <div class="connections-head">
                <div class="section-label">"connections"</div>
                <template x-if="viewed?.active">
                    <Button
                        label="+ add connection"
                        click="busy || loading || (adding = true)"
                    />
                </template>
            </div>
            <p class="connections-empty" x-cloak x-show="connections?.length === 0">
                "no connections yet. slots in "
                <b x-text="viewing"></b>
                " stay local until you add one."
            </p>
            <div class="connections">
                <template
                    x-for="connection in connections ?? []"
                    x-bind:key="connection.id"
                >
                    <ConnectionCard storages />
                </template>
            </div>
        </div>
    }
}

#[component]
fn ConnectionCard(storages: &'static [(&'static str, &'static str)]) -> impl IntoView {
    view! {
        <div
            class="connection"
            x-bind:class="{ open }"
            x-data="connectionCard"
        >
            <div class="connection-row">
                <ConnectionSummary />
                <template x-if="viewed?.active">
                    <ConnectionActions />
                </template>
            </div>
            <TestResult />
            <template x-if="open && viewed?.active">
                <ConnectionEdit storages />
            </template>
        </div>
    }
    .into_any()
}

#[component]
fn ConnectionSummary() -> impl IntoView {
    view! {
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
    }
}

#[component]
fn ConnectionActions() -> impl IntoView {
    view! {
        <span class="connection-actions">
            <Button
                label="settings ▾"
                text="open ? 'settings ▴' : 'settings ▾'"
                click="open = !open"
            />
            <Button
                label="test"
                text="test === 'testing' ? 'testing…' : 'test'"
                disabled="test === 'testing'"
                click="runTest"
            />
            <Button label="remove" click="busy || loading || (removing = connection.name)" />
        </span>
    }
}

#[component]
fn TestResult() -> impl IntoView {
    view! {
        <div class="connection-test" x-cloak x-show="test !== null">
            <span x-show="test === 'testing'">
                <span class="pulse"></span>
                <span x-text="`testing ${connection.host} · signing in…`"></span>
            </span>
            <span class="success" x-show="test === 'ok'" x-text="`✓ connected · ${ms} ms`"></span>
            <span class="danger" x-show="test === 'fail'" x-text="`× ${testError}`"></span>
        </div>
    }
}

/// The name, sign-in, token storage and settings of a connection, saved
/// together from the footer.
#[component]
fn ConnectionEdit(storages: &'static [(&'static str, &'static str)]) -> impl IntoView {
    view! {
        <div class="connection-settings">
            <div class="edit-section">
                <div class="section-label">"name"</div>
                <div class="edit-grid" x-bind:class="{ wide: kind === 'jira-cloud' }">
                    <Field label="connection name" error="nameError">
                        <Input model="name" placeholder="e.g. acme" />
                    </Field>
                </div>
            </div>
            <div class="edit-section">
                <div class="section-label">"sign-in"</div>
                <SignIn />
            </div>
            <div class="edit-section">
                <template x-if="jira">
                    <Seg label="store the token in" model="storage" options=storages disabled="busy" />
                </template>
                <template x-if="!jira">
                    <Seg label="store the API key in" model="storage" options=storages disabled="busy" />
                </template>
                <p class="form-warning" x-cloak x-show="storage === 'plaintext'">
                    "saved in plain text in the database."
                </p>
            </div>
            <ConnectionSettings />
            <p class="field-error" x-cloak x-show="saveError" x-text="saveError"></p>
            <div class="connection-footer" x-bind:class="{ dirty: dirty > 0 }">
                <span
                    class="connection-status"
                    x-bind:class="{ success: saved !== null && dirty === 0 }"
                    x-text="status"
                ></span>
                <Button label="discard" disabled="dirty === 0" click="busy || discard()" />
                <Button
                    label="save"
                    text="signInChanged ? 'save and test' : 'save'"
                    primary=true
                    disabled="dirty === 0 || invalid"
                    click="busy || loading || save()"
                />
            </div>
        </div>
    }
    .into_any()
}

/// The host, email and token of a connection.
#[component]
fn SignIn() -> impl IntoView {
    view! {
        <div class="edit-grid" x-bind:class="{ wide: kind === 'jira-cloud' }">
            <template x-if="jira">
                <Field label="Jira base url" error="hostError">
                    <Input model="host" placeholder="https://you.atlassian.net" />
                </Field>
            </template>
            <template x-if="!jira">
                <Field label="workspace url" error="hostError">
                    <Input model="host" placeholder="https://linear.app/your-workspace" />
                </Field>
            </template>
            <template x-if="kind === 'jira-cloud'">
                <Field label="email" error="identityError">
                    <Input model="identity" placeholder="joe@acme.example" />
                </Field>
            </template>
            <template x-if="kind === 'jira-cloud'">
                <Field label="API token">
                    <SecretInput model="token" placeholder="•••••••• · token saved" />
                </Field>
            </template>
            <template x-if="kind === 'jira-dc'">
                <Field label="personal access token">
                    <SecretInput model="token" placeholder="•••••••• · token saved" />
                </Field>
            </template>
            <template x-if="!jira">
                <Field label="personal API key">
                    <SecretInput model="token" placeholder="•••••••• · API key saved" />
                </Field>
            </template>
        </div>
    }
    .into_any()
}

#[component]
fn AddConnection(storages: &'static [(&'static str, &'static str)]) -> impl IntoView {
    let (storage, _) = storages[0];
    view! {
        <Overlay
            show="adding"
            data=format!("connectionForm({{ requireTest: false, storage: '{storage}' }})")
            close="adding = false"
            wide=true
        >
            <form x-on:submit.prevent="canSave && save()">
                <Modal
                    title="add connection"
                    title_text="`add connection to ${viewing}`"
                    sub="tokens and keys go to your OS keyring unless you choose plain text."
                    close="busy || (adding = false)"
                    footer=view! {
                        <ConnectionTest />
                        <Button label="cancel" click="busy || (adding = false)" />
                        <Button
                            label="save connection"
                            primary=true
                            submit=true
                            disabled="!canSave"
                        />
                    }
                >
                    <ConnectionFields storages />
                </Modal>
            </form>
        </Overlay>
    }
    .into_any()
}

#[component]
fn RemoveConnection() -> impl IntoView {
    view! {
        <Overlay
            show="removing !== null"
            data="removeConnection(removing)"
            close="removing = null"
        >
            <form x-on:submit.prevent="busy || submit()">
                <Modal
                    title="remove connection?"
                    title_text="`remove ${name}?`"
                    sub="its token is removed from this machine."
                    close="busy || (removing = null)"
                    footer=view! {
                        <Button label="cancel" click="busy || (removing = null)" />
                        <Button
                            label="remove connection"
                            primary=true
                            danger=true
                            submit=true
                        />
                    }
                >
                    <Toggle
                        label="also delete its tickets"
                        sub="with their slots. otherwise the tickets stay without a connection."
                        model="withTickets"
                    />
                    <p class="field-error" x-cloak x-show="error" x-text="error"></p>
                </Modal>
            </form>
        </Overlay>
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
            <form x-on:submit.prevent="busy || submit()">
                <Modal
                    title="new profile"
                    sub="a separate set of slots, connections and settings."
                    close="busy || (creating = false)"
                    footer=view! {
                        <Button label="cancel" click="busy || (creating = false)" />
                        <Button
                            label="create profile"
                            primary=true
                            submit=true
                            disabled="!valid"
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
            <form x-on:submit.prevent="busy || submit()">
                <Modal
                    title="delete profile?"
                    title_text="`delete ${name}?`"
                    sub="this can't be undone."
                    close="busy || (deleting = false)"
                    footer=view! {
                        <Button label="cancel" click="busy || (deleting = false)" />
                        <Button
                            label="delete profile"
                            primary=true
                            danger=true
                            submit=true
                            disabled="!confirmed"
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
