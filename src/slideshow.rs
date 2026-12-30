//! Full screen and a display that stays on while photos advance by themselves.
use crate::AppWindow;
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};
use std::cell::Cell;

#[cfg(windows)]
const ES_SYSTEM_REQUIRED: u32 = 0x1;
#[cfg(windows)]
const ES_DISPLAY_REQUIRED: u32 = 0x2;
#[cfg(windows)]
const ES_CONTINUOUS: u32 = 0x8000_0000;

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetThreadExecutionState(flags: u32) -> u32;
}

#[cfg(windows)]
fn keep_display_on(on: bool) {
    let needs = if on {
        ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
    } else {
        0
    };
    // SAFETY: plain flags. They last until changed or until this thread, the UI thread, ends.
    unsafe { SetThreadExecutionState(ES_CONTINUOUS | needs) };
}

/// Not possible on Linux yet, so the display may turn off during a slideshow.
#[cfg(target_os = "linux")]
fn keep_display_on(_on: bool) {}

/// Hides the pointer in a slideshow, and in full screen while it rests. Its image alone would
/// change only once the mouse moves.
fn show_pointer(ui: &AppWindow) {
    let shown = !ui.get_slideshow() && !ui.get_faded();
    ui.window()
        .with_winit_window(|window| window.set_cursor_visible(shown));
}

pub(crate) fn install(ui: &AppWindow) {
    let weak = ui.as_weak();
    {
        let weak = weak.clone();
        ui.on_faded_changed(move || {
            if let Some(ui) = weak.upgrade() {
                show_pointer(&ui);
            }
        });
    }
    // A slideshow started in full screen ends there too.
    let was_fullscreen = Cell::new(false);
    ui.on_slideshow_changed(move |on| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        keep_display_on(on);
        crate::compare::end(&ui);
        show_pointer(&ui);
        let fullscreen = ui.window().is_fullscreen();
        if on {
            was_fullscreen.set(fullscreen);
        }
        let wanted = on || was_fullscreen.get();
        if fullscreen != wanted {
            ui.window().set_fullscreen(wanted);
            ui.set_fullscreen_mode(wanted);
        }
    });
}
