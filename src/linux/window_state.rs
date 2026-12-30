//! The monitors, and where settings are kept.
use super::x11;
use std::path::PathBuf;

/// The longer and the shorter side of the monitors, each the largest there is.
pub(crate) fn largest_monitor() -> (u32, u32) {
    let monitors = x11::display().map(|display| &display.monitors[..]);
    monitors
        .unwrap_or_default()
        .iter()
        .map(|monitor| (monitor.width, monitor.height))
        .map(|(width, height)| (width.max(height), width.min(height)))
        .reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)))
        // Only the first guess: a larger window gets every pixel of the photo soon after.
        .unwrap_or((3840, 2160))
}

/// The desktop decides where the window goes under Wayland.
pub(crate) fn is_on_monitor(x: i32, y: i32) -> bool {
    x11::on_wayland()
        || x11::display().is_some_and(|display| {
            let mut monitors = display.monitors.iter();
            monitors.any(|monitor| monitor.contains(x, y))
        })
}

pub(crate) fn settings_folder() -> Option<PathBuf> {
    let absolute = |name| {
        let folder = PathBuf::from(std::env::var_os(name)?);
        folder.is_absolute().then_some(folder)
    };
    let folder = absolute("XDG_CONFIG_HOME").or_else(|| Some(absolute("HOME")?.join(".config")))?;
    Some(folder.join("glint"))
}
