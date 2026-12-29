//! The one connection to the X server that Glint opens itself, before the user interface has its
//! own. It speaks the protocol directly, so no library is loaded for it.
use std::sync::OnceLock;
use x11rb::{
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        xproto::{AtomEnum, ConnectionExt as _, ImageOrder, Window},
    },
    rust_connection::RustConnection,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Area {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Area {
    pub(crate) fn contains(self, x: i32, y: i32) -> bool {
        let inside = |at: i32, start: i32, length: u32| {
            (i64::from(start)..i64::from(start) + i64::from(length)).contains(&i64::from(at))
        };
        inside(x, self.x, self.width) && inside(y, self.y, self.height)
    }

    /// The part both cover, if there is any.
    pub(crate) fn overlap(self, other: Self) -> Option<Self> {
        let shared = |a: i32, a_length: u32, b: i32, b_length: u32| {
            let start = a.max(b);
            let end = (i64::from(a) + i64::from(a_length)).min(i64::from(b) + i64::from(b_length));
            let length = u32::try_from(end - i64::from(start)).ok()?;
            (length > 0).then_some((start, length))
        };
        let (x, width) = shared(self.x, self.width, other.x, other.width)?;
        let (y, height) = shared(self.y, self.height, other.y, other.height)?;
        Some(Self {
            x,
            y,
            width,
            height,
        })
    }
}

pub(crate) struct Monitor {
    pub(crate) area: Area,
    millimeters: (u32, u32),
}

pub(crate) struct Display {
    pub(crate) connection: RustConnection,
    pub(crate) screen: usize,
    pub(crate) monitors: Vec<Monitor>,
}

/// Nothing without an X server. Under Wayland this may be the one for older programs.
pub(crate) fn display() -> Option<&'static Display> {
    static DISPLAY: OnceLock<Option<Display>> = OnceLock::new();
    DISPLAY.get_or_init(Display::open).as_ref()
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
        let monitors = connection
            .randr_get_monitors(root, true)
            .ok()?
            .reply()
            .ok()?
            .monitors
            .iter()
            .map(|monitor| Monitor {
                area: Area {
                    x: monitor.x.into(),
                    y: monitor.y.into(),
                    width: monitor.width.into(),
                    height: monitor.height.into(),
                },
                millimeters: (monitor.width_in_millimeters, monitor.height_in_millimeters),
            })
            .collect();
        Some(Self {
            connection,
            screen,
            monitors,
        })
    }

    pub(crate) fn root(&self) -> Window {
        self.connection.setup().roots[self.screen].root
    }

    /// Whether 0RGB pixels of this computer can be sent as they are.
    pub(crate) fn takes_rgb(&self) -> bool {
        let setup = self.connection.setup();
        let screen = &setup.roots[self.screen];
        let order = if cfg!(target_endian = "little") {
            ImageOrder::LSB_FIRST
        } else {
            ImageOrder::MSB_FIRST
        };
        setup.image_byte_order == order
            && setup
                .pixmap_formats
                .iter()
                .any(|format| format.depth == screen.root_depth && format.bits_per_pixel == 32)
            && screen
                .allowed_depths
                .iter()
                .flat_map(|depth| &depth.visuals)
                .any(|visual| {
                    visual.visual_id == screen.root_visual
                        && (visual.red_mask, visual.green_mask, visual.blue_mask)
                            == (0xFF_0000, 0xFF00, 0xFF)
                })
    }

    pub(crate) fn pointer(&self) -> Option<(i32, i32)> {
        let reply = self.connection.query_pointer(self.root()).ok()?;
        let reply = reply.reply().ok()?;
        Some((reply.root_x.into(), reply.root_y.into()))
    }

    /// The desktop without panels.
    pub(crate) fn work_area(&self) -> Option<Area> {
        let connection = &self.connection;
        let name = connection.intern_atom(true, b"_NET_WORKAREA").ok()?;
        let name = name.reply().ok()?.atom;
        let reply = connection
            .get_property(false, self.root(), name, AtomEnum::CARDINAL, 0, 4)
            .ok()?
            .reply()
            .ok()?;
        let values: Vec<u32> = reply.value32()?.collect();
        let [x, y, width, height] = values[..] else {
            return None;
        };
        Some(Area {
            x: x as i32,
            y: y as i32,
            width,
            height,
        })
    }

    /// How large the user interface will be on this monitor, decided the way winit does it.
    pub(crate) fn scale(&self, monitor: &Monitor) -> f32 {
        let chosen = ["SLINT_SCALE_FACTOR", "WINIT_X11_SCALE_FACTOR"]
            .iter()
            .find_map(|name| std::env::var(name).ok()?.parse().ok());
        chosen
            .or_else(|| {
                let settings = x11rb::resource_manager::new_from_default(&self.connection).ok()?;
                let dpi: f32 = settings.get_value("Xft.dpi", "").ok()??;
                Some(dpi / 96.)
            })
            .filter(|scale| scale.is_finite() && *scale > 0.)
            .unwrap_or_else(|| {
                physical_scale(
                    (monitor.area.width, monitor.area.height),
                    monitor.millimeters,
                )
            })
    }
}

/// From the size of the pixels, in steps of a twelfth.
fn physical_scale(pixels: (u32, u32), millimeters: (u32, u32)) -> f32 {
    if millimeters.0 == 0 || millimeters.1 == 0 {
        return 1.;
    }
    let area = |(width, height): (u32, u32)| f64::from(width) * f64::from(height);
    let per_millimeter = (area(pixels) / area(millimeters)).sqrt();
    let scale = ((per_millimeter * (12. * 25.4 / 96.)).round() / 12.).max(1.);
    if scale <= 20. { scale as f32 } else { 1. }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Area = Area {
        x: -1920,
        y: 0,
        width: 1920,
        height: 1080,
    };

    #[test]
    fn areas_know_their_points_and_overlaps() {
        assert!(LEFT.contains(-1, 0) && LEFT.contains(-1920, 1079));
        assert!(!LEFT.contains(0, 0) && !LEFT.contains(-1, 1080));
        let work = Area {
            x: -1920,
            y: 32,
            width: 3840,
            height: 1048,
        };
        let expected = Area {
            x: -1920,
            y: 32,
            width: 1920,
            height: 1048,
        };
        assert_eq!(LEFT.overlap(work), Some(expected));
        assert_eq!(LEFT.overlap(Area { x: 0, ..LEFT }), None);
    }

    #[test]
    fn dense_monitors_are_scaled_and_unknown_sizes_are_not() {
        assert_eq!(physical_scale((1920, 1080), (509, 286)), 1.);
        assert_eq!(physical_scale((3840, 2160), (344, 194)), 2.9166667);
        assert_eq!(physical_scale((3840, 2160), (0, 0)), 1.);
    }
}
