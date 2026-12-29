//! Copying to the clipboard, which Linux does not have yet.
use image::RgbaImage;

pub(crate) fn copy(_image: RgbaImage, _wanted: impl Fn() -> bool) -> Result<(), String> {
    Err(super::shell_actions::unsupported())
}
