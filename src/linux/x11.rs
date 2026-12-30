//! The one connection to the X server that Glint opens itself, before the user interface has its
//! own. It speaks the protocol directly, so no library is loaded for it.
use std::sync::OnceLock;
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
