//! The title bar Glint draws in place of the system one, so the window reads as one surface.
use crate::AppWindow;
#[cfg(windows)]
use crate::folder_watch::Handle;
#[cfg(target_os = "linux")]
use crate::linux::title_bar::{cursor, double_click, let_go, show_window_menu};
#[cfg(windows)]
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::{
    ComponentHandle,
    winit_030::{
        WinitWindowAccessor,
        winit::{
            dpi::LogicalPosition,
            error::ExternalError,
            window::{ResizeDirection, Window},
        },
    },
};
#[cfg(windows)]
use std::time::Duration;
use std::{cell::Cell, rc::Rc, time::Instant};

#[cfg(windows)]
const SM_CXDOUBLECLK: i32 = 36;
#[cfg(windows)]
const SM_CYDOUBLECLK: i32 = 37;
#[cfg(windows)]
const DWMWA_TRANSITIONS_FORCEDISABLED: u32 = 3;

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct Point {
    x: i32,
    y: i32,
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetDoubleClickTime() -> u32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
}
#[cfg(windows)]
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(window: Handle, attribute: u32, value: *const i32, size: u32) -> i32;
}

/// The order of the `resize-window` directions in `ui/title-bar.slint`.
const DIRECTIONS: [ResizeDirection; 8] = [
    ResizeDirection::North,
    ResizeDirection::South,
    ResizeDirection::West,
    ResizeDirection::East,
    ResizeDirection::NorthWest,
    ResizeDirection::NorthEast,
    ResizeDirection::SouthWest,
    ResizeDirection::SouthEast,
];

#[cfg(windows)]
fn toggle_maximized(ui: &AppWindow) {
    let maximized = ui.window().is_maximized();
    ui.window().set_maximized(!maximized);
}

/// Asks the window itself. A desktop on Linux may resize it first and only then say that it is not
/// maximized, and Slint goes on taking it for maximized.
#[cfg(target_os = "linux")]
fn toggle_maximized(ui: &AppWindow) {
    ui.window()
        .with_winit_window(|window| window.set_maximized(!window.is_maximized()));
}

/// Windows moves the window itself once a drag starts, so the second press of a
/// double-click never reaches Slint as a click and is recognized here instead.
/// Presses are compared on the screen: a dragged window carries the pointer's window position along.
struct Presses(Cell<Option<(Instant, i32, i32)>>);

#[cfg(windows)]
fn cursor() -> (i32, i32) {
    let mut point = Point::default();
    // SAFETY: `point` is valid for the call.
    unsafe { GetCursorPos(&mut point) };
    (point.x, point.y)
}

/// The longest time between the presses of a double-click, and the size of the area for both.
#[cfg(windows)]
fn double_click() -> (Duration, i32, i32) {
    // SAFETY: plain queries of system settings.
    unsafe {
        (
            Duration::from_millis(u64::from(GetDoubleClickTime())),
            GetSystemMetrics(SM_CXDOUBLECLK),
            GetSystemMetrics(SM_CYDOUBLECLK),
        )
    }
}

impl Presses {
    fn is_double(&self, (x, y): (i32, i32)) -> bool {
        let now = Instant::now();
        let (limit, width, height) = double_click();
        let double = self.0.take().is_some_and(|(at, px, py)| {
            now - at <= limit && (x - px).abs() * 2 <= width && (y - py).abs() * 2 <= height
        });
        if !double {
            self.0.set(Some((now, x, y)));
        }
        double
    }
}

/// The window opens without an animation, which would only delay the photo. Later ones are kept.
#[cfg(windows)]
pub fn animate_after_launch(ui: &AppWindow) {
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::from_millis(500), move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let enabled = ui.window().with_winit_window(|window| {
            if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) {
                // SAFETY: the window is alive and the value is a BOOL.
                unsafe {
                    DwmSetWindowAttribute(
                        handle.hwnd.get() as Handle,
                        DWMWA_TRANSITIONS_FORCEDISABLED,
                        &0,
                        size_of::<i32>() as u32,
                    )
                };
            }
        });
        if enabled.is_none() {
            // The window is still being created.
            animate_after_launch(&ui);
        }
    });
}

/// Desktops on Linux animate windows as they see fit.
#[cfg(target_os = "linux")]
pub fn animate_after_launch(_ui: &AppWindow) {}

/// Hands the window over to the system while the left button is held, to move or resize it.
fn drag(ui: &AppWindow, start: impl FnOnce(&Window) -> Result<(), ExternalError>) {
    if let Some(Ok(())) = ui.window().with_winit_window(start) {
        let_go(ui);
    }
}

/// winit reports the button as released once Windows is done.
#[cfg(windows)]
fn let_go(_ui: &AppWindow) {}

pub fn install(ui: &AppWindow) {
    let presses = Rc::new(Presses(Cell::new(None)));
    let weak = ui.as_weak();
    ui.on_drag_window(move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        if presses.is_double(cursor()) {
            toggle_maximized(&ui);
            return;
        }
        drag(&ui, |window| window.drag_window());
    });
    let weak = ui.as_weak();
    ui.on_resize_window(move |direction| {
        let Some(direction) = usize::try_from(direction)
            .ok()
            .and_then(|index| DIRECTIONS.get(index))
        else {
            return;
        };
        if let Some(ui) = weak.upgrade() {
            drag(&ui, |window| window.drag_resize_window(*direction));
        }
    });
    let weak = ui.as_weak();
    ui.on_window_menu(move |x, y| {
        if let Some(ui) = weak.upgrade() {
            ui.window().with_winit_window(|window| {
                let place = LogicalPosition::new(x, y);
                #[cfg(windows)]
                window.show_window_menu(place);
                #[cfg(target_os = "linux")]
                show_window_menu(window, place);
            });
        }
    });
    let weak = ui.as_weak();
    ui.on_minimize_window(move || {
        if let Some(ui) = weak.upgrade() {
            ui.window().set_minimized(true);
        }
    });
    let weak = ui.as_weak();
    ui.on_toggle_maximized(move || {
        if let Some(ui) = weak.upgrade() {
            toggle_maximized(&ui);
        }
    });
    let weak = ui.as_weak();
    ui.on_close_window(move || {
        if let Some(ui) = weak.upgrade() {
            // Goes through the same check as closing from the taskbar or Alt+F4.
            ui.window()
                .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_second_press_nearby_is_a_double_click() {
        let presses = Presses(Cell::new(None));
        assert!(!presses.is_double((10, 10)));
        assert!(presses.is_double((11, 10)));
        // The pair is used up, so a third press starts over.
        assert!(!presses.is_double((11, 10)));
        // A window dragged away leaves the pointer elsewhere on the screen.
        assert!(!presses.is_double((300, 10)));
    }
}
