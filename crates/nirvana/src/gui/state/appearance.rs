use iced::theme::Mode;
use iced::{Subscription, Task, system};
use nirvana_core::Theme;

use crate::gui::design_system::{Tokens, tokens};

#[derive(Default)]
pub(in crate::gui) struct State {
    theme: Theme,
    system_mode: Mode,
}

#[derive(Clone, Copy)]
pub(in crate::gui) enum Message {
    SystemThemeChanged(Mode),
    Toggle,
}

impl State {
    pub(in crate::gui) fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    pub(in crate::gui) fn update(&mut self, message: Message) {
        match message {
            Message::SystemThemeChanged(mode) => self.system_mode = mode,
            Message::Toggle => {
                self.theme = if self.is_dark() {
                    Theme::Light
                } else {
                    Theme::Dark
                };
            }
        }
    }

    /// On Windows iced keeps the previous mode after switching to `None`, so
    /// the system mode is passed to it explicitly there.
    pub(in crate::gui) fn theme(&self) -> Option<iced::Theme> {
        match self.theme {
            Theme::System if !cfg!(windows) => None,
            _ => Some(self.resolved()),
        }
    }

    pub(in crate::gui) fn tokens(&self) -> &'static Tokens {
        tokens(&self.resolved())
    }

    fn resolved(&self) -> iced::Theme {
        if self.is_dark() {
            iced::Theme::Dark
        } else {
            iced::Theme::Light
        }
    }

    fn is_dark(&self) -> bool {
        match self.theme {
            Theme::System => self.system_mode == Mode::Dark,
            Theme::Light => false,
            Theme::Dark => true,
        }
    }
}

pub(in crate::gui) fn system_mode() -> Task<Message> {
    system::theme().map(Message::SystemThemeChanged)
}

pub(in crate::gui) fn subscription() -> Subscription<Message> {
    system::theme_changes().map(Message::SystemThemeChanged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn system_theme_follows_system_mode_on_windows() {
        let mut state = State::default();
        state.set_theme(Theme::Dark);
        state.update(Message::SystemThemeChanged(Mode::Light));
        assert_eq!(state.theme(), Some(iced::Theme::Dark));

        state.set_theme(Theme::System);
        assert_eq!(state.theme(), Some(iced::Theme::Light));

        state.update(Message::SystemThemeChanged(Mode::Dark));
        assert_eq!(state.theme(), Some(iced::Theme::Dark));
    }

    #[cfg(not(windows))]
    #[test]
    fn system_theme_is_left_to_iced() {
        let mut state = State::default();
        state.set_theme(Theme::System);
        assert_eq!(state.theme(), None);
    }
}
