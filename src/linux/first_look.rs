//! The plain window of `first_look`, drawn through the X server. Under Wayland there is none,
//! because no program may choose where its window appears.
use super::{LONGEST, Look, STAGE, draw};
use crate::{
    window_state::Placement,
    x11::{self, Area, Display},
};
use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};
use x11rb::{
    connection::{Connection, RequestConnection},
    errors::ReplyOrIdError,
    protocol::{
        shape::{ConnectionExt as _, SK, SO},
        xproto::{
            ClipOrdering, ConnectionExt as _, CreateGCAux, CreateWindowAux, ImageFormat, Window,
            WindowClass,
        },
    },
};

/// It lies above every other window all the while, so it gives up sooner than on Windows.
const ABOVE_OTHERS: Duration = Duration::from_secs(10);
/// Desktops animate the opening of Glint's window. The photo covers that, and lets clicks through.
const OPENING: Duration = Duration::from_millis(250);

/// Where the content of Glint's window will be, and the scale of its monitor.
fn area(display: &Display, placement: Placement) -> Option<(Area, f32)> {
    let window = Area {
        x: placement.x,
        y: placement.y,
        width: placement.width,
        height: placement.height,
    };
    let (x, y) = placement.grip();
    let monitor = display
        .monitors
        .iter()
        .find(|monitor| monitor.area.contains(x, y))?;
    let scale = display.scale(monitor);
    if !placement.maximized {
        return Some((window, scale));
    }
    let work = display.work_area()?.overlap(monitor.area)?;
    Some((work, scale))
}

/// Only Windows can hide an open window.
pub(super) fn cloak(_window: isize, _cloaked: bool) {}

/// It is never lowered, so there is nothing to raise.
pub(super) fn raise(_window: usize, _in_use: usize) {}

pub(super) fn show(placement: Placement, looks: &Receiver<Look>) {
    if x11::on_wayland() {
        return;
    }
    let Some(display) = x11::display().filter(|display| display.takes_rgb()) else {
        return;
    };
    let Some((area, scale)) = area(display, placement) else {
        return;
    };
    // Glint works without this window, so what goes wrong here only makes the photo appear later.
    let _ = present(display, area, scale, looks);
}

/// Removes the window on every way out.
struct Shown<'a>(&'a Display, Window);

impl Drop for Shown<'_> {
    fn drop(&mut self) {
        let _ = self.0.connection.destroy_window(self.1);
        let _ = self.0.connection.flush();
    }
}

fn present(
    display: &Display,
    area: Area,
    scale: f32,
    looks: &Receiver<Look>,
) -> Result<(), ReplyOrIdError> {
    let Ok(mut look) = looks.recv() else {
        return Ok(());
    };
    let connection = &display.connection;
    let started = Instant::now();
    let mut shown: Option<Shown> = None;
    loop {
        let content = draw(&look, (area.width, area.height), scale);
        // The server repaints the window from its background, so it is never seen empty.
        let picture = upload(display, area, &content)?;
        if shown.is_none() {
            // Not after Glint's window has decided to do without.
            match &mut *STAGE.lock().unwrap() {
                Some(stage) => stage.showing = true,
                None => return Ok(()),
            }
            let window = connection.generate_id()?;
            // Desktops neither move, animate nor list such a window.
            let look = CreateWindowAux::new()
                .override_redirect(1)
                .background_pixmap(picture);
            connection.create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                window,
                display.root(),
                area.x as i16,
                area.y as i16,
                area.width as u16,
                area.height as u16,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &look,
            )?;
            shown = Some(Shown(display, window));
            let _ = connection.shape_rectangles(
                SO::SET,
                SK::INPUT,
                ClipOrdering::UNSORTED,
                window,
                0,
                0,
                &[],
            );
            connection.map_window(window)?;
        } else if STAGE.lock().unwrap().is_none() {
            // Glint's window took over during the drawing.
            break;
        } else if let Some(Shown(_, window)) = &shown {
            let look = x11rb::protocol::xproto::ChangeWindowAttributesAux::new()
                .background_pixmap(picture);
            connection.change_window_attributes(*window, &look)?;
            connection.clear_area(false, *window, 0, 0, 0, 0)?;
        }
        connection.free_pixmap(picture)?;
        connection.flush()?;
        match next(looks, started, look.preview) {
            Some(better) => look = better,
            None => break,
        }
    }
    if shown.is_some() {
        std::thread::sleep(OPENING);
    }
    Ok(())
}

/// Puts the pixels into a picture of the server's.
fn upload(display: &Display, area: Area, content: &[u32]) -> Result<u32, ReplyOrIdError> {
    let connection = &display.connection;
    let depth = connection.setup().roots[display.screen].root_depth;
    let (width, height) = (area.width as u16, area.height as u16);
    let picture = connection.generate_id()?;
    connection.create_pixmap(depth, picture, display.root(), width, height)?;
    let context = connection.generate_id()?;
    connection.create_gc(context, picture, &CreateGCAux::new())?;
    // Requests have a largest size, and a header of less than this.
    let room = connection.maximum_request_bytes().saturating_sub(64) / 4;
    let rows = (room / area.width as usize).max(1);
    let mut bytes = Vec::with_capacity(rows.min(area.height as usize) * area.width as usize * 4);
    for (part, pixels) in content.chunks(rows * area.width as usize).enumerate() {
        bytes.clear();
        bytes.extend(pixels.iter().flat_map(|pixel| pixel.to_ne_bytes()));
        connection.put_image(
            ImageFormat::Z_PIXMAP,
            picture,
            context,
            width,
            (pixels.len() / area.width as usize) as u16,
            0,
            (part * rows) as i16,
            0,
            depth,
            &bytes,
        )?;
    }
    connection.free_gc(context)?;
    Ok(picture)
}

/// Waits for the photo in place of its preview, or for the end of the window.
fn next(looks: &Receiver<Look>, started: Instant, preview: bool) -> Option<Look> {
    let longest = LONGEST.min(ABOVE_OTHERS);
    loop {
        let left = longest.checked_sub(started.elapsed())?;
        match looks.recv_timeout(left) {
            // Drawing it after Glint's window has taken over would only cover that for longer.
            Ok(_) if STAGE.lock().unwrap().is_none() => return None,
            Ok(look) if preview && !look.preview => return Some(look),
            Ok(_) => {}
            Err(RecvTimeoutError::Disconnected | RecvTimeoutError::Timeout) => return None,
        }
    }
}
