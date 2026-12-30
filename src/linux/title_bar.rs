//! What the title bar asks the desktop.
use super::x11;
use crate::AppWindow;
use slint::{
    ComponentHandle, LogicalPosition, Timer,
    platform::{PointerEventButton, WindowEvent as Input},
    winit_030::winit::{dpi, event::WindowEvent, window::Window},
};
use std::{cell::Cell, time::Duration};

thread_local! {
    /// Slint's backend still waits for the button, and passes over a pointer that leaves.
    static LET_GO: Cell<bool> = const { Cell::new(false) };
    static OUTSIDE: Cell<bool> = const { Cell::new(false) };
}

/// The desktop keeps the release of the button to itself after moving or resizing the window.
/// Without one, whatever is pressed later would go to the title bar.
pub(crate) fn let_go(ui: &AppWindow) {
    let weak = ui.as_weak();
    // Not while the press is still being handled.
    Timer::single_shot(Duration::ZERO, move || {
        if let Some(ui) = weak.upgrade() {
            LET_GO.set(true);
            ui.window().dispatch_event(Input::PointerReleased {
                // Outside, so that it is no click.
                position: LogicalPosition::new(-1., -1.),
                button: PointerEventButton::Left,
            });
        }
    });
}

/// Until a button is used again, tells Slint that the pointer has left, or a control stays lit.
pub(crate) fn follow_pointer(ui: &AppWindow, event: &WindowEvent) {
    match event {
        WindowEvent::MouseInput { .. } => LET_GO.set(false),
        WindowEvent::CursorEntered { .. } | WindowEvent::CursorMoved { .. } => OUTSIDE.set(false),
        WindowEvent::CursorLeft { .. } if LET_GO.get() => {
            OUTSIDE.set(true);
            let weak = ui.as_weak();
            // The backend may still hold back the last movement.
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(ui) = weak.upgrade()
                    && LET_GO.get()
                    && OUTSIDE.get()
                {
                    ui.window().dispatch_event(Input::PointerExited);
                }
            });
        }
        _ => {}
    }
}

/// winit opens it only on Wayland.
pub(crate) fn show_window_menu(window: &Window, place: dpi::LogicalPosition<f32>) {
    match (x11::display(), x11::number(window)) {
        (Some(display), Some(number)) => {
            display.show_window_menu(number);
        }
        _ => window.show_window_menu(place),
    }
}

/// Wayland tells nobody where the pointer is, and there the time between presses decides alone.
pub(crate) fn cursor() -> (i32, i32) {
    x11::display()
        .and_then(|display| display.pointer())
        .unwrap_or_default()
}

/// What GTK uses unless it is set otherwise.
pub(crate) fn double_click() -> (Duration, i32, i32) {
    (Duration::from_millis(400), 10, 10)
}
