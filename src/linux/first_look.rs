//! Shows the photo Glint is started with before the graphics driver has loaded.
//!
//! Unlike on Windows there is one window. It opens at once with the photo, drawn by the processor,
//! and what the driver draws stays back until that shows the photo as well, or why it cannot be read.
pub(crate) use crate::early_photo::*;
use crate::{AppWindow, decode::Pixels, linux::x11, window_state::Placement};
use i_slint_backend_winit::early_window;
use slint::{
    ComponentHandle, RenderingState, Timer,
    winit_030::{
        WinitWindowAccessor,
        winit::{
            raw_window_handle::{HasWindowHandle, RawWindowHandle},
            window::Window,
        },
    },
};
use std::{
    num::NonZeroU32,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

/// How long the photo may stay in place of the controls, for example while a folder is listed.
const LONGEST: Duration = Duration::from_secs(1);
/// How long a desktop may take to maximize the window.
const RESIZING: Duration = Duration::from_millis(100);
/// How long GNOME may take to open the window. If it needs longer, it fades the window in.
const OPENING: Duration = Duration::from_millis(100);

struct Stage {
    looks: Sender<Look>,
    /// The launch decode may arrive both before and after the album is selected.
    sent_photo: bool,
    showing: bool,
}

impl Stage {
    /// Sends the photo once, and no preview after it.
    fn offer(&mut self, pixels: &Pixels, size: (u32, u32), preview: bool) {
        if self.sent_photo {
            return;
        }
        self.sent_photo = !preview;
        let _ = self.looks.send(Look {
            pixels: pixels.clone(),
            size,
            preview,
        });
    }
}

/// Takes photos from preparing the window until the driver's frames show them.
static STAGE: Mutex<Option<Stage>> = Mutex::new(None);

/// Gets ready to draw the first photo into the window as soon as there is one.
pub(crate) fn prepare(placement: Placement) -> Preparation {
    let (sender, looks) = mpsc::channel();
    *STAGE.lock().unwrap() = Some(Stage {
        looks: sender,
        sent_photo: false,
        showing: false,
    });
    let opened = move |window: Arc<Window>| {
        std::thread::spawn(move || {
            // Glint works without this, so what goes wrong here only makes the photo appear later.
            if show(&window, placement.maximized, &looks).is_err() {
                finish();
            }
        });
    };
    early_window::before_graphics(opened, finish);
    Preparation
}

/// Lets the driver's frames through if the launch fails.
pub(crate) struct Preparation;
impl Drop for Preparation {
    fn drop(&mut self) {
        finish();
    }
}

pub(crate) fn active() -> bool {
    STAGE.lock().unwrap().is_some()
}

/// Called for every photo and preview before the user interface gets it.
pub(crate) fn offer(pixels: &Pixels, size: (u32, u32), preview: bool) {
    if let Some(stage) = &mut *STAGE.lock().unwrap() {
        stage.offer(pixels, size, preview);
    }
}

/// From now on the driver's frames reach the screen.
pub(crate) fn finish() {
    let mut stage = STAGE.lock().unwrap();
    stage.take();
    early_window::hold(false);
}

/// Opens the window. GNOME would fade it in, which hides the photo for about 0.06 seconds, but only
/// does so for some kinds of windows. Glint's is of another kind until it is open.
fn open(window: &Window, maximized: bool) {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if let Ok(RawWindowHandle::Xlib(handle)) = window.window_handle().map(|h| h.as_raw())
        && let Some(display) = x11::display()
        && is_gnome(&desktop)
    {
        let id = handle.window as u32;
        let active = display.active();
        if maximized {
            display.open_maximized(id);
        }
        display.set_kind(id, "UTILITY");
        // Whatever becomes of the launch, the Dock would not show the window otherwise.
        std::thread::spawn(move || {
            std::thread::sleep(OPENING);
            display.set_kind(id, "NORMAL");
            // GNOME gives the keyboard to normal windows only. Not if another one got it meanwhile.
            if display.active() == active {
                display.activate(id);
            }
        });
    }
    window.set_visible(true);
}

/// `XDG_CURRENT_DESKTOP` is a list, such as `ubuntu:GNOME`. Some desktops with another shell name
/// GNOME as well.
fn is_gnome(desktop: &str) -> bool {
    let names = || desktop.split(':');
    names().any(|name| name == "GNOME")
        && !names().any(|name| matches!(name, "GNOME-Flashback" | "Budgie"))
}

fn show(
    window: &Arc<Window>,
    maximized: bool,
    looks: &Receiver<Look>,
) -> Result<(), softbuffer::SoftBufferError> {
    let crew = painters();
    let context = softbuffer::Context::new(window.clone())?;
    let mut surface = softbuffer::Surface::new(&context, window.clone())?;
    let mut shown = false;
    let mut opened = false;
    let mut look = looks.recv().ok();
    while let Some(Look { preview, .. }) = look {
        // Wayland has maximized it already.
        if maximized && !window.is_maximized() && !shown {
            let (before, start) = (window.inner_size(), Instant::now());
            match &*STAGE.lock().unwrap() {
                Some(_) => open(window, true),
                None => return Ok(()),
            }
            opened = true;
            // X11 desktops ignore this for a window that is not open.
            window.set_maximized(true);
            while window.inner_size() == before && start.elapsed() < RESIZING {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        let size = window.inner_size();
        if let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        {
            surface.resize(width, height)?;
            let content = draw(
                &crew,
                look.as_ref().unwrap(),
                (size.width, size.height),
                scale(window),
            );
            let mut buffer = surface.buffer_mut()?;
            for (to, from) in buffer.iter_mut().zip(content) {
                // The window can be see-through.
                *to = from | 0xff00_0000;
            }
            // Not after the driver's frames have taken over.
            let mut stage = STAGE.lock().unwrap();
            let Some(stage) = &mut *stage else {
                return Ok(());
            };
            stage.showing = true;
            early_window::hold(true);
            if !std::mem::replace(&mut opened, true) {
                open(window, false);
            }
            buffer.present()?;
            shown = true;
        }
        // Waits for the photo in place of its preview, or for the end.
        look = looks.iter().find(|next| preview && !next.preview);
    }
    Ok(())
}

/// What Slint will use.
fn scale(window: &Window) -> f32 {
    std::env::var("SLINT_SCALE_FACTOR")
        .ok()
        .and_then(|scale| scale.parse().ok())
        .filter(|scale| *scale > 0.)
        .unwrap_or(window.scale_factor() as f32)
}

/// Lets the driver's frames through once they show the photo.
pub(crate) fn hand_over(ui: &AppWindow, placement: Placement) {
    let weak = ui.as_weak();
    let mut handed_over = false;
    let mut opening = true;
    let _ = ui.window().set_rendering_notifier(move |state, _| {
        if handed_over || !matches!(state, RenderingState::AfterRendering) {
            return;
        }
        if std::mem::take(&mut opening) {
            let weak = weak.clone();
            Timer::single_shot(LONGEST, move || {
                if active() {
                    finish();
                    if let Some(ui) = weak.upgrade() {
                        ui.window().request_redraw();
                    }
                }
            });
        }
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let showing = STAGE.lock().unwrap().as_ref().is_some_and(|s| s.showing);
        // Either the photo, or why it cannot be shown.
        let ready = ui.get_image_width() > 0 || !(ui.get_loading() || ui.get_picking());
        if !showing || (ready && fills(&ui)) {
            // This very frame reaches the screen.
            finish();
            handed_over = true;
            if !showing && placement.maximized {
                Timer::single_shot(Duration::ZERO, move || ui.window().set_maximized(true));
            }
        }
    });
}

/// Whether the frame just drawn has the size of the window, which may have been maximized since.
fn fills(ui: &AppWindow) -> bool {
    let drawn = ui.window().size();
    let size = ui.window().with_winit_window(|window| window.inner_size());
    size.is_none_or(|size| (size.width, size.height) == (drawn.width, drawn.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_shell_of_gnome_counts_as_gnome() {
        for desktop in ["GNOME", "ubuntu:GNOME", "GNOME-Classic:GNOME"] {
            assert!(is_gnome(desktop), "{desktop}");
        }
        for desktop in ["", "KDE", "GNOME-Flashback:GNOME", "Budgie:GNOME"] {
            assert!(!is_gnome(desktop), "{desktop}");
        }
    }

    #[test]
    fn the_photo_is_sent_once_and_ends_the_previews() {
        let (looks, received) = mpsc::channel();
        let mut stage = Stage {
            looks,
            sent_photo: false,
            showing: false,
        };
        let image = crate::early_photo::tests::look((2, 2), [0, 1, 2, 255]);
        for preview in [true, false, false, true] {
            stage.offer(&image.pixels, image.size, preview);
        }
        let previews: Vec<_> = received.try_iter().map(|look| look.preview).collect();
        assert_eq!(previews, [true, false]);
    }
}
