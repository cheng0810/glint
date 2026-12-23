//! Opens File Explorer at a photo, with the file selected.
use crate::photo_info::display_path;
use std::{
    ffi::OsString,
    os::windows::{ffi::OsStringExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemWindowsDirectoryW(buffer: *mut u16, length: u32) -> u32;
}

fn argument(path: &Path) -> String {
    format!("/select,\"{}\"", display_path(path))
}

/// Asked of Windows, because a program found through the environment could be any program.
fn windows_folder() -> Result<PathBuf, String> {
    let mut buffer = [0; 260];
    // SAFETY: the length is that of the buffer.
    let length =
        unsafe { GetSystemWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if length == 0 || length > buffer.len() {
        return Err(
            crate::lang::tr("找不到 Windows 資料夾", "The Windows folder was not found").into(),
        );
    }
    Ok(OsString::from_wide(&buffer[..length]).into())
}

pub(crate) fn show(path: &Path) -> Result<(), String> {
    Command::new(windows_folder()?.join("explorer.exe"))
        .raw_arg(argument(path))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_is_in_the_windows_folder() {
        assert!(windows_folder().unwrap().join("explorer.exe").is_file());
    }

    #[test]
    fn paths_are_quoted_in_normal_notation() {
        assert_eq!(
            argument(Path::new(r"\\?\C:\我的 照片\a,b.jpg")),
            r#"/select,"C:\我的 照片\a,b.jpg""#
        );
    }
}
