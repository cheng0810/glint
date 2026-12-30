//! Copies a photo to the clipboard, which on Linux means to answer every program that pastes it.
//! GNOME on Wayland passes on what its X server has, so there is one way for both. A photo often is
//! larger than one message to the server may be, and then goes over in parts (INCR in the ICCCM).
use image::{
    ExtendedColorType, ImageEncoder, RgbaImage,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::{Connection, RequestConnection},
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux,
            EventMask, PropMode, Property, SelectionNotifyEvent, SelectionRequestEvent, Window,
            WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

type Failure = Box<dyn std::error::Error>;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        TARGETS,
        INCR,
        PNG: b"image/png",
    }
}

struct Clipboard {
    connection: RustConnection,
    window: Window,
    atoms: Atoms,
    /// The PNG, while the clipboard belongs to Glint.
    photo: Mutex<Option<Arc<Vec<u8>>>>,
}

/// A photo on its way in parts, and how much of it has gone.
type Transfers = HashMap<(Window, Atom), (Arc<Vec<u8>>, usize)>;

static CLIPBOARD: Mutex<Option<Arc<Clipboard>>> = Mutex::new(None);

impl Clipboard {
    fn open() -> Result<Arc<Self>, Failure> {
        let (connection, screen) = x11rb::connect(None)?;
        let root = connection.setup().roots[screen].root;
        let window = connection.generate_id()?;
        let atoms = Atoms::new(&connection)?.reply()?;
        let class = WindowClass::INPUT_ONLY;
        let options = CreateWindowAux::new();
        connection
            .create_window(0, window, root, 0, 0, 1, 1, 0, class, 0, &options)?
            .check()?;
        Ok(Arc::new(Self {
            connection,
            window,
            atoms,
            photo: Mutex::new(None),
        }))
    }

    fn offer(&self, png: Vec<u8>) -> Result<(), Failure> {
        // Held until the end, so that nobody is answered with the photo before.
        let mut photo = self.photo.lock().unwrap();
        let (connection, name) = (&self.connection, self.atoms.CLIPBOARD);
        connection
            .set_selection_owner(self.window, name, CURRENT_TIME)?
            .check()?;
        if connection.get_selection_owner(name)?.reply()?.owner != self.window {
            return Err("X11".into());
        }
        *photo = Some(Arc::new(png));
        Ok(())
    }

    /// Ends with the connection.
    fn serve(&self) -> Result<(), Failure> {
        let mut transfers = Transfers::new();
        loop {
            // Programs that are gone cause error events, which need no answer.
            match self.connection.wait_for_event()? {
                Event::SelectionRequest(request) => self.answer(&request, &mut transfers)?,
                Event::PropertyNotify(event) if event.state == Property::DELETE => {
                    self.send_part((event.window, event.atom), &mut transfers)?;
                }
                Event::DestroyNotify(event) => {
                    transfers.retain(|(window, _), _| *window != event.window);
                }
                Event::SelectionClear(_) => {
                    let mut photo = self.photo.lock().unwrap();
                    // Glint may have copied again since.
                    let owner = self.connection.get_selection_owner(self.atoms.CLIPBOARD)?;
                    if owner.reply()?.owner != self.window {
                        *photo = None;
                    }
                }
                _ => {}
            }
            self.connection.flush()?;
        }
    }

    /// Far below what a server takes at once, as others have to wait meanwhile.
    fn part(&self) -> usize {
        (self.connection.maximum_request_bytes() / 2).min(1 << 20)
    }

    fn answer(
        &self,
        request: &SelectionRequestEvent,
        transfers: &mut Transfers,
    ) -> Result<(), Failure> {
        let connection = &self.connection;
        let window = request.requestor;
        // Old programs leave the choice of the property to the owner.
        let property = match request.property {
            NONE => request.target,
            property => property,
        };
        let photo = self.photo.lock().unwrap().clone();
        let mut answered = property;
        match photo {
            Some(_) if request.target == self.atoms.TARGETS => {
                let kinds = [self.atoms.TARGETS, self.atoms.PNG];
                let kind = AtomEnum::ATOM;
                connection.change_property32(PropMode::REPLACE, window, property, kind, &kinds)?;
            }
            Some(png) if request.target == self.atoms.PNG && png.len() <= self.part() => {
                let kind = self.atoms.PNG;
                connection.change_property8(PropMode::REPLACE, window, property, kind, &png)?;
            }
            Some(png) if request.target == self.atoms.PNG => {
                // The program deletes the property when it is ready for the next part.
                let events = EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY;
                let events = ChangeWindowAttributesAux::new().event_mask(events);
                connection.change_window_attributes(window, &events)?;
                let (kind, size) = (self.atoms.INCR, [png.len() as u32]);
                connection.change_property32(PropMode::REPLACE, window, property, kind, &size)?;
                transfers.insert((window, property), (png, 0));
            }
            _ => answered = NONE,
        }
        let event = SelectionNotifyEvent {
            response_type: x11rb::protocol::xproto::SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: window,
            selection: request.selection,
            target: request.target,
            property: answered,
        };
        connection.send_event(false, window, EventMask::NO_EVENT, event)?;
        Ok(())
    }

    fn send_part(&self, key: (Window, Atom), transfers: &mut Transfers) -> Result<(), Failure> {
        let Some((png, sent)) = transfers.get_mut(&key) else {
            return Ok(());
        };
        let end = png.len().min(*sent + self.part());
        // An empty part ends the transfer.
        let (part, kind) = (&png[*sent..end], self.atoms.PNG);
        self.connection
            .change_property8(PropMode::REPLACE, key.0, key.1, kind, part)?;
        *sent = end;
        if part.is_empty() {
            transfers.remove(&key);
        }
        Ok(())
    }
}

/// The clipboard that is open, or a new one.
fn open(held: &mut Option<Arc<Clipboard>>) -> Result<Arc<Clipboard>, Failure> {
    if let Some(clipboard) = held {
        return Ok(clipboard.clone());
    }
    let mut opened = Clipboard::open();
    // GNOME on Wayland starts its X server only when it is needed, and it refuses at first.
    for _ in 0..10 {
        if opened.is_ok() || std::env::var_os("DISPLAY").is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(300));
        opened = Clipboard::open();
    }
    let clipboard = opened?;
    *held = Some(clipboard.clone());
    let served = clipboard.clone();
    std::thread::spawn(move || {
        let _ = served.serve();
        // The next copy connects again.
        let mut held = CLIPBOARD.lock().unwrap();
        if held.as_ref().is_some_and(|held| Arc::ptr_eq(held, &served)) {
            *held = None;
        }
    });
    Ok(clipboard)
}

/// What the last copy of a test held.
#[cfg(feature = "self-test")]
pub(crate) static COPIED: Mutex<Option<RgbaImage>> = Mutex::new(None);

/// `wanted` is asked with the clipboard open, so that an older copy cannot land after a newer one.
pub(crate) fn copy(image: RgbaImage, wanted: impl Fn() -> bool) -> Result<(), String> {
    let failed = |error: Failure| {
        crate::say!(
            "無法使用剪貼簿（{error}）",
            "The clipboard cannot be used ({error})"
        )
    };
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Adaptive)
        .write_image(
            &image,
            image.width(),
            image.height(),
            ExtendedColorType::Rgba8,
        )
        .map_err(|error| error.to_string())?;
    #[cfg(feature = "self-test")]
    COPIED.lock().unwrap().replace(image.clone());
    drop(image);
    let mut held = CLIPBOARD.lock().unwrap();
    let clipboard = open(&mut held).map_err(failed)?;
    if !wanted() {
        return Ok(());
    }
    clipboard.offer(png).map_err(failed)
}
