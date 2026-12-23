//! Hands a photo to Windows: the "Open with" chooser, the desktop picture and photo printing.
//! Each function may block and expects a thread of its own.
use std::{
    ffi::{OsStr, c_void},
    io,
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr,
};

const OAIF_EXEC: u32 = 0x4;
const OAIF_HIDE_REGISTRATION: u32 = 0x20;
/// Runs the choice once, and never offers to make it the default program.
const OPEN_WITH_FLAGS: u32 = OAIF_EXEC | OAIF_HIDE_REGISTRATION;
/// `HRESULT_FROM_WIN32(ERROR_CANCELLED)`
const CANCELLED: i32 = 0x8007_04C7_u32 as i32;

const SPI_SETDESKWALLPAPER: u32 = 0x14;
const SPIF_UPDATEINIFILE: u32 = 0x1;
const SPIF_SENDCHANGE: u32 = 0x2;

const SEE_MASK_NOASYNC: u32 = 0x100;
const SEE_MASK_FLAG_NO_UI: u32 = 0x400;
const SW_SHOWNORMAL: i32 = 1;
const COINIT_APARTMENTTHREADED: u32 = 0x2;
const COINIT_DISABLE_OLE1DDE: u32 = 0x4;

#[repr(C)]
struct OpenAsInfo {
    file: *const u16,
    class: *const u16,
    flags: u32,
}

#[repr(C)]
struct ShellExecuteInfo {
    size: u32,
    mask: u32,
    window: *mut c_void,
    verb: *const u16,
    file: *const u16,
    parameters: *const u16,
    directory: *const u16,
    show: i32,
    instance: *mut c_void,
    id_list: *mut c_void,
    class: *const u16,
    class_key: *mut c_void,
    hot_key: u32,
    icon: *mut c_void,
    process: *mut c_void,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHOpenWithDialog(parent: *mut c_void, info: *const OpenAsInfo) -> i32;
    fn ShellExecuteExW(info: *mut ShellExecuteInfo) -> i32;
}
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, model: u32) -> i32;
    fn CoUninitialize();
}
#[link(name = "user32")]
unsafe extern "system" {
    fn SystemParametersInfoW(action: u32, value: u32, data: *mut c_void, flags: u32) -> i32;
}

/// COM on this thread, which shell dialogs need.
struct Apartment;

impl Apartment {
    fn enter() -> Result<Self, String> {
        let model = COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE;
        // SAFETY: the reserved argument is null as required.
        let code = unsafe { CoInitializeEx(ptr::null_mut(), model) };
        if code < 0 {
            return Err(format!("錯誤碼 {code:#x}"));
        }
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: pairs with the successful call in `enter`, on the same thread.
        unsafe { CoUninitialize() };
    }
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain([0]).collect()
}

/// The shell does not accept the `\\?\` form that `canonicalize` returns.
fn shell_path(path: &Path) -> Vec<u16> {
    let text = path.as_os_str().to_string_lossy();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => wide(&format!(r"\\{share}")),
        None => wide(text.strip_prefix(r"\\?\").unwrap_or(&text)),
    }
}

/// Lets the user pick a program to open this one file, without changing the default program.
pub fn open_with(path: &Path) -> Result<(), String> {
    let _apartment = Apartment::enter()?;
    let file = shell_path(path);
    let info = OpenAsInfo {
        file: file.as_ptr(),
        class: ptr::null(),
        flags: OPEN_WITH_FLAGS,
    };
    // SAFETY: `info` and the null-terminated path it points to outlive the call.
    match unsafe { SHOpenWithDialog(ptr::null_mut(), &info) } {
        CANCELLED => Ok(()),
        code if code < 0 => Err(format!("錯誤碼 {code:#x}")),
        _ => Ok(()),
    }
}

/// Makes a JPEG, PNG or BMP file the desktop picture. Windows may read the file again later.
pub fn set_wallpaper(path: &Path) -> Result<(), String> {
    let mut file = shell_path(path);
    // SAFETY: `file` is null terminated and outlives the call.
    let done = unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            file.as_mut_ptr().cast(),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error().to_string());
    }
    Ok(())
}

/// Opens the "Print Pictures" dialog of Windows, which prints only when the user says so.
///
/// Windows registers the verb for all images, so it works although Glint, which may be the default
/// program for the file, has none.
pub fn print(path: &Path) -> Result<(), String> {
    let _apartment = Apartment::enter()?;
    let (verb, file) = (wide("print"), shell_path(path));
    let mut info = ShellExecuteInfo {
        size: size_of::<ShellExecuteInfo>() as u32,
        mask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        window: ptr::null_mut(),
        verb: verb.as_ptr(),
        file: file.as_ptr(),
        parameters: ptr::null(),
        directory: ptr::null(),
        show: SW_SHOWNORMAL,
        instance: ptr::null_mut(),
        id_list: ptr::null_mut(),
        class: ptr::null(),
        class_key: ptr::null_mut(),
        hot_key: 0,
        icon: ptr::null_mut(),
        process: ptr::null_mut(),
    };
    // SAFETY: `info` and the null-terminated texts it points to outlive the call.
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err(io::Error::last_os_error().to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_paths_drop_the_extended_prefix() {
        for (path, expected) in [
            (r"\\?\C:\我的 照片\a b.jpg", r"C:\我的 照片\a b.jpg"),
            (r"\\?\UNC\server\share\a.jpg", r"\\server\share\a.jpg"),
            (r"C:\a.jpg", r"C:\a.jpg"),
        ] {
            assert_eq!(shell_path(Path::new(path)), wide(expected));
        }
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn layouts_match_windows() {
        assert_eq!(size_of::<OpenAsInfo>(), 24);
        assert_eq!(size_of::<ShellExecuteInfo>(), 112);
    }
}
