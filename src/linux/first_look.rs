//! Linux opens its one window with the photo in it. Drawing the photo before the graphics driver is
//! ready, as on Windows, would need a second way for each kind of desktop.
use crate::{AppWindow, decode::Pixels, window_state::Placement};
use slint::{ComponentHandle, RenderingState, Timer};
use std::time::Duration;

pub(crate) struct Preparation;

pub(crate) fn prepare(_placement: Placement) -> Preparation {
    Preparation
}

pub(crate) fn active() -> bool {
    false
}

pub(crate) fn offer(_pixels: &Pixels, _size: (u32, u32), _preview: bool) {}

pub(crate) fn finish() {}

/// Maximizes Glint's window if it was, once it has drawn something. Desktops ignore it before.
pub(crate) fn hand_over(ui: &AppWindow, placement: Placement) {
    let weak = ui.as_weak();
    let mut maximize = placement.maximized;
    let _ = ui.window().set_rendering_notifier(move |state, _| {
        if matches!(state, RenderingState::AfterRendering) && std::mem::take(&mut maximize) {
            let weak = weak.clone();
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(ui) = weak.upgrade() {
                    ui.window().set_maximized(true);
                }
            });
        }
    });
}
