//! Remembers the window's size and position between launches.
use crate::AppWindow;
use slint::{ComponentHandle, PhysicalPosition, PhysicalSize, winit_030::WinitWindowAccessor};
use std::{cell::Cell, path::PathBuf};

const MONITOR_DEFAULTTONULL: u32 = 0;

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MonitorFromRect(rect: *const Rect, flags: u32) -> isize;
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Placement {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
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

    /// A monitor may have been unplugged since.
    fn on_screen(self) -> bool {
        let rect = Rect {
            left: self.x,
            top: self.y,
            right: self.x.saturating_add(self.width as i32),
            bottom: self.y.saturating_add(self.height as i32),
        };
        // SAFETY: `rect` is valid for the call.
        unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) != 0 }
    }
}

/// Benchmarks and package checks must not touch the owner's settings.
fn file() -> Option<PathBuf> {
    if std::env::var_os("GLINT_BENCH").is_some() {
        return None;
    }
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(folder.join("Glint").join("window.txt"))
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
            if window.is_maximized() {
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

pub fn restore(ui: &AppWindow) -> Tracker {
    let placement = file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .and_then(|text| Placement::parse(&text))
        .filter(|placement| placement.on_screen());
    if let Some(placement) = placement {
        let window = ui.window();
        window.set_position(PhysicalPosition::new(placement.x, placement.y));
        window.set_size(PhysicalSize::new(placement.width, placement.height));
        window.set_maximized(placement.maximized);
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
