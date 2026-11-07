//! Opens File Explorer at a photo, with the file selected.
use crate::photo_info::display_path;
use std::{os::windows::process::CommandExt, path::Path, path::PathBuf, process::Command};

fn argument(path: &Path) -> String {
    format!("/select,\"{}\"", display_path(path))
}

pub(crate) fn show(path: &Path) -> Result<(), String> {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Command::new(PathBuf::from(windows).join("explorer.exe"))
        .raw_arg(argument(path))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_quoted_in_normal_notation() {
        assert_eq!(
            argument(Path::new(r"\\?\C:\我的 照片\a,b.jpg")),
            r#"/select,"C:\我的 照片\a,b.jpg""#
        );
    }
}
