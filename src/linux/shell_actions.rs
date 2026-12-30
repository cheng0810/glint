//! Hands photos and pages to the desktop.
use crate::linux::portal::{self, Named, named};
use std::{ffi::OsStr, fs::File, path::Path, process::Command};
use zbus::zvariant::Fd;

pub(crate) fn unsupported() -> String {
    crate::lang::tr(
        "Linux 版尚未支援這項功能",
        "Glint for Linux cannot do this yet",
    )
    .into()
}

/// Opens a file, folder or address with the program chosen for it.
pub(crate) fn open(target: &OsStr) -> Result<(), String> {
    let mut program = Command::new("xdg-open")
        .arg(target)
        .spawn()
        .map_err(|error| format!("xdg-open: {error}"))?;
    // Collected when it ends, which may be only when the program it started does.
    std::thread::spawn(move || program.wait());
    Ok(())
}

pub(crate) fn open_page(address: &str) -> Result<(), String> {
    open(OsStr::new(address))
}

pub(crate) fn animations_shown() -> bool {
    crate::linux::motion::shown()
}

/// Hands a file to a dialog of the desktop. Says whether the user went through with it.
fn hand(interface: &str, method: &str, path: &Path, options: Named) -> Result<bool, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let body = |window, options| (window, Fd::from(&file), options);
    portal::ask(interface, method, options, body).map(|answer| answer.is_some())
}

fn unless_cancelled(done: bool) -> Result<(), String> {
    done.then_some(())
        .ok_or_else(|| crate::recycle::cancelled().into())
}

/// Lets the user pick a program to open this one file.
pub fn open_with(path: &Path) -> Result<(), String> {
    let options = named([("ask", true.into())]);
    hand("org.freedesktop.portal.OpenURI", "OpenFile", path, options).map(|_| ())
}

/// The desktop shows the picture first. Without that it asks once for a permission, and a refusal
/// would last.
pub fn set_wallpaper(path: &Path) -> Result<(), String> {
    let options = named([
        ("show-preview", true.into()),
        ("set-on", "background".into()),
    ]);
    let interface = "org.freedesktop.portal.Wallpaper";
    unless_cancelled(hand(interface, "SetWallpaperFile", path, options)?)
}

/// The desktop prints PDF alone, which `print` makes of a JPEG.
pub fn windows_prints(extension: &str) -> bool {
    extension == "jpg"
}

pub fn wait_for_windows() {}

pub fn print(path: &Path) -> Result<(), String> {
    unless_cancelled(crate::linux::print::print(path)?)
}

/// Matters only for replacing Glint's files by its own installer, which Linux does not have.
pub(crate) fn runs_elsewhere(_program: &Path) -> bool {
    false
}

pub(crate) fn opens_with(_extension: &str, _program: &Path) -> bool {
    false
}

pub(crate) fn windows_build() -> u32 {
    0
}
