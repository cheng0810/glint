//! Hands photos and pages to the desktop.
use crate::linux::portal;
use std::{ffi::OsStr, path::Path, process::Command};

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
    true
}

/// Lets the user pick a program to open this one file.
pub fn open_with(path: &Path) -> Result<(), String> {
    let options = [("ask", true.into())];
    portal::ask("org.freedesktop.portal.OpenURI", "OpenFile", path, &options).map(|_| ())
}

/// The desktop shows the picture first. Without that it asks once for a permission, and a refusal
/// would last.
pub fn set_wallpaper(path: &Path) -> Result<(), String> {
    let options = [
        ("show-preview", true.into()),
        ("set-on", "background".into()),
    ];
    let interface = "org.freedesktop.portal.Wallpaper";
    let set = portal::ask(interface, "SetWallpaperFile", path, &options)?;
    set.then_some(())
        .ok_or_else(|| crate::recycle::cancelled().into())
}

/// The dialog is one of Windows.
pub fn windows_prints(_extension: &str) -> bool {
    false
}

pub fn wait_for_windows() {}

pub fn print(_path: &Path) -> Result<(), String> {
    Err(unsupported())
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
