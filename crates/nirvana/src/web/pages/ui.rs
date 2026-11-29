use leptos::prelude::*;

/// Asks to open the web with the key when the page has none.
#[component]
pub(super) fn KeyNotice() -> impl IntoView {
    view! {
        <p class="notice" x-data x-cloak x-show="$store.auth.missing">
            "Open nirvana web from the app or with nirvana serve."
        </p>
    }
}

/// A card with a title, a subtitle, a body and a footer of actions.
#[component]
pub(super) fn Modal(
    title: &'static str,
    sub: &'static str,
    footer: impl IntoView + 'static,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="modal">
            <div class="modal-head">
                <div class="modal-title">{title}</div>
                <div class="modal-sub">{sub}</div>
            </div>
            <div class="modal-body">{children()}</div>
            <div class="modal-footer">{footer}</div>
        </div>
    }
}

/// A labelled input with the message of the `error` expression under it.
#[component]
pub(super) fn Field(label: &'static str, error: &'static str, children: Children) -> impl IntoView {
    view! {
        <label class="field">
            <span class="field-label">{label}</span>
            {children()}
            <span class="field-error" x-cloak x-show=error x-text=error></span>
        </label>
    }
}

/// A text input bound to the `model` expression.
#[component]
pub(super) fn Input(model: &'static str, placeholder: &'static str) -> impl IntoView {
    view! { <input class="input" type="text" x-model=model placeholder=placeholder /> }
}

/// A button, disabled while the `disabled` expression is true.
#[component]
pub(super) fn Button(
    label: &'static str,
    #[prop(optional)] primary: bool,
    #[prop(optional)] submit: bool,
    #[prop(optional)] disabled: Option<&'static str>,
) -> impl IntoView {
    view! {
        <button
            class="button"
            class:primary=primary
            type=if submit { "submit" } else { "button" }
            x-bind:disabled=disabled
        >
            {label}
        </button>
    }
}
