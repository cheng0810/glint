//! The one connection to the X server that Glint opens itself, before the user interface has its
//! own. It speaks the protocol directly, so no library is loaded for it.
use std::sync::OnceLock;
use x11rb::{
    connection::Connection,
    protocol::{randr::ConnectionExt as _, xproto::ConnectionExt as _},
    rust_connection::RustConnection,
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
