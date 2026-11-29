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

/// The title of a page with its description.
#[component]
pub(super) fn PageHead(title: &'static str, sub: &'static str) -> impl IntoView {
    view! {
        <div class="page-head">
            <h1 class="page-title">{title}</h1>
            <p class="page-sub">{sub}</p>
        </div>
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

/// A labelled input with the message of the optional `error` expression
/// under it.
#[component]
pub(super) fn Field(
    label: &'static str,
    #[prop(optional)] error: Option<&'static str>,
    children: Children,
) -> impl IntoView {
    view! {
        <label class="field">
            <span class="field-label">{label}</span>
            {children()}
            {error.map(|error| {
                view! { <span class="field-error" x-cloak x-show=error x-text=error></span> }
            })}
        </label>
    }
}

/// A text input bound to the `model` expression.
#[component]
pub(super) fn Input(model: &'static str, placeholder: &'static str) -> impl IntoView {
    view! { <input class="input" type="text" x-model=model placeholder=placeholder /> }
}

/// A masked text input bound to the `model` expression, with a button that
/// shows its value. It is not a password input, so browsers and password
/// managers do not fill it.
#[component]
pub(super) fn SecretInput(model: &'static str, placeholder: &'static str) -> impl IntoView {
    view! {
        <div class="secret" x-data="{ shown: false }">
            <input
                class="input masked"
                type="text"
                x-bind:class="{ masked: !shown }"
                x-model=model
                placeholder=placeholder
                autocomplete="off"
                spellcheck="false"
                data-1p-ignore=""
                data-lpignore="true"
                data-bwignore=""
            />
            <button
                class="secret-toggle"
                type="button"
                x-on:click="shown = !shown"
                x-text="shown ? 'hide' : 'show'"
            >
                "show"
            </button>
        </div>
    }
}

/// A labelled segmented control that sets the `model` expression to the
/// value of the picked option.
#[component]
pub(super) fn Seg(
    label: &'static str,
    model: &'static str,
    options: &'static [(&'static str, &'static str)],
) -> impl IntoView {
    view! {
        <div class="field">
            <span class="field-label">{label}</span>
            <div class="seg">
                {options
                    .iter()
                    .map(|(value, label)| {
                        view! {
                            <button
                                class="seg-option"
                                type="button"
                                x-bind:class=format!("{{ active: {model} === '{value}' }}")
                                x-on:click=format!("{model} = '{value}'")
                            >
                                {*label}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
        </div>
    }
}

/// A setting with a label, a description and a switch bound to the `model`
/// expression, disabled while the `disabled` expression is true.
#[component]
pub(super) fn Toggle(
    label: &'static str,
    sub: &'static str,
    model: &'static str,
    #[prop(optional)] disabled: Option<&'static str>,
) -> impl IntoView {
    view! {
        <label class="toggle-row">
            <span class="toggle-text">
                <span class="toggle-label">{label}</span>
                <span class="toggle-sub">{sub}</span>
            </span>
            <input class="toggle" type="checkbox" x-model=model x-bind:disabled=disabled />
        </label>
    }
}

/// A button, disabled while the `disabled` expression is true, that runs the
/// `click` expression.
#[component]
pub(super) fn Button(
    label: &'static str,
    #[prop(optional)] primary: bool,
    #[prop(optional)] submit: bool,
    #[prop(optional)] disabled: Option<&'static str>,
    #[prop(optional)] click: Option<&'static str>,
) -> impl IntoView {
    view! {
        <button
            class="button"
            class:primary=primary
            type=if submit { "submit" } else { "button" }
            x-bind:disabled=disabled
            x-on:click=click
        >
            {label}
        </button>
    }
}
