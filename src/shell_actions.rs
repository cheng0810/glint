//! Hands a photo to Windows: the "Open with" chooser, the desktop picture and photo printing.
//! Each function may block and expects a thread of its own.
use std::{
    ffi::{OsStr, OsString, c_void},
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr,
    time::{Duration, Instant},
};

const OAIF_EXEC: u32 = 0x4;
const OAIF_HIDE_REGISTRATION: u32 = 0x20;
/// Runs the choice once, and never offers to make it the default program.
const OPEN_WITH_FLAGS: u32 = OAIF_EXEC | OAIF_HIDE_REGISTRATION;
/// `HRESULT_FROM_WIN32(ERROR_CANCELLED)`
const CANCELLED: i32 = 0x8007_04C7_u32 as i32;

const SPI_SETDESKWALLPAPER: u32 = 0x14;
const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
const SPIF_UPDATEINIFILE: u32 = 0x1;
const SPIF_SENDCHANGE: u32 = 0x2;

const SEE_MASK_NOASYNC: u32 = 0x100;
const SEE_MASK_FLAG_NO_UI: u32 = 0x400;
const SW_SHOWNORMAL: i32 = 1;
const ASSOCSTR_COMMAND: u32 = 1;
const ASSOCSTR_EXECUTABLE: u32 = 2;
/// Part of every command Windows itself registers for printing pictures.
const WINDOWS_PRINTING: &str = "photoviewer.dll";
/// How long the print dialog may take to appear, or to bring up its next window.
const DIALOG_GAP: Duration = Duration::from_secs(10);
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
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
#[link(name = "kernel32")]
unsafe extern "system" {
    fn K32EnumProcesses(ids: *mut u32, size: u32, written: *mut u32) -> i32;
    fn OpenProcess(access: u32, inherit: i32, id: u32) -> *mut c_void;
    fn QueryFullProcessImageNameW(
        process: *mut c_void,
        flags: u32,
        text: *mut u16,
        length: *mut u32,
    ) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, model: u32) -> i32;
    fn CoUninitialize();
}
#[link(name = "user32")]
unsafe extern "system" {
    fn SystemParametersInfoW(action: u32, value: u32, data: *mut c_void, flags: u32) -> i32;
    fn EnumWindows(each: extern "system" fn(*mut c_void, isize) -> i32, data: isize) -> i32;
    fn IsWindowVisible(window: *mut c_void) -> i32;
    fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
}
#[link(name = "shlwapi")]
unsafe extern "system" {
    fn AssocQueryStringW(
        flags: u32,
        kind: u32,
        association: *const u16,
        verb: *const u16,
        text: *mut u16,
        length: *mut u32,
    ) -> i32;
}

#[repr(C)]
struct VersionInfo {
    size: u32,
    major: u32,
    minor: u32,
    build: u32,
    platform: u32,
    service_pack: [u16; 128],
}
#[link(name = "ntdll")]
unsafe extern "system" {
    fn RtlGetVersion(info: *mut VersionInfo) -> i32;
}

/// COM on this thread, which shell dialogs need.
struct Apartment;

impl Apartment {
    fn enter() -> Result<Self, String> {
        let model = COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE;
        // SAFETY: the reserved argument is null as required.
        let code = unsafe { CoInitializeEx(ptr::null_mut(), model) };
        if code < 0 {
            return Err(crate::say!("錯誤碼 {code:#x}", "Error code {code:#x}"));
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

/// Opens a web page in the default browser.
pub(crate) fn open_page(address: &str) -> Result<(), String> {
    let _apartment = Apartment::enter()?;
    let file = wide(address);
    execute(&wide("open"), &file)
}

/// Whether Windows is set to show animations.
pub(crate) fn animations_shown() -> bool {
    let mut shown = 1i32;
    let place = (&raw mut shown).cast();
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, place, 0) };
    shown != 0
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
        code if code < 0 => Err(crate::say!("錯誤碼 {code:#x}", "Error code {code:#x}")),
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

/// The build number of Windows, 22000 or more for Windows 11.
pub(crate) fn windows_build() -> u32 {
    let mut info = VersionInfo {
        size: size_of::<VersionInfo>() as u32,
        major: 0,
        minor: 0,
        build: 0,
        platform: 0,
        service_pack: [0; 128],
    };
    // SAFETY: `info` has the size it states.
    unsafe { RtlGetVersion(&mut info) };
    info.build
}

/// Whether a double click on a file with this extension starts `program`.
pub(crate) fn opens_with(extension: &str, program: &Path) -> bool {
    let default = association(extension, "open", ASSOCSTR_EXECUTABLE)
        .and_then(|default| Path::new(&default).canonicalize().ok());
    default.is_some() && default == program.canonicalize().ok()
}

/// Whether printing a file with this extension opens the dialog of Windows. A default program that
/// registers its own printing comes first, and may print without asking.
pub fn windows_prints(extension: &str) -> bool {
    association(extension, "print", ASSOCSTR_COMMAND)
        .is_some_and(|command| command.to_lowercase().contains(WINDOWS_PRINTING))
}

/// What Windows would run for files with this extension.
fn association(extension: &str, verb: &str, kind: u32) -> Option<String> {
    let (association, verb) = (wide(&format!(".{extension}")), wide(verb));
    let mut text = [0_u16; 1024];
    let mut length = text.len() as u32;
    // SAFETY: both texts are null terminated, and `length` is the size of `text`.
    let code = unsafe {
        AssocQueryStringW(
            0,
            kind,
            association.as_ptr(),
            verb.as_ptr(),
            text.as_mut_ptr(),
            &mut length,
        )
    };
    let end = text.iter().position(|unit| *unit == 0).unwrap_or(0);
    (code == 0).then(|| String::from_utf16_lossy(&text[..end]))
}

extern "system" fn note_visible_window(window: *mut c_void, found: isize) -> i32 {
    let mut process = 0;
    // SAFETY: Windows passes a window, and `found` is the bool of the caller below.
    unsafe {
        GetWindowThreadProcessId(window, &mut process);
        if process == std::process::id() && IsWindowVisible(window) != 0 {
            *(found as *mut bool) = true;
            return 0;
        }
    }
    1
}

/// Whether another process of this user runs from the same file.
pub(crate) fn runs_elsewhere(program: &Path) -> bool {
    let mut ids = vec![0_u32; 4096];
    let mut written = 0;
    let size = size_of_val(ids.as_slice()) as u32;
    // SAFETY: `size` is the length of `ids` in bytes.
    if unsafe { K32EnumProcesses(ids.as_mut_ptr(), size, &mut written) } == 0 {
        return false;
    }
    ids.truncate(written as usize / size_of::<u32>());
    let own = std::process::id();
    ids.into_iter()
        .filter(|id| *id != 0 && *id != own)
        .filter_map(program_of)
        .any(|other| other.as_os_str().eq_ignore_ascii_case(program))
}

/// The file a process runs from. Those of other users and of Windows cannot be asked.
fn program_of(process: u32) -> Option<PathBuf> {
    let mut text = [0_u16; 1024];
    let mut length = text.len() as u32;
    // SAFETY: `length` is the size of `text`, and the handle is closed before returning.
    let found = unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return None;
        }
        let found = QueryFullProcessImageNameW(handle, 0, text.as_mut_ptr(), &mut length);
        CloseHandle(handle);
        found
    };
    (found != 0).then(|| OsString::from_wide(&text[..length as usize]).into())
}

/// Waits until this process has shown no window for a while.
pub fn wait_for_windows() {
    let mut last_seen = Instant::now();
    while last_seen.elapsed() < DIALOG_GAP {
        std::thread::sleep(Duration::from_millis(250));
        let mut found = false;
        // SAFETY: `found` outlives the call, which finishes before it returns.
        unsafe { EnumWindows(note_visible_window, &raw mut found as isize) };
        if found {
            last_seen = Instant::now();
        }
    }
}

/// Opens the "Print Pictures" dialog of Windows, which prints only when the user says so. It runs
/// inside this process and after this call. Check `windows_prints` first.
pub fn print(path: &Path) -> Result<(), String> {
    let _apartment = Apartment::enter()?;
    execute(&wide("print"), &shell_path(path))
}

/// Both texts must end with a zero.
fn execute(verb: &[u16], file: &[u16]) -> Result<(), String> {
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
