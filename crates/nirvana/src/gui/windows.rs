use std::collections::BTreeMap;

use iced::{Size, Task, window};

use super::state::info::Info;
use super::views;

const ICON: &[u8] = include_bytes!("../../../../packaging/icons/nirvana.ico");
#[cfg(windows)]
const WINDOW_ICON_SIZE: u8 = 32;

fn icon() -> Option<window::Icon> {
    let image = icon_image()?.into_rgba8();
    let (width, height) = image.dimensions();
    window::icon::from_rgba(image.into_raw(), width, height).ok()
}

#[cfg(windows)]
fn icon_image() -> Option<image::DynamicImage> {
    let count = u16::from_le_bytes(ICON.get(4..6)?.try_into().ok()?);
    let entry = ICON
        .get(6..)?
        .as_chunks::<16>()
        .0
        .iter()
        .take(count.into())
        .find(|entry| entry[0] == WINDOW_ICON_SIZE)?;
    let size = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
    let offset = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
    image::load_from_memory(ICON.get(offset..offset + size)?).ok()
}

#[cfg(not(windows))]
fn icon_image() -> Option<image::DynamicImage> {
    image::load_from_memory_with_format(ICON, image::ImageFormat::Ico).ok()
}

pub(super) enum Window {
    Main,
    Info(Info),
}

#[derive(Default)]
pub(super) struct Windows(BTreeMap<window::Id, Window>);

impl Windows {
    pub(super) fn open(&mut self, kind: Window, size: Size, visible: bool) -> Task<window::Id> {
        let (id, open) = window::open(window::Settings {
            size,
            min_size: matches!(kind, Window::Main).then_some(views::MAIN_WINDOW_MIN_SIZE),
            visible,
            icon: icon(),
            exit_on_close_request: !matches!(kind, Window::Main),
            ..window::Settings::default()
        });
        self.0.insert(id, kind);
        open
    }

    pub(super) fn get(&self, id: window::Id) -> Option<&Window> {
        self.0.get(&id)
    }

    pub(super) fn remove(&mut self, id: window::Id) -> Option<Window> {
        self.0.remove(&id)
    }

    pub(super) fn main(&self) -> Option<window::Id> {
        self.0
            .iter()
            .find_map(|(id, window)| matches!(window, Window::Main).then_some(*id))
    }

    pub(super) fn info(&self) -> Option<(window::Id, &Info)> {
        self.0.iter().find_map(|(id, window)| match window {
            Window::Info(info) => Some((*id, info)),
            Window::Main => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_decodes() {
        assert!(icon().is_some());
    }

    #[cfg(windows)]
    #[test]
    fn window_icon_is_small_frame() {
        let image = icon_image().unwrap();
        assert_eq!(image.width(), u32::from(WINDOW_ICON_SIZE));
    }
}
