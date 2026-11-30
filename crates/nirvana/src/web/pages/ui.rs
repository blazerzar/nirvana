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

/// The title of a page with its description and the page's actions. The
/// optional `sub_text` expression replaces the description.
#[component]
pub(super) fn PageHead(
    title: &'static str,
    sub: &'static str,
    #[prop(optional)] sub_text: Option<&'static str>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    view! {
        <div class="page-head">
            <div class="page-heading">
                <h1 class="page-title">{title}</h1>
                <p class="page-sub" x-text=sub_text>
                    {sub}
                </p>
            </div>
            {children.map(|children| children())}
        </div>
    }
}

/// Renders its children only while the page has the web key.
#[component]
pub(super) fn Keyed(children: Children) -> impl IntoView {
    view! {
        <div class="keyed" x-data>
            <template x-if="!$store.auth.missing">
                <div class="keyed">{children()}</div>
            </template>
        </div>
    }
}

/// A scrim over the page with its children in the middle, shown while the
/// `show` expression is true, with the `data` component around them.
/// Clicking the scrim or pressing Escape runs the `close` expression, unless
/// the component is `busy`. A `wide` overlay has a wider modal. The children
/// are created again each time it opens.
#[component]
pub(super) fn Overlay(
    show: &'static str,
    #[prop(into)] data: String,
    close: &'static str,
    #[prop(optional)] wide: bool,
    children: Children,
) -> impl IntoView {
    let close = format!("busy || ({close})");
    view! {
        <template x-if=show>
            <div
                class="overlay"
                class:wide=wide
                x-data=data
                x-on:click.self=close.clone()
                x-on:keydown.escape.window=close
            >
                {children()}
            </div>
        </template>
    }
}

/// A card with a title, a subtitle, a body and a footer of actions, or a
/// full height panel on the right with `drawer`. The optional `title_text`
/// and `sub_text` expressions replace the title and the subtitle. With
/// `close`, a × button in the head runs that expression.
#[component]
pub(super) fn Modal(
    title: &'static str,
    sub: &'static str,
    footer: impl IntoView + 'static,
    #[prop(optional)] title_text: Option<&'static str>,
    #[prop(optional)] sub_text: Option<&'static str>,
    #[prop(optional)] close: Option<&'static str>,
    #[prop(optional)] drawer: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="modal" class:drawer=drawer>
            <div class="modal-head">
                <div class="modal-heading">
                    <div class="modal-title" x-text=title_text>
                        {title}
                    </div>
                    <div class="modal-sub" x-text=sub_text>
                        {sub}
                    </div>
                </div>
                {close.map(|close| {
                    view! {
                        <button class="modal-close" type="button" aria-label="close"
                            x-on:click=close
                        >
                            "×"
                        </button>
                    }
                })}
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

/// A text input bound to the `model` expression, focused when it is shown
/// with `autofocus`, showing its value in capitals with `uppercase`, that
/// runs the optional `input` expression when it is typed in.
#[component]
pub(super) fn Input(
    model: &'static str,
    placeholder: &'static str,
    #[prop(optional)] autofocus: bool,
    #[prop(optional)] uppercase: bool,
    #[prop(optional)] input: Option<&'static str>,
) -> impl IntoView {
    view! {
        <input
            class="input"
            class:uppercase=uppercase
            type="text"
            x-model=model
            x-on:input=input
            placeholder=placeholder
            x-init=autofocus.then_some("$nextTick(() => $el.focus())")
        />
    }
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
/// value of the picked option, disabled while the optional `disabled`
/// expression is true.
#[component]
pub(super) fn Seg(
    label: &'static str,
    model: &'static str,
    options: &'static [(&'static str, &'static str)],
    #[prop(optional)] disabled: Option<&'static str>,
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
                                x-bind:disabled=disabled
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
/// expression, disabled while the `disabled` expression is true. While the
/// `busy` expression is true, the switch ignores clicks.
#[component]
pub(super) fn Toggle(
    label: &'static str,
    sub: &'static str,
    model: &'static str,
    #[prop(optional)] disabled: Option<&'static str>,
    #[prop(optional)] busy: Option<&'static str>,
) -> impl IntoView {
    view! {
        <label class="toggle-row">
            <span class="toggle-text">
                <span class="toggle-label">{label}</span>
                <span class="toggle-sub">{sub}</span>
            </span>
            <input
                class="toggle"
                type="checkbox"
                x-model=model
                x-bind:disabled=disabled
                x-on:click=busy.map(|busy| format!("{busy} && $event.preventDefault()"))
            />
        </label>
    }
}

/// A button, primary or for a destructive action, labelled by the optional
/// `text` expression, disabled while the `disabled` expression is true, that runs the
/// `click` expression.
#[component]
pub(super) fn Button(
    label: &'static str,
    #[prop(optional)] primary: bool,
    #[prop(optional)] danger: bool,
    #[prop(optional)] submit: bool,
    #[prop(optional)] disabled: Option<&'static str>,
    #[prop(optional)] click: Option<&'static str>,
    #[prop(optional)] text: Option<&'static str>,
) -> impl IntoView {
    view! {
        <button
            class="button"
            class:primary=primary
            class:danger=danger
            type=if submit { "submit" } else { "button" }
            x-bind:disabled=disabled
            x-on:click=click
            x-text=text
        >
            {label}
        </button>
    }
}
