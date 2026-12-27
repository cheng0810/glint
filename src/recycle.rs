//! Sends a photo to the Recycle Bin, and brings back exactly that one.
use std::{
    ffi::{OsStr, OsString, c_void},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr,
    time::{Duration, SystemTime},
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
    fn SHUpdateRecycleBinIcon();
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetVolumePathNameW(path: *const u16, volume: *mut u16, length: u32) -> i32;
    fn MoveFileW(from: *const u16, to: *const u16) -> i32;
}

/// A photo in the Recycle Bin, with what it takes to find it there again.
pub struct Recycled {
    /// Where it returns to. Follows its folder when that is renamed.
    pub target: PathBuf,
    /// Its old path in the spellings the Recycle Bin may have recorded.
    originals: Vec<String>,
    /// When it was deleted, which tells it from other files deleted at the same path.
    began: SystemTime,
    ended: SystemTime,
}

#[derive(Debug, PartialEq)]
pub enum RestoreError {
    /// No longer in the Recycle Bin, or never was.
    Gone,
    /// Still there, so another try may work.
    Failed(String),
}

/// The shell does not accept the `\\?\` form that `canonicalize` returns.
fn plain(path: &Path) -> String {
    let text = path.as_os_str().to_string_lossy();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else {
        text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
    }
}

fn shell_path(path: &Path) -> Vec<u16> {
    // The operation takes a list of paths that ends with an empty one.
    OsStr::new(&plain(path))
        .encode_wide()
        .chain([0, 0])
        .collect()
}

/// What `send` answers when its question about a drive without a Recycle Bin was refused.
pub fn cancelled() -> &'static str {
    crate::lang::tr("已取消", "Cancelled")
}

pub fn send(path: &Path) -> Result<Recycled, String> {
    let mut originals = vec![plain(path).to_lowercase()];
    // Only the folder is resolved: a linked file is itself what gets deleted.
    if let (Some(Ok(folder)), Some(name)) =
        (path.parent().map(Path::canonicalize), path.file_name())
    {
        originals.push(plain(&folder.join(name)).to_lowercase());
    }
    let began = SystemTime::now();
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
        return Err(cancelled().into());
    }
    if code != 0 {
        return Err(crate::say!("錯誤碼 {code:#x}", "Error code {code:#x}"));
    }
    if path.exists() {
        return Err(crate::lang::tr("檔案仍然存在", "The file is still there").into());
    }
    Ok(Recycled {
        target: path.to_path_buf(),
        originals,
        began,
        ended: SystemTime::now(),
    })
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// The original path in a `$I` record, which the Recycle Bin keeps beside each `$R` file.
fn recorded_path(record: &[u8]) -> Option<String> {
    let text = match u64::from_le_bytes(record.get(..8)?.try_into().ok()?) {
        1 => record.get(24..)?,
        // Windows 10 and later store the length first.
        2 => record.get(28..)?,
        _ => return None,
    };
    let units: Vec<u16> = text
        .chunks_exact(2)
        .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

/// The `$R` file and its `$I` record.
fn find(recycled: &Recycled) -> Option<(PathBuf, PathBuf)> {
    // Windows builds these paths from the drive, so the folder may be gone by now.
    let mut volume = [0u16; 1024];
    let path = wide(&recycled.target);
    // SAFETY: `path` is null terminated and `volume` is as long as stated.
    if unsafe { GetVolumePathNameW(path.as_ptr(), volume.as_mut_ptr(), volume.len() as u32) } == 0 {
        return None;
    }
    let length = volume.iter().position(|unit| *unit == 0)?;
    let bin = PathBuf::from(OsString::from_wide(&volume[..length])).join("$Recycle.Bin");
    // Some file systems keep times to two seconds.
    let slack = Duration::from_secs(2);
    let deleted = recycled.began.checked_sub(slack)?..=recycled.ended.checked_add(slack)?;
    let mut newest: Option<(SystemTime, PathBuf, PathBuf)> = None;
    // One folder per Windows account. Those of others cannot be read.
    for account in std::fs::read_dir(bin).ok()?.flatten() {
        let Ok(entries) = std::fs::read_dir(account.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_prefix("$I") else {
                continue;
            };
            let Ok(time) = entry.metadata().and_then(|data| data.modified()) else {
                continue;
            };
            if !deleted.contains(&time) || newest.as_ref().is_some_and(|(best, ..)| *best > time) {
                continue;
            }
            let record = entry.path();
            let photo = record.with_file_name(format!("$R{id}"));
            let matches = std::fs::read(&record)
                .ok()
                .and_then(|bytes| recorded_path(&bytes))
                .is_some_and(|path| {
                    recycled
                        .originals
                        .contains(&plain(Path::new(&path)).to_lowercase())
                });
            if matches && photo.is_file() {
                newest = Some((time, photo, record));
            }
        }
    }
    newest.map(|(_, photo, record)| (photo, record))
}

/// Moves the photo back. It never replaces a file that took its place.
pub fn restore(recycled: &Recycled) -> Result<(), RestoreError> {
    let (photo, record) = find(recycled).ok_or(RestoreError::Gone)?;
    let (from, to) = (wide(&photo), wide(&recycled.target));
    // SAFETY: both paths are null terminated and outlive the call.
    if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
        let error = std::io::Error::last_os_error();
        return Err(RestoreError::Failed(match error.kind() {
            std::io::ErrorKind::AlreadyExists => crate::lang::tr(
                "原位置已有同名檔案",
                "Its old place has a file of the same name",
            )
            .into(),
            std::io::ErrorKind::NotFound => {
                crate::lang::tr("原本的資料夾已不存在", "Its folder no longer exists").into()
            }
            _ => error.to_string(),
        }));
    }
    // The photo is back. A leftover record names nothing, and Windows ignores it.
    let _ = std::fs::remove_file(record);
    // SAFETY: takes no arguments.
    unsafe { SHUpdateRecycleBinIcon() };
    Ok(())
}

/// Stands in for the Recycle Bin in GUI tests, which must not touch the real one.
#[cfg(feature = "self-test")]
pub mod fake {
    use super::*;

    pub fn send(path: &Path) -> Result<Recycled, String> {
        std::fs::rename(path, path.with_extension("deleted")).map_err(|e| e.to_string())?;
        Ok(Recycled {
            target: path.to_path_buf(),
            originals: Vec::new(),
            began: SystemTime::now(),
            ended: SystemTime::now(),
        })
    }

    pub fn restore(recycled: &Recycled) -> Result<(), RestoreError> {
        let kept = recycled.target.with_extension("deleted");
        if !kept.exists() {
            return Err(RestoreError::Gone);
        }
        if recycled.target.exists() {
            return Err(RestoreError::Failed(
                crate::lang::tr(
                    "原位置已有同名檔案",
                    "Its old place has a file of the same name",
                )
                .into(),
            ));
        }
        std::fs::rename(kept, &recycled.target)
            .map_err(|error| RestoreError::Failed(error.to_string()))
    }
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
    fn records_of_both_windows_versions_give_the_original_path() {
        let text = |path: &str| -> Vec<u8> {
            path.encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect()
        };
        let path = r"C:\照片\a.jpg";
        let mut old = 1u64.to_le_bytes().to_vec();
        old.extend([0; 16]);
        old.extend(text(path));
        old.resize(544, 0);
        assert_eq!(recorded_path(&old).as_deref(), Some(path));
        let mut new = 2u64.to_le_bytes().to_vec();
        new.extend([0; 16]);
        new.extend(12u32.to_le_bytes());
        new.extend(text(path));
        assert_eq!(recorded_path(&new).as_deref(), Some(path));
        assert!(recorded_path(&new[..20]).is_none());
        assert!(recorded_path(&[9; 64]).is_none());
    }

    #[test]
    #[ignore = "puts small files in the real Recycle Bin and takes them back"]
    fn real_files_leave_their_folder_and_return() {
        let path = std::env::current_dir()
            .unwrap()
            .join("test-output")
            .join(format!("glint-recycle-test-{}.txt", std::process::id()));
        std::fs::write(&path, "first").unwrap();
        let first = send(&path.canonicalize().unwrap()).unwrap();
        assert!(!path.exists());
        // Another file deleted at the same path later must not be mistaken for the first.
        std::thread::sleep(Duration::from_secs(5));
        std::fs::write(&path, "second").unwrap();
        let second = send(&path).unwrap();
        restore(&first).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
        assert_eq!(restore(&first), Err(RestoreError::Gone));
        assert!(matches!(restore(&second), Err(RestoreError::Failed(_))));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
        std::fs::remove_file(&path).unwrap();
        restore(&second).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        std::fs::remove_file(&path).unwrap();
    }
}
