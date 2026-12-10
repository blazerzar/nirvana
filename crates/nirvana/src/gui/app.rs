use std::sync::Arc;
use std::time::Duration;

use iced::advanced::widget::operation::focusable;
use iced::advanced::widget::{self};
use iced::{Element, Event, Subscription, Task, event, system, window};
use nirvana_core::{DesktopSettings, Nirvana, NirvanaError};
use tracing::{error, info};

use super::components::LogicalScroll;
use super::failure::{Failure, chain};
use super::idle::{self, Period};
#[cfg(target_os = "macos")]
use super::reopen;
use super::shortcuts::Shortcut;
use super::state::profile::{self, ProfileState};
use super::state::settings::IdleAfter;
use super::state::toast::{self, Kind};
use super::state::{
    appearance, idle_dialog, info, listing, overview, publish, settings, start, tracking,
};
use super::windows::{Window, Windows};
use super::{changes, shortcuts, views};
use crate::web;

const RESTORE_CHECK_INTERVAL: Duration = Duration::from_millis(50);
const RESTORE_CHECKS: u8 = 20;

pub(super) struct Gui {
    nirvana: Option<Result<Arc<Nirvana>, Failure>>,
    windows: Windows,
    /// The main window is shown once its first data is loaded.
    main_shown: bool,
    /// On macOS the main window is hidden instead of closed, and shown again
    /// from the Dock.
    main_hidden: bool,
    appearance: appearance::State,
    idle_dialog: Option<idle_dialog::Dialog>,
    info: info::State,
    listing: listing::State,
    overview: overview::State,
    profile: Option<ProfileState>,
    publish: publish::State,
    settings: settings::State,
    start: start::State,
    toast: toast::State,
    tracking: tracking::State,
    screen: Screen,
    modal: Option<Modal>,
    command_held: bool,
    scale_factor: f32,
}

/// The screen shown between the header and the bottom bar of the main
/// window.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Screen {
    #[default]
    Main,
    Settings,
    Overview,
}

/// The modal shown over the main window.
#[derive(Clone, Copy)]
pub(super) enum Modal {
    Publish,
    Idle,
}

/// `Nirvana` with the config values the GUI needs before its first frame.
#[derive(Clone)]
pub(super) struct Loaded {
    nirvana: Arc<Nirvana>,
    settings: Option<DesktopSettings>,
}

#[derive(Clone)]
pub(super) enum Message {
    /// `None` when another GUI is already running.
    Loaded(Result<Option<Loaded>, Arc<NirvanaError>>),
    CloseRequested(window::Id),
    Closed(window::Id),
    Opened(window::Id),
    Rescaled(window::Id, f32),
    Appearance(appearance::Message),
    Info(info::Message),
    Listing(listing::Message),
    Overview(overview::Message),
    Profile(profile::Message),
    Publish(publish::Message),
    Settings(settings::Message),
    /// The user is back after being idle while tracking.
    Idle(Period),
    IdleDialog(idle_dialog::Message),
    /// Shows the screen, or the main screen when it is already shown.
    ToggleScreen(Screen),
    OpenModal(Modal),
    CloseModal,
    Shortcut(window::Id, Shortcut),
    /// ⌘ or Ctrl was pressed or released.
    CommandHeld(bool),
    Start(start::Message),
    Toast(toast::Message),
    Tracking(tracking::Message),
    /// The config or the database changed, here or in another process.
    Changed,
    /// Another GUI started and asked this one to show itself.
    Show,
    /// The desktop settings read again after a change.
    SettingsReloaded(DesktopSettings),
    Failed(window::Id, Failure),
}

impl Gui {
    pub(super) fn new() -> (Self, Task<Message>) {
        let gui = Self {
            nirvana: None,
            windows: Windows::default(),
            main_shown: false,
            main_hidden: false,
            appearance: appearance::State::default(),
            idle_dialog: None,
            info: info::State::default(),
            listing: listing::State::default(),
            overview: overview::State::default(),
            profile: None,
            publish: publish::State::default(),
            settings: settings::State::default(),
            start: start::State::default(),
            toast: toast::State::default(),
            tracking: tracking::State::default(),
            screen: Screen::default(),
            modal: None,
            command_held: false,
            scale_factor: 1.0,
        };
        let load = Task::perform(async { load().await.map_err(Arc::new) }, Message::Loaded);
        let boot = appearance::system_mode()
            .map(Message::Appearance)
            .chain(load);
        (gui, boot)
    }

    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Loaded(Ok(None)) => {
                info!("another GUI is already running, showing it instead");
                return iced::exit();
            }
            Message::Loaded(Ok(Some(Loaded { nirvana, settings }))) => {
                self.appearance.set_theme(
                    settings
                        .as_ref()
                        .map(|settings| settings.theme)
                        .unwrap_or_default(),
                );
                let server = self
                    .settings
                    .load(&nirvana, settings)
                    .map(Message::Settings);
                self.nirvana = Some(Ok(nirvana.clone()));
                return Task::batch([server, profile::load(nirvana).map(Message::Profile)]);
            }
            Message::Loaded(Err(e)) => {
                error!("{}", chain(e.as_ref()));
                let failure = Failure::startup(&e);
                self.nirvana = Some(Err(failure.clone()));
                return self.show_error_in_main(failure);
            }
            Message::CloseRequested(id) if self.windows.main() == Some(id) => {
                if cfg!(target_os = "macos") && matches!(self.nirvana, Some(Ok(_))) {
                    self.main_hidden = true;
                    return window::set_mode(id, window::Mode::Hidden);
                }
                return window::close(id);
            }
            Message::CloseRequested(_) => {}
            Message::Closed(id) => {
                self.toast.close(id);
                if let Some(Window::Main) = self.windows.remove(id) {
                    return iced::exit();
                }
            }
            Message::Opened(id) => {
                let rescale =
                    window::scale_factor(id).map(move |factor| Message::Rescaled(id, factor));
                if self.windows.main() != Some(id) {
                    return rescale;
                }
                #[cfg(target_os = "macos")]
                let rescale = window::run(id, |_| reopen::register())
                    .discard()
                    .chain(rescale);
                return Task::batch([rescale, log_started()]);
            }
            Message::Rescaled(id, factor) => {
                if self.windows.main() == Some(id) {
                    self.scale_factor = factor;
                }
            }
            Message::Appearance(message) => self.appearance.update(message),
            Message::Info(info::Message::Failed(failure, window)) => {
                return self.show_error(window, failure);
            }
            Message::Info(message) => {
                return self
                    .info
                    .update(message, self.nirvana.as_ref(), &mut self.windows)
                    .map(Message::Info);
            }
            Message::Profile(profile::Message::Failed(e)) => {
                error!("{}", chain(e.as_ref()));
                return self.show_error_in_main(Failure::profile(&e));
            }
            Message::Profile(message) => {
                let loaded = matches!(
                    message,
                    profile::Message::Loaded(..) | profile::Message::Refreshed(_)
                );
                let open = if matches!(message, profile::Message::Missing) {
                    self.reveal_main()
                } else {
                    self.open_main()
                }
                .discard();
                profile::update(&mut self.profile, message);
                let tracking = if loaded {
                    self.update(Message::Tracking(tracking::Message::Load))
                } else {
                    Task::none()
                };
                return Task::batch([open, tracking]);
            }
            Message::Settings(settings::Message::Failed(failure)) => {
                return self.show_error_in_main(failure);
            }
            Message::Settings(message) => {
                let theme = self.settings.theme();
                let task = self
                    .settings
                    .update(message, self.nirvana.as_ref())
                    .map(Message::Settings);
                if let Some(changed) = self.settings.theme().filter(|&new| Some(new) != theme) {
                    self.appearance.set_theme(changed);
                }
                return task;
            }
            Message::ToggleScreen(screen) if self.can_show(screen) => {
                let shown = if self.screen == screen {
                    Screen::Main
                } else {
                    screen
                };
                self.show(shown);
                if shown == Screen::Overview {
                    return self.update(Message::Overview(overview::Message::Load));
                }
            }
            Message::ToggleScreen(_) => {}
            Message::OpenModal(modal) => {
                self.modal = Some(modal);
                let load = match modal {
                    Modal::Publish => {
                        let slots = self.listing.publishable().to_vec();
                        self.update(Message::Publish(publish::Message::Open(slots)))
                    }
                    Modal::Idle => Task::none(),
                };
                return Task::batch([widget::operate(focusable::unfocus()), load]);
            }
            Message::CloseModal => match self.modal {
                Some(Modal::Publish) => {
                    return self.update(Message::Publish(publish::Message::Close));
                }
                Some(Modal::Idle) => {
                    return self.update(Message::IdleDialog(idle_dialog::Message::Keep));
                }
                None => {}
            },
            Message::Idle(period) => {
                let Some(running) = self.tracking.running() else {
                    return Task::none();
                };
                if self.modal.is_some() {
                    return Task::none();
                }
                let Period { from, to } = period;
                info!(
                    from,
                    to, "showing the idle dialog for the detected idle period"
                );
                self.idle_dialog = Some(idle_dialog::Dialog::new(period, running));
                let open = self.update(Message::OpenModal(Modal::Idle));
                return Task::batch([open, self.show_main()]);
            }
            Message::IdleDialog(idle_dialog::Message::Saved(Ok(text))) => {
                self.idle_dialog = None;
                self.modal = None;
                return self.update(Message::Tracking(tracking::Message::Changed(Ok(text))));
            }
            Message::IdleDialog(idle_dialog::Message::Saved(Err(failure))) => {
                if let Some(dialog) = self.idle_dialog.as_mut() {
                    dialog.failed();
                }
                return self.update(Message::Tracking(tracking::Message::Changed(Err(failure))));
            }
            Message::IdleDialog(message) => {
                if let Some(dialog) = self.idle_dialog.as_mut() {
                    return dialog
                        .update(message, self.nirvana.as_ref())
                        .map(Message::IdleDialog);
                }
            }
            Message::Publish(publish::Message::Closed(summary)) => {
                self.modal = None;
                if let Some(summary) = summary
                    && let Some(window) = self.windows.main()
                {
                    let (kind, text, detail) = summary.toast();
                    return self
                        .toast
                        .update(toast::Message::Show {
                            window,
                            kind,
                            text,
                            detail,
                        })
                        .map(Message::Toast);
                }
            }
            Message::Publish(publish::Message::Failed(failure)) => {
                return self.show_error_in_main(failure);
            }
            Message::Publish(message) => {
                let published = matches!(message, publish::Message::Published(Ok(_)));
                let update = self
                    .publish
                    .update(message, self.nirvana.as_ref())
                    .map(Message::Publish);
                if !published {
                    return update;
                }
                let reload = self.update(Message::Tracking(tracking::Message::Load));
                return Task::batch([update, reload]);
            }
            Message::Listing(listing::Message::Failed(failure)) => {
                return self.show_error_in_main(failure);
            }
            Message::Listing(message) => {
                let today = matches!(message, listing::Message::TodayLoaded(_));
                let update = self
                    .listing
                    .update(message, self.nirvana.as_ref())
                    .map(Message::Listing);
                if !today {
                    return update;
                }
                return Task::batch([update, self.reveal_main().discard()]);
            }
            Message::Overview(overview::Message::Failed(failure)) => {
                return self.show_error_in_main(failure);
            }
            Message::Overview(message) => {
                return self
                    .overview
                    .update(message, self.nirvana.as_ref())
                    .map(Message::Overview);
            }
            Message::Shortcut(window, shortcut) => {
                if self.windows.main() != Some(window) {
                    return Task::none();
                }
                if let Some(modal) = self.modal {
                    return match (modal, shortcut) {
                        (_, Shortcut::Escape) => self.update(Message::CloseModal),
                        (Modal::Publish, Shortcut::Return) => {
                            self.update(Message::Publish(publish::Message::Publish))
                        }
                        (Modal::Idle, Shortcut::Return) => {
                            self.update(Message::IdleDialog(idle_dialog::Message::Save))
                        }
                        _ => Task::none(),
                    };
                }
                let main_shown = self.screen == Screen::Main && !self.start.is_open();
                match shortcut {
                    Shortcut::Escape if self.screen != Screen::Main => self.show(Screen::Main),
                    Shortcut::Escape => return self.update(Message::Start(start::Message::Cancel)),
                    Shortcut::OpenWeb => {
                        return self
                            .update(Message::Settings(settings::Message::OpenWeb(web::HOME)));
                    }
                    Shortcut::Return if main_shown && self.is_in_setup() => {
                        return self
                            .update(Message::Settings(settings::Message::OpenWeb(web::SETUP)));
                    }
                    Shortcut::ToggleScreen(screen) => {
                        return self.update(Message::ToggleScreen(screen));
                    }
                    Shortcut::Start(message) if main_shown && self.can_start() => {
                        return self.update(Message::Start(message));
                    }
                    Shortcut::Tracking(message) if main_shown => {
                        return self.update(Message::Tracking(message));
                    }
                    Shortcut::Publish if main_shown && self.can_publish() => {
                        return self.update(Message::OpenModal(Modal::Publish));
                    }
                    Shortcut::Recent(index) if main_shown && self.can_start() => {
                        if let Some(&recent) = self.tracking.recent().get(index) {
                            let start = tracking::Message::Start(recent.clone());
                            return self.update(Message::Tracking(start));
                        }
                    }
                    Shortcut::Return
                    | Shortcut::Start(_)
                    | Shortcut::Tracking(_)
                    | Shortcut::Publish
                    | Shortcut::Recent(_) => {}
                }
            }
            Message::CommandHeld(held) => self.command_held = held,
            Message::Start(start::Message::Succeeded) => {
                return self.update(Message::Tracking(tracking::Message::Load));
            }
            Message::Start(start::Message::Failed(failure)) => {
                return self.show_error_in_main(failure);
            }
            Message::Start(message) => {
                return self
                    .start
                    .update(message, self.nirvana.as_ref())
                    .map(Message::Start);
            }
            Message::Toast(message) => return self.toast.update(message).map(Message::Toast),
            Message::Tracking(tracking::Message::Succeeded(text)) => {
                if let Some(window) = self.windows.main() {
                    return self
                        .toast
                        .update(toast::Message::Show {
                            window,
                            kind: Kind::Success,
                            text,
                            detail: None,
                        })
                        .map(Message::Toast);
                }
            }
            Message::Tracking(tracking::Message::Failed(failure)) => {
                return self.show_error_in_main(failure);
            }
            Message::Tracking(message) => {
                let loaded = matches!(message, tracking::Message::Loaded(_));
                let update = self
                    .tracking
                    .update(message, self.nirvana.as_ref())
                    .map(Message::Tracking);
                if !loaded {
                    return update;
                }
                let listing = self.update(Message::Listing(listing::Message::Load));
                let overview = if self.screen == Screen::Overview {
                    self.update(Message::Overview(overview::Message::Load))
                } else {
                    Task::none()
                };
                return Task::batch([update, listing, overview]);
            }
            Message::Changed => {
                let Some(Ok(nirvana)) = &self.nirvana else {
                    return Task::none();
                };
                let profile = profile::reload(nirvana.clone(), self.profile.as_ref());
                let settings = reload_settings(nirvana.clone());
                return Task::batch([profile.map(Message::Profile), settings]);
            }
            Message::Show => return self.show_main(),
            Message::SettingsReloaded(settings) => {
                if self.settings.is_available()
                    && let Some(theme) = self.settings.reload(settings)
                {
                    self.appearance.set_theme(theme);
                }
            }
            Message::Failed(window, failure) => return self.show_error(window, failure),
        }
        Task::none()
    }

    fn show(&mut self, screen: Screen) {
        self.screen = screen;
        self.settings.close_idle_after();
        self.settings.reset_port_input();
    }

    fn can_show(&self, screen: Screen) -> bool {
        match screen {
            Screen::Main => true,
            Screen::Settings => self.settings.is_available(),
            Screen::Overview => self.is_set_up(),
        }
    }

    /// Returns whether a profile is set up, which the overview needs.
    fn is_set_up(&self) -> bool {
        self.profile
            .as_ref()
            .is_some_and(|profile| profile.setup_step().is_none())
    }

    /// Returns whether a profile is set up or at the start tracking step.
    fn can_start(&self) -> bool {
        self.profile
            .as_ref()
            .is_some_and(|profile| matches!(profile.setup_step(), None | Some(3)))
    }

    /// Returns whether a profile is set up and has slots to publish.
    fn can_publish(&self) -> bool {
        self.is_set_up() && !self.listing.publishable().is_empty()
    }

    /// Returns whether the setup steps are shown.
    fn is_in_setup(&self) -> bool {
        self.profile
            .as_ref()
            .and_then(ProfileState::setup_step)
            .is_some()
    }

    fn show_error(&mut self, window: window::Id, failure: Failure) -> Task<Message> {
        self.toast
            .update(toast::Message::Show {
                window,
                kind: Kind::Error,
                text: failure.text.to_owned(),
                detail: failure.detail,
            })
            .map(Message::Toast)
    }

    fn show_error_in_main(&mut self, failure: Failure) -> Task<Message> {
        self.reveal_main()
            .map(move |window| Message::Failed(window, failure.clone()))
    }

    /// Opens the main window, or shows, restores and focuses it.
    fn show_main(&mut self) -> Task<Message> {
        let open = self.reveal_main();
        let open = if std::mem::take(&mut self.main_hidden) {
            open.then(windowed)
        } else {
            open
        };
        open.then(|window| {
            window::minimize(window, false).chain(focus_restored(window, RESTORE_CHECKS))
        })
    }

    /// Opens the main window hidden, so its first frames are drawn while
    /// its data loads.
    fn open_main(&mut self) -> Task<window::Id> {
        match self.windows.main() {
            Some(id) => Task::done(id),
            None => self
                .windows
                .open(Window::Main, views::MAIN_WINDOW_SIZE, false),
        }
    }

    /// Opens the main window and shows it the first time.
    fn reveal_main(&mut self) -> Task<window::Id> {
        let open = self.open_main();
        if std::mem::replace(&mut self.main_shown, true) {
            return open;
        }
        open.then(windowed)
    }

    pub(super) fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            appearance::subscription().map(Message::Appearance),
            shortcuts::listen(),
            window::close_requests().map(Message::CloseRequested),
            window::close_events().map(Message::Closed),
            window::open_events().map(Message::Opened),
            event::listen_with(rescaled),
            self.tracking.subscription().map(Message::Tracking),
            self.idle_subscription(),
            self.changes_subscription(),
            self.show_subscription(),
            #[cfg(target_os = "macos")]
            reopen::subscription().map(|()| Message::Show),
        ])
    }

    fn changes_subscription(&self) -> Subscription<Message> {
        match &self.nirvana {
            Some(Ok(nirvana)) => changes::subscription(nirvana).map(|()| Message::Changed),
            _ => Subscription::none(),
        }
    }

    fn show_subscription(&self) -> Subscription<Message> {
        match &self.nirvana {
            Some(Ok(nirvana)) => changes::show_requests(nirvana).map(|()| Message::Show),
            _ => Subscription::none(),
        }
    }

    /// Detects idle time while tracking, when it is enabled.
    fn idle_subscription(&self) -> Subscription<Message> {
        match self.settings.idle() {
            Some(config) if config.enabled && self.tracking.is_tracking() => {
                idle::subscription(config).map(Message::Idle)
            }
            _ => Subscription::none(),
        }
    }

    pub(super) fn view(&self, window: window::Id) -> Element<'_, Message> {
        let toast = self.toast.current(window);
        match self.windows.get(window) {
            Some(Window::Info(info)) => views::info(info, toast),
            _ => {
                let header = views::header(self.profile.as_ref(), self.screen, &self.settings);
                let screen = match (
                    self.screen,
                    self.settings.theme().zip(self.settings.idle()),
                    self.profile.as_ref(),
                ) {
                    (Screen::Settings, Some((theme, idle)), _) => (
                        views::settings_view(theme, idle, &self.settings),
                        views::settings_bar(self.settings.is_web_available()),
                    ),
                    (Screen::Overview, _, Some(ProfileState::Active(profile))) => {
                        let elapsed = self.tracking.elapsed();
                        let stats = self.overview.stats(elapsed);
                        let week = self.overview.week(elapsed);
                        (
                            views::overview_view(&profile.name, stats, week),
                            views::overview_bar(self.settings.is_web_available()),
                        )
                    }
                    _ => views::main_screen(
                        self.profile.as_ref(),
                        &self.tracking,
                        &self.start,
                        &self.listing,
                        self.appearance.tokens(),
                        self.command_held,
                        self.settings.is_web_available(),
                    ),
                };
                let modal = self.modal.and_then(|modal| match modal {
                    Modal::Publish => Some(views::publish_modal(
                        &self.publish,
                        self.tracking.running(),
                        self.listing.today(),
                    )),
                    Modal::Idle => self.idle_dialog.as_ref().map(|dialog| {
                        views::idle_modal(
                            dialog,
                            self.tracking.recent(),
                            self.settings.idle().map(IdleAfter::of),
                            toast,
                            self.appearance.tokens(),
                        )
                    }),
                });
                let toast = toast.filter(|_| !matches!(self.modal, Some(Modal::Idle)));
                LogicalScroll::new(views::main(header, screen, modal, toast), self.scale_factor)
                    .into()
            }
        }
    }

    pub(super) fn theme(&self, _window: window::Id) -> Option<iced::Theme> {
        self.appearance.theme()
    }
}

fn rescaled(event: Event, _: event::Status, id: window::Id) -> Option<Message> {
    match event {
        Event::Window(window::Event::Rescaled(factor)) => Some(Message::Rescaled(id, factor)),
        _ => None,
    }
}

/// Logs the start of the GUI with the renderer in use, which is known once a
/// window is open.
fn log_started() -> Task<Message> {
    system::information().then(|system| {
        info!(
            renderer = %system.graphics_backend,
            adapter = %system.graphics_adapter,
            "GUI started"
        );
        Task::none()
    })
}

fn windowed(id: window::Id) -> Task<window::Id> {
    window::set_mode(id, window::Mode::Windowed).chain(Task::done(id))
}

/// Focuses the window once it is no longer minimized, since restoring a
/// window can finish after the restore was requested.
fn focus_restored(window: window::Id, checks_left: u8) -> Task<Message> {
    window::is_minimized(window).then(move |minimized| match minimized {
        Some(true) if checks_left > 0 => Task::future(tokio::time::sleep(RESTORE_CHECK_INTERVAL))
            .then(move |()| focus_restored(window, checks_left - 1)),
        _ => window::gain_focus(window),
    })
}

async fn load() -> Result<Option<Loaded>, NirvanaError> {
    let Some(nirvana) = Nirvana::listening().await? else {
        return Ok(None);
    };
    Ok(Some(Loaded {
        settings: nirvana.desktop_settings().await.ok(),
        nirvana,
    }))
}

/// Reads the desktop settings again. A config that is unavailable keeps the
/// shown settings.
fn reload_settings(nirvana: Arc<Nirvana>) -> Task<Message> {
    Task::future(async move { nirvana.desktop_settings().await.ok() })
        .and_then(|settings| Task::done(Message::SettingsReloaded(settings)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gui_with_main(nirvana: Result<Arc<Nirvana>, Failure>) -> (Gui, window::Id) {
        let (mut gui, _) = Gui::new();
        gui.nirvana = Some(nirvana);
        let _ = gui.reveal_main();
        let main = gui.windows.main().expect("the main window is open");
        (gui, main)
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn closed_main_window_stays_hidden_until_shown() {
        let dir = tempfile::tempdir().unwrap();
        let nirvana = Nirvana::open_in(dir.path()).await.unwrap();
        let (mut gui, main) = gui_with_main(Ok(Arc::new(nirvana)));

        let _ = gui.update(Message::CloseRequested(main));
        assert!(gui.main_hidden);
        assert_eq!(gui.windows.main(), Some(main));

        let _ = gui.update(Message::Profile(profile::Message::Missing));
        assert!(gui.main_hidden);
        assert_eq!(gui.windows.main(), Some(main));

        let _ = gui.update(Message::Show);
        assert!(!gui.main_hidden);
        assert_eq!(gui.windows.main(), Some(main));
    }

    #[test]
    fn main_window_closes_after_a_startup_failure() {
        let (mut gui, main) = gui_with_main(Err(Failure::new("failed", None)));

        let _ = gui.update(Message::CloseRequested(main));
        assert!(!gui.main_hidden);
    }
}
