//! Glint for Linux does not look for new versions yet, so it never goes online.
use super::shell_actions::unsupported;

pub(crate) fn redirect(_host: &str, _path: &str) -> Result<Option<String>, String> {
    Err(unsupported())
}

pub(crate) fn download(
    _host: &str,
    _path: &str,
    _limit: usize,
    _progress: impl FnMut(f32) -> bool,
) -> Result<Vec<u8>, String> {
    Err(unsupported())
}

pub(crate) fn sha256(_bytes: &[u8]) -> Result<String, String> {
    Err(unsupported())
}
