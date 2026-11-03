//! Supported input formats shared by scanning, opening and file information.
use std::path::Path;
pub(crate) fn name(path: &Path) -> Option<&'static str> {
    match path
        .extension()?
        .to_string_lossy()
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => Some("JPEG"),
        "png" => Some("PNG"),
        "webp" => Some("WebP"),
        "bmp" => Some("BMP"),
        "gif" => Some("GIF"),
        "tif" | "tiff" => Some("TIFF"),
        "heic" => Some("HEIC"),
        "heif" => Some("HEIF"),
        _ => None,
    }
}
pub(crate) fn is_heif(path: &Path) -> bool {
    matches!(name(path), Some("HEIC" | "HEIF"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extensions_and_aliases_are_case_insensitive() {
        for extension in [
            "JPG", "jpeg", "PNG", "WebP", "BMP", "GIF", "TIF", "tiff", "HEIC", "heif",
        ] {
            assert!(name(Path::new(&format!("照片.{extension}"))).is_some());
        }
        assert!(name(Path::new("photo.txt")).is_none());
        assert!(name(Path::new("photo")).is_none());
    }
}
