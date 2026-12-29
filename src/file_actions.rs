//! Renames, copies and moves a photo without ever replacing another file.
use std::{
    ffi::{OsStr, OsString},
    fs::{self, OpenOptions},
    io::{self, BufRead, ErrorKind},
    path::{Path, PathBuf},
};
#[cfg(windows)]
use std::{
    fs::FileTimes,
    os::windows::{ffi::OsStrExt, fs::FileTimesExt},
};

#[cfg(windows)]
const ERROR_ACCESS_DENIED: i32 = 5;
#[cfg(windows)]
const ERROR_NOT_SAME_DEVICE: i32 = 17;
#[cfg(windows)]
const ERROR_FILE_EXISTS: i32 = 80;
#[cfg(windows)]
const ERROR_ALREADY_EXISTS: i32 = 183;

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CopyFileW(from: *const u16, to: *const u16, fail_if_exists: i32) -> i32;
    fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
}

#[cfg(windows)]
fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

#[cfg(windows)]
fn copy_new(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both paths are null terminated and outlive the call.
    if unsafe { CopyFileW(from.as_ptr(), to.as_ptr(), 1) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// `std::fs::rename` would replace an existing file. Without flags this fails instead.
#[cfg(windows)]
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    // Between two names of the same file, Windows drops the old one and reports success.
    let folded = |path: &Path| path.to_string_lossy().to_lowercase();
    let same_name = folded(from) == folded(to);
    if !same_name && to.symlink_metadata().is_ok() {
        return Err(io::Error::from_raw_os_error(ERROR_ALREADY_EXISTS));
    }
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both paths are null terminated and outlive the call.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(windows)]
fn is_taken(error: &io::Error, target: &Path) -> bool {
    match error.raw_os_error() {
        Some(ERROR_FILE_EXISTS | ERROR_ALREADY_EXISTS) => true,
        // A folder of that name is reported as denied access.
        Some(ERROR_ACCESS_DENIED) => target.symlink_metadata().is_ok(),
        _ => false,
    }
}

#[cfg(target_os = "linux")]
fn copy_new(from: &Path, to: &Path) -> io::Result<()> {
    let mut source = fs::File::open(from)?;
    let data = source.metadata()?;
    if !data.is_file() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let mut copy = OpenOptions::new().write(true).create_new(true).open(to)?;
    let written = io::copy(&mut source, &mut copy).and_then(|_| {
        copy.set_modified(data.modified()?)?;
        // Some drives have one mode for every file, which is no reason to refuse the copy.
        let _ = copy.set_permissions(data.permissions());
        Ok(())
    });
    if written.is_err() {
        drop(copy);
        let _ = fs::remove_file(to);
    }
    written
}

/// `std::fs::rename` would replace an existing file.
#[cfg(target_os = "linux")]
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::{
        fs::{CWD, RenameFlags, renameat_with},
        io::Errno,
    };
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        // Some network and older drives cannot promise that. A second name is refused if it is
        // taken, so the photo has one name or both, and never replaces another.
        Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) => {
            fs::hard_link(from, to)?;
            remove_moved(from, to)
        }
        result => result.map_err(io::Error::from),
    }
}

#[cfg(target_os = "linux")]
fn is_taken(error: &io::Error, _target: &Path) -> bool {
    error.kind() == ErrorKind::AlreadyExists
}

#[cfg(windows)]
fn on_other_drive(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_NOT_SAME_DEVICE)
}

#[cfg(target_os = "linux")]
fn on_other_drive(error: &io::Error) -> bool {
    error.kind() == ErrorKind::CrossesDevices
}

/// Runs `action` on `name`, `name (2)`, `name (3)`... until one is free. The action itself
/// finds out whether a name is taken, so a file that appears meanwhile is safe.
pub(crate) fn with_free_name(
    path: &Path,
    folder: &Path,
    action: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<PathBuf, String> {
    let (Some(name), Some(stem)) = (path.file_name(), path.file_stem()) else {
        return Err(crate::lang::tr("找不到檔案名稱", "The file has no name").into());
    };
    let mut target = folder.join(name);
    let mut number = 2;
    loop {
        match action(path, &target) {
            Ok(()) => return Ok(target),
            Err(error) if is_taken(&error, &target) => {
                let mut stem = stem.to_os_string();
                stem.push(format!(" ({number})"));
                target = folder.join(with_extension_of(path, stem));
                number += 1;
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

fn with_extension_of(path: &Path, mut stem: OsString) -> OsString {
    if let Some(extension) = path.extension() {
        stem.push(".");
        stem.push(extension);
    }
    stem
}

/// Windows treats these as devices in every folder, whatever extension follows.
fn is_device_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or(name);
    let base = base.trim_end().to_uppercase();
    if matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    base.strip_prefix("COM")
        .or_else(|| base.strip_prefix("LPT"))
        .is_some_and(|port| {
            let mut port = port.chars();
            matches!(port.next(), Some('1'..='9' | '¹' | '²' | '³')) && port.next().is_none()
        })
}

fn check_name(stem: &str, has_extension: bool) -> Result<(), String> {
    if stem.is_empty() {
        return Err(crate::lang::tr("檔名不能空白", "Enter a name").into());
    }
    // Linux forbids only the separator. Control characters would garble every list of names.
    if cfg!(target_os = "linux") {
        if stem.chars().any(|c| c.is_control() || c == '/') {
            return Err(crate::lang::tr(
                "檔名不能包含 / 或控制字元",
                "A name cannot contain / or control characters",
            )
            .into());
        }
        if !has_extension && matches!(stem, "." | "..") {
            return Err(crate::lang::tr("無效的檔名", "This is not a valid name").into());
        }
        return Ok(());
    }
    if stem
        .chars()
        .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
    {
        return Err(crate::lang::tr(
            r#"檔名不能包含 < > : " / \ | ? * 或控制字元"#,
            r#"A name cannot contain < > : " / \ | ? * or control characters"#,
        )
        .into());
    }
    if is_device_name(stem) {
        return Err(
            crate::lang::tr("這是 Windows 保留的名稱", "Windows reserves this name").into(),
        );
    }
    // Windows drops a final dot, or with a `\\?\` path makes a file other programs cannot open.
    if !has_extension && stem.ends_with('.') {
        return Err(
            crate::lang::tr("檔名不能以句點結尾", "A name cannot end with a period").into(),
        );
    }
    Ok(())
}

/// Gives the photo a new name in its folder. The extension stays as it is.
pub fn rename(path: &Path, stem: &str) -> Result<PathBuf, String> {
    let Some(old) = path.file_stem() else {
        return Err(crate::lang::tr("找不到檔案名稱", "The file has no name").into());
    };
    let trimmed = stem.trim();
    // Compared untrimmed too, so confirming an odd existing name leaves it alone.
    if old.to_string_lossy() == stem || old == OsStr::new(trimmed) {
        return Ok(path.to_path_buf());
    }
    check_name(trimmed, path.extension().is_some())?;
    let target = path.with_file_name(with_extension_of(path, trimmed.into()));
    match move_new(path, &target) {
        Ok(()) => Ok(target),
        Err(error) if is_taken(&error, &target) => {
            Err(crate::lang::tr("已有同名檔案", "This name is taken").into())
        }
        Err(error) => Err(error.to_string()),
    }
}

/// Copies the photo into `folder`, under a numbered name when its own is taken.
pub fn copy_to(path: &Path, folder: &Path) -> Result<PathBuf, String> {
    with_free_name(path, folder, copy_new)
}

/// Whether an earlier copy of the photo is in `folder`, also under a numbered name. Someone may
/// delete the original on the strength of this, so the contents are compared too.
pub fn is_copied(path: &Path, folder: &Path) -> bool {
    let (Some(name), Some(stem)) = (path.file_name(), path.file_stem()) else {
        return false;
    };
    let Ok(source) = fs::metadata(path) else {
        return false;
    };
    let mut target = folder.join(name);
    let mut number = 2;
    while let Ok(found) = fs::metadata(&target) {
        if found.len() == source.len()
            && same_time(&found, &source)
            && same_contents(path, &target).unwrap_or(false)
        {
            return true;
        }
        let mut stem = stem.to_os_string();
        stem.push(format!(" ({number})"));
        target = folder.join(with_extension_of(path, stem));
        number += 1;
    }
    false
}

fn same_contents(a: &Path, b: &Path) -> io::Result<bool> {
    let open = |path| fs::File::open(path).map(|file| io::BufReader::with_capacity(1 << 20, file));
    let (mut a, mut b) = (open(a)?, open(b)?);
    loop {
        let (left, right) = (a.fill_buf()?, b.fill_buf()?);
        let length = left.len().min(right.len());
        if length == 0 {
            return Ok(left.len() == right.len());
        }
        if left[..length] != right[..length] {
            return Ok(false);
        }
        a.consume(length);
        b.consume(length);
    }
}

/// Copies keep the modification time, which USB drives round to two seconds.
fn same_time(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    let (Ok(a), Ok(b)) = (a.modified(), b.modified()) else {
        return false;
    };
    let apart = a.duration_since(b).unwrap_or_else(|error| error.duration());
    apart <= std::time::Duration::from_secs(2)
}

/// Moves the photo into `folder`, under a numbered name when its own is taken.
pub fn move_to(path: &Path, folder: &Path) -> Result<PathBuf, String> {
    let resolve = |folder: &Path| folder.canonicalize().map_err(|e| e.to_string());
    let current = path
        .parent()
        .ok_or(crate::lang::tr("找不到檔案名稱", "The file has no name"))?;
    if resolve(current)? == resolve(folder)? {
        return Err(
            crate::lang::tr("照片已在這個資料夾", "The photo is already in this folder").into(),
        );
    }
    with_free_name(path, folder, |from, to| match move_new(from, to) {
        Err(error) if on_other_drive(&error) => move_across_drives(from, to),
        result => result,
    })
}

/// Done here rather than by MoveFileExW, which reports success when the source could not be
/// removed. This way a failed move leaves only the source.
fn move_across_drives(from: &Path, to: &Path) -> io::Result<()> {
    copy_new(from, to)?;
    if let Err(error) = finish_copy(from, to) {
        let _ = fs::remove_file(to);
        return Err(error);
    }
    remove_moved(from, to)
}

/// Removes the old name once the photo has the new one. If that fails, only the old one stays.
fn remove_moved(from: &Path, to: &Path) -> io::Result<()> {
    match fs::remove_file(from) {
        // Someone else removed it, so the copy is the only one left.
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => {
            if matches!(from.try_exists(), Ok(true)) {
                let _ = fs::remove_file(to);
            }
            Err(error)
        }
        Ok(()) => Ok(()),
    }
}

/// Puts the copy on the disk before the source goes.
#[cfg(target_os = "linux")]
fn finish_copy(_from: &Path, to: &Path) -> io::Result<()> {
    fs::File::open(to)?.sync_all()
}

/// Puts the copy on the disk before the source goes, and gives it the creation time that
/// CopyFileW leaves out.
#[cfg(windows)]
fn finish_copy(from: &Path, to: &Path) -> io::Result<()> {
    let permissions = fs::metadata(to)?.permissions();
    if permissions.readonly() {
        // A read-only file cannot be opened for flushing.
        let mut writable = permissions.clone();
        #[allow(clippy::permissions_set_readonly_false)]
        writable.set_readonly(false);
        fs::set_permissions(to, writable)?;
    }
    let copy = OpenOptions::new().write(true).open(to)?;
    if let Ok(created) = fs::metadata(from).and_then(|source| source.created()) {
        // Not every drive can store it, which is no reason to refuse the move.
        let _ = copy.set_times(FileTimes::new().set_created(created));
    }
    copy.sync_all()?;
    drop(copy);
    if permissions.readonly() {
        fs::set_permissions(to, permissions)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use std::os::windows::fs::OpenOptionsExt;
    use std::{
        fs::FileTimes,
        sync::atomic::{AtomicU32, Ordering},
        time::{Duration, SystemTime},
    };

    /// A folder of its own for each test, removed even when the test fails.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "glint 檔案 {}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            // The `\\?\` form that the viewer uses.
            Self(path.canonicalize().unwrap())
        }

        fn file(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, text).unwrap();
            path
        }

        fn folder(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir(&path).unwrap();
            path
        }

        fn names(&self) -> Vec<String> {
            names(&self.0)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    fn set_readonly(path: &Path) {
        let mut permissions = fs::metadata(path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(path, permissions).unwrap();
    }

    fn set_old_times(path: &Path) -> SystemTime {
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let file = OpenOptions::new().write(true).open(path).unwrap();
        let times = FileTimes::new().set_modified(old);
        #[cfg(windows)]
        let times = times.set_created(old);
        file.set_times(times).unwrap();
        old
    }

    #[test]
    fn rename_trims_the_name_and_keeps_the_extension() {
        let folder = Folder::new();
        let path = folder.file("a.b.JPG", "a");
        let renamed = rename(&path, "  我的 照片.v2 ").unwrap();
        assert_eq!(renamed, folder.0.join("我的 照片.v2.JPG"));
        assert_eq!(folder.names(), ["我的 照片.v2.JPG"]);
        let bare = folder.file("bare", "b");
        #[cfg(windows)]
        assert!(rename(&bare, "x.").is_err());
        assert_eq!(rename(&bare, "x").unwrap(), folder.0.join("x"));
    }

    #[test]
    #[cfg(windows)]
    fn rename_works_on_plain_paths() {
        let folder = Folder::new();
        folder.file("a.jpg", "a");
        let text = folder.0.to_str().unwrap();
        let plain = PathBuf::from(text.strip_prefix(r"\\?\").unwrap());
        let renamed = rename(&plain.join("a.jpg"), "新 名").unwrap();
        assert_eq!(renamed, plain.join("新 名.jpg"));
        assert!(renamed.is_file());
    }

    #[test]
    fn rename_changes_letter_case_alone() {
        let folder = Folder::new();
        let path = folder.file("photo.jpg", "a");
        assert_eq!(rename(&path, "Photo").unwrap(), folder.0.join("Photo.jpg"));
        assert_eq!(folder.names(), ["Photo.jpg"]);
    }

    #[test]
    fn two_names_of_one_file_both_stay() {
        let folder = Folder::new();
        let path = folder.file("a.jpg", "a");
        fs::hard_link(&path, folder.0.join("b.jpg")).unwrap();
        assert!(rename(&path, "b").is_err());
        let other = folder.folder("other");
        fs::hard_link(&path, other.join("a.jpg")).unwrap();
        assert_eq!(move_to(&path, &other).unwrap(), other.join("a (2).jpg"));
        assert_eq!(names(&other), ["a (2).jpg", "a.jpg"]);
    }

    #[test]
    fn rename_leaves_an_unchanged_name() {
        let folder = Folder::new();
        for name in ["a.jpg", " a.jpg", "NUL.jpg"] {
            let path = folder.file(name, "a");
            let stem = name.strip_suffix(".jpg").unwrap();
            assert_eq!(rename(&path, stem), Ok(path.clone()));
        }
        assert_eq!(
            rename(&folder.0.join("a.jpg"), " a ").unwrap(),
            folder.0.join("a.jpg")
        );
        assert_eq!(folder.names(), [" a.jpg", "NUL.jpg", "a.jpg"]);
    }

    #[test]
    fn rename_never_replaces_a_file_or_folder() {
        let folder = Folder::new();
        let path = folder.file("a.jpg", "a");
        let other = folder.file("b.jpg", "b");
        folder.folder("c.jpg");
        // Linux tells names apart by letter case.
        let taken: &[&str] = if cfg!(windows) {
            &["b", "B", "c"]
        } else {
            &["b", "c"]
        };
        for stem in taken {
            assert_eq!(rename(&path, stem), Err("已有同名檔案".into()), "{stem}");
        }
        assert_eq!((read(&path), read(&other)), ("a".into(), "b".into()));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn rename_rejects_names_linux_forbids() {
        let folder = Folder::new();
        let path = folder.file("a.jpg", "a");
        for stem in ["", "  ", "a/b", "../b", "a\tb", "a\0b"] {
            assert!(rename(&path, stem).is_err(), "{stem:?}");
        }
        assert_eq!(folder.names(), ["a.jpg"]);
        let bare = folder.file("bare", "b");
        assert!(rename(&bare, ".").is_err() && rename(&bare, "..").is_err());
        assert_eq!(rename(&path, "a: b?").unwrap(), folder.0.join("a: b?.jpg"));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn copies_keep_the_mode_and_leave_nothing_when_refused() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new();
        let path = folder.file("a.jpg", "a");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
        let copy = copy_to(&path, &folder.0).unwrap();
        assert_eq!(
            fs::metadata(copy).unwrap().permissions().mode() & 0o777,
            0o400
        );
        let inner = folder.folder("inner");
        assert!(copy_to(&inner, &inner).is_err());
        assert!(names(&inner).is_empty());
    }

    #[test]
    #[cfg(windows)]
    fn rename_rejects_names_windows_forbids() {
        let folder = Folder::new();
        let path = folder.file("a.jpg", "a");
        for stem in [
            "", "  ", "a/b", r"a\b", r"..\b", "a:b", "a*", "a?", "a\"", "<a", "a>", "a|b", "a\tb",
            "a\0b", "CON", "nul", "Aux.x", "COM1", "lpt9", "COM¹", "con .x",
        ] {
            assert!(rename(&path, stem).is_err(), "{stem:?}");
        }
        assert_eq!(folder.names(), ["a.jpg"]);
        for stem in ["CONE", "COM", "COM10", "LPTX", "a.con"] {
            assert!(check_name(stem, true).is_ok(), "{stem}");
        }
    }

    #[test]
    fn copies_are_numbered_when_the_name_is_taken() {
        let folder = Folder::new();
        let path = folder.file("照片 a.jpg", "a");
        let target = folder.folder("目的 地");
        assert_eq!(copy_to(&path, &target).unwrap(), target.join("照片 a.jpg"));
        fs::write(target.join("照片 a.jpg"), "other").unwrap();
        // A folder takes a name as well.
        fs::create_dir(target.join("照片 a (2).jpg")).unwrap();
        let third = copy_to(&path, &target).unwrap();
        assert_eq!(third, target.join("照片 a (3).jpg"));
        assert_eq!(read(&third), "a");
        assert_eq!(read(&target.join("照片 a.jpg")), "other");
        assert_eq!(
            copy_to(&path, &folder.0).unwrap(),
            folder.0.join("照片 a (2).jpg")
        );
        assert_eq!(read(&path), "a");
    }

    #[test]
    fn copies_made_at_once_all_get_their_own_name() {
        let folder = Folder::new();
        let path = folder.file("a.jpg", "a");
        let target = folder.folder("to");
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| copy_to(&path, &target).unwrap());
            }
        });
        assert_eq!(names(&target).len(), 8);
    }

    #[test]
    fn copies_keep_the_modified_time() {
        let folder = Folder::new();
        let path = folder.file("a.jpg", "a");
        let old = set_old_times(&path);
        let copy = copy_to(&path, &folder.0).unwrap();
        assert_eq!(fs::metadata(copy).unwrap().modified().unwrap(), old);
    }

    #[test]
    fn moves_are_numbered_when_the_name_is_taken() {
        let folder = Folder::new();
        let path = folder.file("a.jpg", "a");
        let target = folder.folder("to");
        fs::write(target.join("a.jpg"), "other").unwrap();
        fs::create_dir(target.join("a (2).jpg")).unwrap();
        let moved = move_to(&path, &target).unwrap();
        assert_eq!(moved, target.join("a (3).jpg"));
        assert_eq!(read(&moved), "a");
        assert_eq!(read(&target.join("a.jpg")), "other");
        assert!(!path.exists());
    }

    #[test]
    fn failed_moves_change_nothing() {
        let folder = Folder::new();
        let path = folder.file("a.jpg", "a");
        let text = folder.0.to_str().unwrap();
        let plain = PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(text));
        for same in [&folder.0, &plain] {
            assert_eq!(move_to(&path, same), Err("照片已在這個資料夾".into()));
        }
        assert!(move_to(&path, &folder.0.join("missing")).is_err());
        assert!(copy_to(&path, &folder.0.join("missing")).is_err());
        assert_eq!(folder.names(), ["a.jpg"]);
    }

    #[test]
    fn a_source_that_someone_else_removed_leaves_the_moved_photo() {
        let folder = Folder::new();
        let moved = folder.file("b.jpg", "a");
        remove_moved(&folder.0.join("a.jpg"), &moved).unwrap();
        assert_eq!(read(&moved), "a");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_source_that_cannot_be_removed_stays_alone() {
        let folder = Folder::new();
        // Only an empty folder's own function removes one.
        let source = folder.folder("a.jpg");
        let moved = folder.file("b.jpg", "a");
        assert!(remove_moved(&source, &moved).is_err());
        assert_eq!(folder.names(), ["a.jpg"]);
    }

    #[test]
    fn moving_across_drives_keeps_times_and_read_only() {
        let folder = Folder::new();
        for (name, readonly) in [("a.jpg", false), ("b.jpg", true)] {
            let path = folder.file(name, "a");
            let old = set_old_times(&path);
            if readonly {
                set_readonly(&path);
            }
            let target = folder.0.join(format!("moved {name}"));
            move_across_drives(&path, &target).unwrap();
            let metadata = fs::metadata(&target).unwrap();
            assert_eq!(metadata.modified().unwrap(), old);
            #[cfg(windows)]
            assert_eq!(metadata.created().unwrap(), old);
            assert_eq!(metadata.permissions().readonly(), readonly);
            assert_eq!(read(&target), "a");
            assert!(!path.exists());
        }
    }

    #[test]
    #[cfg(windows)]
    fn moving_across_drives_keeps_the_source_when_it_fails() {
        const FILE_SHARE_READ: u32 = 1;
        let folder = Folder::new();
        let path = folder.file("a.jpg", "a");
        let taken = folder.file("taken.jpg", "other");
        assert!(move_across_drives(&path, &taken).is_err());
        assert_eq!(read(&taken), "other");
        // Readable by others but not removable, so the copy works and the removal fails.
        let held = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&path)
            .unwrap();
        assert!(move_across_drives(&path, &folder.0.join("b.jpg")).is_err());
        drop(held);
        assert_eq!(read(&path), "a");
        assert_eq!(folder.names(), ["a.jpg", "taken.jpg"]);
    }
}
