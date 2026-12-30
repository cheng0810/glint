//! The one connection to the X server that Glint opens itself, before the user interface has its
//! own. It speaks the protocol directly, so no library is loaded for it.
use slint::winit_030::winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use std::sync::OnceLock;
#[cfg(feature = "self-test")]
use x11rb::{
    NONE,
    protocol::{
        xproto::{
            BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
            MOTION_NOTIFY_EVENT,
        },
        xtest::ConnectionExt as _,
    },
};
use x11rb::{
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        xproto::{AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, PropMode},
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

pub(crate) struct Monitor {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Monitor {
    pub(crate) fn contains(&self, x: i32, y: i32) -> bool {
        let inside = |at: i32, start: i32, length: u32| {
            (i64::from(start)..i64::from(start) + i64::from(length)).contains(&i64::from(at))
        };
        inside(x, self.x, self.width) && inside(y, self.y, self.height)
    }
}

pub(crate) struct Display {
    connection: RustConnection,
    root: u32,
    pub(crate) monitors: Vec<Monitor>,
}

/// Nothing under Wayland, where an X server may start only when asked and knows little of Glint.
pub(crate) fn display() -> Option<&'static Display> {
    static DISPLAY: OnceLock<Option<Display>> = OnceLock::new();
    let open = || (!on_wayland()).then(Display::open).flatten();
    DISPLAY.get_or_init(open).as_ref()
}

/// What the X server calls a window. Nothing under Wayland.
pub(crate) fn number(window: &Window) -> Option<u32> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok(),
        _ => None,
    }
}

/// Glint's own window is then not one of the X server, and nobody may choose its position.
pub(crate) fn on_wayland() -> bool {
    ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

impl Display {
    fn open() -> Option<Self> {
        let (connection, screen) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots[screen].root;
        let reply = connection.randr_get_monitors(root, true).ok()?;
        let monitors = reply.reply().ok()?.monitors;
        let monitors = monitors
            .iter()
            .map(|monitor| Monitor {
                x: monitor.x.into(),
                y: monitor.y.into(),
                width: monitor.width.into(),
                height: monitor.height.into(),
            })
            .collect();
        Some(Self {
            connection,
            root,
            monitors,
        })
    }

    fn atom(&self, name: &str) -> Option<u32> {
        let reply = self.connection.intern_atom(false, name.as_bytes()).ok()?;
        Some(reply.reply().ok()?.atom)
    }

    /// Sets atoms as a property of the window. The server has them once this returns.
    fn describe(&self, window: u32, mode: PropMode, name: &str, values: &[&str]) -> Option<()> {
        let property = self.atom(name)?;
        let values: Option<Vec<_>> = values.iter().map(|value| self.atom(value)).collect();
        let sent =
            self.connection
                .change_property32(mode, window, property, AtomEnum::ATOM, &values?);
        sent.ok()?.check().ok()
    }

    /// What kind of window the desktop takes it for, such as `NORMAL`.
    pub(crate) fn set_kind(&self, window: u32, kind: &str) -> Option<()> {
        let kind = format!("_NET_WM_WINDOW_TYPE_{kind}");
        self.describe(window, PropMode::REPLACE, "_NET_WM_WINDOW_TYPE", &[&kind])
    }

    /// Has a window that is not open yet open maximized.
    pub(crate) fn open_maximized(&self, window: u32) -> Option<()> {
        let states = [
            "_NET_WM_STATE_MAXIMIZED_VERT",
            "_NET_WM_STATE_MAXIMIZED_HORZ",
        ];
        self.describe(window, PropMode::APPEND, "_NET_WM_STATE", &states)
    }

    /// The window that has the keyboard, on any desktop that tells.
    pub(crate) fn active(&self) -> Option<u32> {
        let property = self.atom("_NET_ACTIVE_WINDOW")?;
        let kind = AtomEnum::WINDOW;
        let reply = self
            .connection
            .get_property(false, self.root, property, kind, 0, 1);
        reply.ok()?.reply().ok()?.value32()?.next()
    }

    /// Asks the desktop for the keyboard.
    pub(crate) fn activate(&self, window: u32) -> Option<()> {
        let message = self.atom("_NET_ACTIVE_WINDOW")?;
        let event = ClientMessageEvent::new(32, window, message, [1, 0, 0, 0, 0]);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let sent = self.connection.send_event(false, self.root, mask, event);
        sent.ok()?.check().ok()
    }

    /// Asks the desktop to open its menu of the window where the pointer is.
    pub(crate) fn show_window_menu(&self, window: u32) -> Option<()> {
        // The pointer that every X server has.
        const POINTER: u32 = 2;
        let message = self.atom("_GTK_SHOW_WINDOW_MENU")?;
        let (x, y) = self.pointer()?;
        let data = [POINTER, x as u32, y as u32, 0, 0];
        let event = ClientMessageEvent::new(32, window, message, data);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let sent = self.connection.send_event(false, self.root, mask, event);
        sent.ok()?.check().ok()
    }

    /// Asks the desktop to maximize the window, as its own buttons do.
    #[cfg(feature = "self-test")]
    pub(crate) fn maximize(&self, window: u32) -> Option<()> {
        let message = self.atom("_NET_WM_STATE")?;
        let vertical = self.atom("_NET_WM_STATE_MAXIMIZED_VERT")?;
        let horizontal = self.atom("_NET_WM_STATE_MAXIMIZED_HORZ")?;
        let event = ClientMessageEvent::new(32, window, message, [1, vertical, horizontal, 2, 0]);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let sent = self.connection.send_event(false, self.root, mask, event);
        sent.ok()?.check().ok()
    }

    /// Moves a key of the keyboard, for the window that has it.
    #[cfg(feature = "self-test")]
    pub(crate) fn fake_key(&self, key: u8, down: bool) -> Option<()> {
        let kind = if down {
            KEY_PRESS_EVENT
        } else {
            KEY_RELEASE_EVENT
        };
        self.fake(kind, key, NONE, (0, 0))
    }

    /// Clicks at a point of the window.
    #[cfg(feature = "self-test")]
    pub(crate) fn fake_click(&self, window: u32, point: (i16, i16), button: u8) -> Option<()> {
        let place = self
            .connection
            .translate_coordinates(window, self.root, point.0, point.1);
        let place = place.ok()?.reply().ok()?;
        let point = (place.dst_x, place.dst_y);
        self.fake(MOTION_NOTIFY_EVENT, 0, self.root, point)?;
        self.fake(BUTTON_PRESS_EVENT, button, NONE, (0, 0))?;
        self.fake(BUTTON_RELEASE_EVENT, button, NONE, (0, 0))
    }

    #[cfg(feature = "self-test")]
    fn fake(&self, kind: u8, detail: u8, root: u32, point: (i16, i16)) -> Option<()> {
        let sent = self
            .connection
            .xtest_fake_input(kind, detail, 0, root, point.0, point.1, 0);
        sent.ok()?.check().ok()
    }

    pub(crate) fn pointer(&self) -> Option<(i32, i32)> {
        let reply = self.connection.query_pointer(self.root).ok()?;
        let reply = reply.reply().ok()?;
        Some((reply.root_x.into(), reply.root_y.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_monitor_knows_its_points() {
        let left = Monitor {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1080,
        };
        assert!(left.contains(-1, 0) && left.contains(-1920, 1079));
        assert!(!left.contains(0, 0) && !left.contains(-1, 1080));
    }
}
