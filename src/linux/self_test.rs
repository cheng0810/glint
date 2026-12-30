//! What the GUI tests do to the window from outside, as the desktop and the hardware would.
use crate::{AppWindow, linux::x11::display};
use slint::{
    ComponentHandle,
    winit_030::{
        WinitWindowAccessor,
        winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
    },
};
use std::time::Duration;

const F11: u8 = 95;
const BACK: u8 = 8;
const FORWARD: u8 = 9;

fn window(ui: &AppWindow) -> u32 {
    ui.window()
        .with_winit_window(|window| match window.window_handle().unwrap().as_raw() {
            RawWindowHandle::Xlib(handle) => handle.window as u32,
            _ => panic!("the GUI tests need X11"),
        })
        .unwrap()
}

/// Maximizes as the title bar does, which winit learns of only from the desktop.
pub(crate) fn maximize_natively(ui: &AppWindow) {
    display().unwrap().maximize(window(ui)).unwrap();
}

/// Goes through the X server and winit, unlike `press_key`, because F11 is handled before Slint.
/// Only a key held down repeats, so a question hides the press before that. The X server repeats it
/// after 0.1 seconds, as `background_run_linux.py` sets.
pub(crate) fn press_native_f11(ui: &AppWindow, repeat: bool) {
    let press = |down| display().unwrap().fake_key(F11, down).unwrap();
    press(true);
    if !repeat {
        return press(false);
    }
    ui.set_confirm_discard(true);
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::from_millis(50), move || {
        weak.unwrap().set_confirm_discard(false);
    });
    slint::Timer::single_shot(Duration::from_millis(200), move || press(false));
}

/// Goes through the X server and winit, because these buttons are handled before Slint.
pub(crate) fn press_native_side_button(ui: &AppWindow, back: bool) {
    let size = ui.window().size();
    let middle = (size.width as i16 / 2, size.height as i16 / 2);
    let button = if back { BACK } else { FORWARD };
    display()
        .unwrap()
        .fake_click(window(ui), middle, button)
        .unwrap();
}
