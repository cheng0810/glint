//! Remembers the window's size and position between launches.
use crate::AppWindow;
use slint::{
    ComponentHandle, PhysicalPosition, PhysicalSize,
    winit_030::{
        WinitWindowAccessor,
        winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
    },
};
use std::{cell::Cell, path::PathBuf};

const PER_MONITOR_AWARE_V2: isize = -4;
const MONITOR_DEFAULTTONULL: u32 = 0;
/// How far below the top edge the title bar can be grabbed.
const TITLE_BAR: i32 = 16;

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    fn MonitorFromPoint(point: Point, flags: u32) -> isize;
    fn IsZoomed(window: isize) -> i32;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) maximized: bool,
}

impl Placement {
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split_ascii_whitespace();
        let x = parts.next()?.parse().ok()?;
        let y = parts.next()?.parse().ok()?;
        let width: u32 = parts.next()?.parse().ok()?;
        let height: u32 = parts.next()?.parse().ok()?;
        let maximized = parts.next()? == "1";
        let sizes = 1..=32_768;
        (parts.next().is_none() && sizes.contains(&width) && sizes.contains(&height)).then_some(
            Self {
                x,
                y,
                width,
                height,
                maximized,
            },
        )
    }

    fn text(self) -> String {
        let maximized = u8::from(self.maximized);
        format!(
            "{} {} {} {} {maximized}\n",
            self.x, self.y, self.width, self.height
        )
    }

    /// A monitor may have been unplugged since. The title bar must stay within reach.
    fn on_screen(self) -> bool {
        let point = Point {
            x: self.x.saturating_add((self.width / 2) as i32),
            y: self.y.saturating_add(TITLE_BAR),
        };
        // SAFETY: plain values.
        unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONULL) != 0 }
    }
}

/// A file or folder of saved settings. The uninstaller deletes each of them by name.
/// Benchmarks and package checks must not touch the owner's settings.
pub fn settings_file(name: &str) -> Option<PathBuf> {
    if std::env::var_os("GLINT_BENCH").is_some() {
        return None;
    }
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(folder.join("Glint").join(name))
}

fn file() -> Option<PathBuf> {
    settings_file("window.txt")
}

#[derive(Default)]
pub struct Tracker {
    placement: Cell<Option<Placement>>,
}

impl Tracker {
    /// The size to return to is kept while maximized, minimized or full screen.
    pub fn update(&self, ui: &AppWindow) {
        let placement = ui.window().with_winit_window(|window| {
            if window.fullscreen().is_some() || window.is_minimized() == Some(true) {
                return self.placement.get();
            }
            // winit learns of a maximize from the title bar only after the window has moved.
            let zoomed = match window.window_handle().ok()?.as_raw() {
                // SAFETY: the handle belongs to this live window.
                RawWindowHandle::Win32(handle) => unsafe { IsZoomed(handle.hwnd.get()) != 0 },
                _ => window.is_maximized(),
            };
            if zoomed {
                return self.placement.get().map(|placement| Placement {
                    maximized: true,
                    ..placement
                });
            }
            let position = window.outer_position().ok()?;
            let size = window.inner_size();
            Some(Placement {
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
                maximized: false,
            })
        });
        if let Some(placement) = placement.flatten() {
            self.placement.set(Some(placement));
        }
    }

    pub fn save(&self) {
        let (Some(file), Some(placement)) = (file(), self.placement.get()) else {
            return;
        };
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(file, placement.text());
    }
}

/// Where the window was when Glint was last closed, if that is still on a screen.
pub(crate) fn saved() -> Option<Placement> {
    // Saved in physical pixels. winit asks for the same, but only once it starts.
    // SAFETY: a plain value. It fails harmlessly if the process has chosen already.
    unsafe { SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2) };
    file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| Placement::parse(&text))
        .filter(|placement| placement.on_screen())
}

/// `first_look::hand_over` maximizes the window once it has drawn something.
pub fn restore(ui: &AppWindow, placement: Option<Placement>) -> Tracker {
    if let Some(placement) = placement {
        let window = ui.window();
        window.set_position(PhysicalPosition::new(placement.x, placement.y));
        window.set_size(PhysicalSize::new(placement.width, placement.height));
    }
    Tracker {
        placement: Cell::new(placement),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placements_survive_being_written_and_read() {
        let placement = Placement {
            x: -1200,
            y: 40,
            width: 1400,
            height: 900,
            maximized: true,
        };
        assert_eq!(Placement::parse(&placement.text()), Some(placement));
    }

    #[test]
    fn damaged_settings_are_ignored() {
        for text in [
            "",
            "1 2 3",
            "a 2 3 4 0",
            "1 2 0 4 0",
            "1 2 3 99999 0",
            "1 2 3 4 0 5",
        ] {
            assert_eq!(Placement::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_window_far_away_from_every_monitor_is_not_restored() {
        let placement = Placement {
            x: 2_000_000,
            y: 2_000_000,
            width: 800,
            height: 600,
            maximized: false,
        };
        assert!(!placement.on_screen());
    }
}
