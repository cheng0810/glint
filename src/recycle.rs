//! Sends a photo to the Recycle Bin, where it can still be restored.
use std::{
    ffi::{OsStr, c_void},
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr,
};

const FO_DELETE: u32 = 3;
const FOF_SILENT: u16 = 0x4;
const FOF_NOCONFIRMATION: u16 = 0x10;
const FOF_ALLOWUNDO: u16 = 0x40;
/// Asks first when a drive has no Recycle Bin, so nothing is destroyed without a warning.
const FOF_WANTNUKEWARNING: u16 = 0x4000;

#[repr(C)]
struct FileOperation {
    window: *mut c_void,
    function: u32,
    from: *const u16,
    to: *const u16,
    flags: u16,
    aborted: i32,
    name_mappings: *mut c_void,
    progress_title: *const u16,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHFileOperationW(operation: *mut FileOperation) -> i32;
}

/// The shell does not accept the `\\?\` form that `canonicalize` returns.
fn shell_path(path: &Path) -> Vec<u16> {
    let text = path.as_os_str().to_string_lossy();
    let plain = if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else {
        text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
    };
    // The operation takes a list of paths that ends with an empty one.
    OsStr::new(&plain).encode_wide().chain([0, 0]).collect()
}

pub fn send(path: &Path) -> Result<(), String> {
    let from = shell_path(path);
    let mut operation = FileOperation {
        window: ptr::null_mut(),
        function: FO_DELETE,
        from: from.as_ptr(),
        to: ptr::null(),
        flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_WANTNUKEWARNING,
        aborted: 0,
        name_mappings: ptr::null_mut(),
        progress_title: ptr::null(),
    };
    // SAFETY: `from` is double-null terminated and outlives the call.
    let code = unsafe { SHFileOperationW(&mut operation) };
    if operation.aborted != 0 {
        return Err("已取消".into());
    }
    if code != 0 {
        return Err(format!("錯誤碼 {code:#x}"));
    }
    if path.exists() {
        return Err("檔案仍然存在".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_paths_drop_the_extended_prefix_and_end_the_list() {
        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0, 0]).collect() };
        assert_eq!(
            shell_path(Path::new(r"\\?\C:\照片\a.jpg")),
            wide(r"C:\照片\a.jpg")
        );
        assert_eq!(
            shell_path(Path::new(r"\\?\UNC\server\share\a.jpg")),
            wide(r"\\server\share\a.jpg")
        );
        assert_eq!(shell_path(Path::new(r"C:\a.jpg")), wide(r"C:\a.jpg"));
    }

    #[test]
    #[ignore = "puts a small file in the real Recycle Bin"]
    fn a_real_file_leaves_its_folder() {
        let path = std::env::current_dir()
            .unwrap()
            .join("test-output")
            .join(format!("glint-recycle-test-{}.txt", std::process::id()));
        std::fs::write(&path, "recycle test").unwrap();
        send(&path.canonicalize().unwrap()).unwrap();
        assert!(!path.exists());
    }
}
