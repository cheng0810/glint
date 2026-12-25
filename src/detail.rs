//! Gets every pixel of a photo that was decoded at the size of the screen, once they are needed.
use crate::{
    AppWindow, Event, Events, State,
    decode::{Pixels, decode_photo, reduction},
    window_state,
};
use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

/// Whether a photo of this size, `shown` pixels long on the screen, needs more than it may have
/// been decoded with.
fn needed(size: (u32, u32), shown: f32, monitor: (u32, u32)) -> bool {
    let reduction = reduction(size, monitor);
    // Rounding must not count as zooming in.
    reduction > 1 && shown > size.0.max(size.1).div_ceil(reduction) as f32 + 1.
}

/// Asks for the whole photo if the view is closer than the pixels on hand allow. The view may
/// stay that close for the photos after it, so these are then decoded whole as well.
pub(crate) fn refresh(ui: &AppWindow, state: &mut State, tx: &Events) {
    // The view of a photo that is still loading is not known yet.
    if ui.get_loading() || ui.get_editing() || ui.get_image_width() == 0 {
        return;
    }
    let monitor = window_state::largest_monitor();
    let factor = ui.window().scale_factor();
    let closer = |width: i32, height: i32, scale: f32| {
        let shown = width.max(height) as f32 * scale * factor;
        needed((width as u32, height as u32), shown, monitor)
    };
    let scale = ui.get_display_scale();
    state
        .loader
        .set_whole(closer(ui.get_image_width(), ui.get_image_height(), scale));
    let pinned = (ui.get_pinned_width(), ui.get_pinned_height());
    if ui.get_pair_open()
        && !state.pinned_whole
        && closer(pinned.0, pinned.1, scale * ui.get_display_pinned_growth())
        && let Some(name) = state.pinned.clone()
    {
        state.pinned_whole = true;
        let (path, tx) = (state.folder.join(&name), tx.clone());
        std::thread::spawn(move || {
            if let Some(Ok(pixels)) = decode_photo(&path, true, &AtomicBool::new(false)) {
                let _ = tx.send(Event::PinnedWhole(name, pixels));
            }
        });
    }
}

pub(crate) fn install(ui: &AppWindow, state: &Rc<RefCell<State>>, tx: &Events) {
    let (weak, state, tx) = (ui.as_weak(), state.clone(), tx.clone());
    ui.on_scale_changed(move || {
        if let Some(ui) = weak.upgrade() {
            refresh(&ui, &mut state.borrow_mut(), &tx);
        }
    });
}

/// Whether the photo on the screen has all its pixels.
pub(crate) fn shown_whole(ui: &AppWindow) -> bool {
    let size = ui.get_photo().size();
    size.width.max(size.height) as i32 >= ui.get_image_width().max(ui.get_image_height())
}

/// The photo on the screen, for work that needs all of it.
pub(crate) struct Shown {
    pixels: SharedPixelBuffer<Rgba8Pixel>,
    whole: bool,
    path: PathBuf,
}
impl Shown {
    pub(crate) fn new(ui: &AppWindow, path: &Path) -> Option<Self> {
        Some(Self {
            pixels: ui.get_photo().to_rgba8()?,
            whole: shown_whole(ui),
            path: path.to_path_buf(),
        })
    }

    /// Reads the file again if some pixels are missing, so this is not for the UI thread.
    pub(crate) fn whole(self) -> Result<SharedPixelBuffer<Rgba8Pixel>, String> {
        if self.whole {
            return Ok(self.pixels);
        }
        decode_photo(&self.path, true, &AtomicBool::new(false))
            .expect("nothing stops this decode")
            .map(|pixels: Pixels| pixels.buffer)
    }
}

/// Puts all pixels of the photo in the place of the ones on the screen.
pub(crate) fn arrived(ui: &AppWindow, state: &State, id: u64, pixels: Pixels) {
    let current = id == state.generation.load(Ordering::Relaxed);
    if !current || ui.get_loading() || ui.get_editing() {
        return;
    }
    // A file replaced since has a size of its own, and is shown when it is selected again.
    let longest = pixels.width().max(pixels.height()) as i32;
    if longest == ui.get_image_width().max(ui.get_image_height()) {
        ui.set_photo(pixels.into_image());
    }
}

/// The same for the pinned photo of a pair.
pub(crate) fn pinned_arrived(
    ui: &AppWindow,
    state: &State,
    name: &std::ffi::OsStr,
    pixels: Pixels,
) {
    let longest = pixels.width().max(pixels.height()) as i32;
    if ui.get_pair_open()
        && state.pinned.as_deref() == Some(name)
        && longest == ui.get_pinned_width().max(ui.get_pinned_height())
    {
        ui.set_pinned_photo(pixels.into_image());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_are_reduced_as_far_as_the_monitor_allows() {
        let monitor = (2560, 1440);
        // Upright, a 3:2 photo is at most 2160 pixels long on this monitor.
        assert_eq!(reduction((6000, 4000), monitor), 2);
        assert_eq!(reduction((4000, 6000), monitor), 2);
        assert_eq!(reduction((3000, 2000), monitor), 1);
        assert_eq!(reduction((9000, 6000), monitor), 4);
        assert_eq!(reduction((9000, 6000), (1920, 1080)), 4);
        assert_eq!(reduction((12000, 8000), (1366, 768)), 8);
        // A panorama is limited by its length.
        assert_eq!(reduction((12000, 2000), monitor), 4);
        assert_eq!(reduction((1, 1), monitor), 1);
    }

    #[test]
    fn the_whole_photo_is_needed_only_beyond_the_pixels_on_hand() {
        let monitor = (2560, 1440);
        assert!(!needed((6000, 4000), 2160., monitor));
        assert!(!needed((6000, 4000), 3000., monitor));
        assert!(needed((6000, 4000), 3010., monitor));
        assert!(!needed((3000, 2000), 9000., monitor), "it is never reduced");
    }
}
