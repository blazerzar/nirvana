mod app;
mod changes;
mod components;
mod design_system;
mod failure;
mod idle;
#[cfg(target_os = "macos")]
mod reopen;
mod shortcuts;
mod state;
mod views;
mod windows;

use std::env;

use app::Gui;
use iced::{Pixels, Settings};
use nirvana_core::{Nirvana, Renderer};

const BACKEND_ENV_VAR: &str = "ICED_BACKEND";
const SOFTWARE_BACKEND: &str = "tiny-skia";

pub(crate) fn run() -> anyhow::Result<()> {
    select_renderer();
    iced::daemon(Gui::new, Gui::update, Gui::view)
        .subscription(Gui::subscription)
        .theme(Gui::theme)
        .title("Nirvana")
        .settings(Settings {
            fonts: vec![
                include_bytes!("../../assets/fonts/Inter/Bold.ttf").into(),
                include_bytes!("../../assets/fonts/JetBrainsMono/Regular.ttf").into(),
                include_bytes!("../../assets/fonts/JetBrainsMono/Medium.ttf").into(),
                include_bytes!("../../assets/fonts/JetBrainsMono/SemiBold.ttf").into(),
                include_bytes!("../../assets/fonts/JetBrainsMono/Bold.ttf").into(),
            ],
            default_font: design_system::font::MONO,
            default_text_size: Pixels(13.0),
            ..Settings::default()
        })
        .run()?;
    Ok(())
}

/// Applies `gui.renderer`, unless `ICED_BACKEND` is already set. Iced reads
/// the backend only from this variable.
fn select_renderer() {
    if Nirvana::renderer() == Renderer::Software && env::var_os(BACKEND_ENV_VAR).is_none() {
        // SAFETY: called on the main thread before any other thread is started.
        unsafe { env::set_var(BACKEND_ENV_VAR, SOFTWARE_BACKEND) };
    }
}
