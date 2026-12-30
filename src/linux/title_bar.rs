//! What the title bar asks the desktop.
use super::x11;
use std::time::Duration;

/// Wayland tells nobody where the pointer is, and there the time between presses decides alone.
pub(crate) fn cursor() -> (i32, i32) {
    if x11::on_wayland() {
        return (0, 0);
    }
    x11::display()
        .and_then(|display| display.pointer())
        .unwrap_or_default()
}

/// What GTK uses unless it is set otherwise.
pub(crate) fn double_click() -> (Duration, i32, i32) {
    (Duration::from_millis(400), 10, 10)
}
