//! Sends a photo to the trash of the desktop, and brings back exactly that one. Follows the
//! freedesktop.org trash specification, version 1.0.
use crate::linux::file_actions::move_new;
use std::{
    ffi::OsStr,
    fs::{self, DirBuilder, OpenOptions},
    io::{self, ErrorKind, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt},
    },
    path::{Path, PathBuf},
};

/// A photo in the trash, with what it takes to find it there again.
pub struct Recycled {
    /// Where it returns to. Follows its folder when that is renamed.
    pub target: PathBuf,
    photo: PathBuf,
    record: PathBuf,
    /// What the record says, which tells the photo from another that got its name in the trash.
    written: String,
}

#[derive(Debug, PartialEq)]
pub enum RestoreError {
    /// No longer in the trash.
    Gone,
    /// Still there, so another try may work.
    Failed(String),
}

/// Deleting never asks on Linux. The desktop picture does, and may be refused.
pub fn cancelled() -> &'static str {
    crate::lang::tr("已取消", "Cancelled")
}

/// A trash folder, and the folder its records give paths from.
struct Trash {
    folder: PathBuf,
    top: Option<PathBuf>,
}

fn private_folder(path: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)
}

fn home_trash() -> Option<PathBuf> {
    let absolute = |name| {
        let folder = PathBuf::from(std::env::var_os(name)?);
        folder.is_absolute().then_some(folder)
    };
    let data =
        absolute("XDG_DATA_HOME").or_else(|| Some(absolute("HOME")?.join(".local/share")))?;
    Some(data.join("Trash"))
}

/// The trash on the drive of `folder`, because a photo is never copied to get there.
fn trash_for(folder: &Path, home: Option<PathBuf>) -> io::Result<Trash> {
    let drive = fs::metadata(folder)?.dev();
    if let Some(home) = home
        && private_folder(&home).is_ok()
        && fs::metadata(&home)?.dev() == drive
    {
        return Ok(Trash {
            folder: home,
            top: None,
        });
    }
    let top = folder
        .ancestors()
        .take_while(|folder| fs::metadata(folder).is_ok_and(|data| data.dev() == drive))
        .last()
        .unwrap_or(folder)
        .to_path_buf();
    let user = rustix::process::getuid().as_raw();
    // One that the administrator made for everybody. Others could have put a link in its place.
    let shared = top.join(".Trash");
    let sticky = 0o1000;
    if fs::symlink_metadata(&shared).is_ok_and(|data| data.is_dir() && data.mode() & sticky != 0) {
        let folder = shared.join(user.to_string());
        if private_folder(&folder).is_ok() && is_own_folder(&folder, user) {
            return Ok(Trash {
                folder,
                top: Some(top),
            });
        }
    }
    let folder = top.join(format!(".Trash-{user}"));
    private_folder(&folder)?;
    if !is_own_folder(&folder, user) {
        return Err(ErrorKind::PermissionDenied.into());
    }
    Ok(Trash {
        folder,
        top: Some(top),
    })
}

fn is_own_folder(path: &Path, user: u32) -> bool {
    fs::symlink_metadata(path).is_ok_and(|data| data.is_dir() && data.uid() == user)
}

/// As in an address, with the slashes as they are.
fn escaped(path: &Path) -> String {
    let mut text = String::new();
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            text.push(byte.into());
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

/// The end of the name, which has its extension, short enough for more to be added.
fn short_name(name: &OsStr) -> String {
    let name = name.to_string_lossy();
    let start = name.len().saturating_sub(200);
    let start = (start..).find(|at| name.is_char_boundary(*at));
    name[start.unwrap_or(0)..].to_string()
}

pub fn send(path: &Path) -> Result<Recycled, String> {
    send_to(path, home_trash()).map_err(|error| match error.kind() {
        ErrorKind::CrossesDevices | ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => {
            crate::say!(
                "這個位置沒有可用的資源回收筒，照片沒有刪除（{error}）",
                "There is no usable trash at this place, and the photo was not deleted ({error})"
            )
        }
        _ => error.to_string(),
    })
}

fn send_to(path: &Path, home: Option<PathBuf>) -> io::Result<Recycled> {
    // Only the folder is resolved: a linked file is itself what gets deleted.
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(ErrorKind::InvalidInput.into());
    };
    let folder = folder.canonicalize()?;
    let source = folder.join(name);
    fs::symlink_metadata(&source)?;
    let trash = trash_for(&folder, home)?;
    let (photos, records) = (trash.folder.join("files"), trash.folder.join("info"));
    private_folder(&photos)?;
    private_folder(&records)?;
    let shown = trash.top.as_ref();
    let shown = shown.and_then(|top| source.strip_prefix(top).ok());
    let written = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        escaped(shown.unwrap_or(&source)),
        chrono::Local::now().format("%Y-%m-%dT%H:%M:%S")
    );
    let name = short_name(name);
    for number in 1..10_000 {
        let name = match number {
            1 => name.clone(),
            _ => format!("{number}.{name}"),
        };
        // The record comes first: whoever makes it owns the name.
        let record = records.join(format!("{name}.trashinfo"));
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&record)
        {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            file => file?,
        };
        let photo = photos.join(&name);
        let moved = file
            .write_all(written.as_bytes())
            .and_then(|()| move_new(&source, &photo));
        match moved {
            Ok(()) => {
                return Ok(Recycled {
                    target: path.to_path_buf(),
                    photo,
                    record,
                    written,
                });
            }
            Err(error) => {
                let _ = fs::remove_file(&record);
                // A photo whose record was lost.
                if error.kind() != ErrorKind::AlreadyExists {
                    return Err(error);
                }
            }
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// Moves the photo back. It never replaces a file that took its place.
pub fn restore(recycled: &Recycled) -> Result<(), RestoreError> {
    // Not by its number on the drive, which memory cards do not keep.
    let same = fs::symlink_metadata(&recycled.photo).is_ok()
        && fs::read_to_string(&recycled.record).is_ok_and(|text| text == recycled.written);
    if !same {
        return Err(RestoreError::Gone);
    }
    move_new(&recycled.photo, &recycled.target).map_err(|error| {
        RestoreError::Failed(match error.kind() {
            ErrorKind::AlreadyExists => crate::lang::tr(
                "原位置已有同名檔案",
                "Its old place has a file of the same name",
            )
            .into(),
            ErrorKind::NotFound => {
                crate::lang::tr("原本的資料夾已不存在", "Its folder no longer exists").into()
            }
            _ => error.to_string(),
        })
    })?;
    // The photo is back. A leftover record names nothing.
    let _ = fs::remove_file(&recycled.record);
    Ok(())
}

/// The GUI tests delete for real. `background_run_linux.py` gives them a trash of their own.
#[cfg(feature = "self-test")]
pub mod fake {
    pub use super::{restore, send};
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let name = format!(
                "glint-trash-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let path = std::env::temp_dir().join(name);
            fs::create_dir(&path).unwrap();
            Self(path.canonicalize().unwrap())
        }

        fn file(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, text).unwrap();
            path
        }

        fn home(&self) -> PathBuf {
            self.0.join("home/Trash")
        }

        fn send(&self, path: &Path) -> io::Result<Recycled> {
            send_to(path, Some(self.home()))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn photos_leave_their_folder_and_return() {
        let folder = Folder::new();
        let path = folder.file("微光 1%.jpg", "first");
        let first = folder.send(&path).unwrap();
        assert!(!path.exists());
        let record = read(&folder.home().join("info/微光 1%.jpg.trashinfo"));
        let mut lines = record.lines();
        assert_eq!(lines.next(), Some("[Trash Info]"));
        let shown = lines.next().unwrap();
        assert!(shown.starts_with("Path=/"), "{shown}");
        assert!(shown.ends_with("/%E5%BE%AE%E5%85%89%201%25.jpg"), "{shown}");
        assert!(lines.next().unwrap().starts_with("DeletionDate=2"));
        // Another of the same name gets its own place, and neither replaces the other.
        fs::write(&path, "second").unwrap();
        let second = folder.send(&path).unwrap();
        restore(&first).unwrap();
        assert_eq!(read(&path), "first");
        assert_eq!(restore(&first), Err(RestoreError::Gone));
        assert!(matches!(restore(&second), Err(RestoreError::Failed(_))));
        assert_eq!(read(&path), "first");
        fs::remove_file(&path).unwrap();
        restore(&second).unwrap();
        assert_eq!(read(&path), "second");
        assert_eq!(fs::read_dir(folder.home().join("info")).unwrap().count(), 0);
    }

    #[test]
    fn a_stranger_under_the_same_name_is_not_restored() {
        let folder = Folder::new();
        let path = folder.file("a.jpg", "mine");
        let sent = folder.send(&path).unwrap();
        // The trash was emptied, and another program deleted a photo of this name.
        let other = folder.file("b.jpg", "other");
        fs::rename(&other, &sent.photo).unwrap();
        fs::write(&sent.record, "[Trash Info]\nPath=/b/a.jpg\n").unwrap();
        assert_eq!(restore(&sent), Err(RestoreError::Gone));
        assert!(!path.exists());
    }

    #[test]
    fn photos_without_a_record_are_left_alone() {
        let folder = Folder::new();
        private_folder(&folder.home().join("files")).unwrap();
        fs::write(folder.home().join("files/a.jpg"), "old").unwrap();
        let sent = folder.send(&folder.file("a.jpg", "new")).unwrap();
        assert_eq!(read(&folder.home().join("files/a.jpg")), "old");
        restore(&sent).unwrap();
        assert_eq!(read(&folder.0.join("a.jpg")), "new");
    }

    #[test]
    fn a_link_is_deleted_and_not_what_it_points_to() {
        let folder = Folder::new();
        let real = folder.file("real.jpg", "real");
        let link = folder.0.join("link.jpg");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let sent = folder.send(&link).unwrap();
        assert!(fs::symlink_metadata(&link).is_err());
        assert_eq!(read(&real), "real");
        restore(&sent).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), real);
    }

    #[test]
    fn long_names_fit() {
        let folder = Folder::new();
        // 253 bytes, the most this name can have.
        let name = format!("{}.jpg", "微".repeat(83));
        let path = folder.file(&name, "a");
        let sent = folder.send(&path).unwrap();
        assert!(sent.photo.to_str().unwrap().ends_with("微.jpg"));
        restore(&sent).unwrap();
        assert_eq!(read(&path), "a");
    }

    #[test]
    fn a_refused_photo_stays_and_leaves_no_record() {
        let folder = Folder::new();
        assert!(folder.send(&folder.0.join("missing.jpg")).is_err());
        assert!(!folder.home().join("info").exists());
        // A file in the place of the folder for photos.
        let path = folder.file("a.jpg", "a");
        private_folder(&folder.home()).unwrap();
        fs::write(folder.home().join("files"), "").unwrap();
        assert!(folder.send(&path).is_err());
        assert_eq!(read(&path), "a");
    }

    /// `/dev/shm` is a drive of its own on every usual Linux.
    #[test]
    fn another_drive_has_its_own_trash() {
        let shared = Path::new("/dev/shm");
        let folder = Folder::new();
        let drive = |path: &Path| fs::metadata(path).map(|data| data.dev()).ok();
        if drive(shared).is_none() || drive(shared) == drive(&folder.0) {
            return;
        }
        let inside = shared.join(format!("glint-trash-{}", std::process::id()));
        fs::create_dir(&inside).unwrap();
        let path = inside.join("a.jpg");
        fs::write(&path, "a").unwrap();
        let sent = folder.send(&path).unwrap();
        assert!(sent.photo.starts_with(shared) && !path.exists());
        assert!(
            sent.written.contains("\nPath=glint-trash-"),
            "{}",
            sent.written
        );
        restore(&sent).unwrap();
        assert_eq!(read(&path), "a");
        fs::remove_dir_all(&inside).unwrap();
        // Unless something else is in there.
        let trash = sent.photo.ancestors().nth(2).unwrap();
        for folder in [&trash.join("files"), &trash.join("info"), trash] {
            let _ = fs::remove_dir(folder);
        }
    }
}
