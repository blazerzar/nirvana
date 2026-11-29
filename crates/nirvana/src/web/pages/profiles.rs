use leptos::prelude::*;

use crate::web::pages::ui::{Button, PageHead};

/// The profiles and the detail of the viewed one.
#[component]
pub(super) fn Profiles() -> impl IntoView {
    view! {
        <div x-data="profiles">
            <PageHead
                title="Profiles"
                sub="each profile keeps its own slots, connections and settings."
            />
            <p class="page-error" x-cloak x-show="error && !$store.auth.missing" x-text="error"></p>
            <div class="profiles" x-cloak x-show="profiles.length">
                <ProfileList />
                <ProfileDetail />
            </div>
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
                    x-bind:class="{ selected: profile.name === viewing }"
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
        </section>
    }
}
