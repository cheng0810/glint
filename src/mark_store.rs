//! Marks kept between launches, in one small file for each folder that has any.
use crate::{filing::Writing, window_state::settings_file};
use std::{
    collections::{BTreeSet, HashSet},
    ffi::OsString,
    fs, io, mem,
    path::{Path, PathBuf},
    sync::Mutex,
};

/// File names, and whether each is marked now. Only what changed is written, because another
/// Glint window may have changed other marks in the same folder.
pub(crate) type Changes = Vec<(OsString, bool)>;

static PENDING: Mutex<Vec<(PathBuf, Changes)>> = Mutex::new(Vec::new());
static ALONE: Mutex<()> = Mutex::new(());

fn store() -> Option<PathBuf> {
    // Unit tests would find the owner's marks.
    if cfg!(test) {
        return None;
    }
    settings_file("marks")
}

/// FNV-1a, which stays the same between versions, unlike the standard hasher.
fn file_for(store: &Path, folder: &str) -> PathBuf {
    let hash = folder
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    store.join(format!("{hash:016x}.txt"))
}

/// The first line is the folder, and each other line a marked file.
fn read(store: &Path, folder: &str) -> io::Result<BTreeSet<String>> {
    let text = match fs::read_to_string(file_for(store, folder)) {
        Ok(text) => text,
        // Something damaged is replaced, but a file that is merely in use must not be.
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::InvalidData
            ) =>
        {
            return Ok(BTreeSet::new());
        }
        Err(error) => return Err(error),
    };
    let mut lines = text.lines();
    Ok(if lines.next() == Some(folder) {
        lines.map(str::to_owned).collect()
    } else {
        BTreeSet::new()
    })
}

fn apply(store: &Path, folder: &Path, changes: Changes) -> io::Result<()> {
    // Windows allows names that are not valid Unicode. Their marks last until Glint closes.
    let Some(folder) = folder.to_str() else {
        return Ok(());
    };
    let before = read(store, folder)?;
    let mut names = before.clone();
    for (name, marked) in changes {
        let Ok(name) = name.into_string() else {
            continue;
        };
        if marked {
            names.insert(name);
        } else {
            names.remove(&name);
        }
    }
    if names == before {
        return Ok(());
    }
    write(store, folder, names)
}

fn write(store: &Path, folder: &str, names: BTreeSet<String>) -> io::Result<()> {
    let file = file_for(store, folder);
    if names.is_empty() {
        return fs::remove_file(file);
    }
    fs::create_dir_all(store)?;
    let mut text = format!("{folder}\n");
    for name in names {
        text.push_str(&name);
        text.push('\n');
    }
    // Replaced in one step, so a power cut leaves the old marks or the new ones.
    let new = file.with_extension(format!("{}.tmp", std::process::id()));
    let written = fs::write(&new, text).and_then(|()| fs::rename(&new, file));
    if written.is_err() {
        let _ = fs::remove_file(new);
    }
    written
}

fn write_pending(store: &Path) {
    let _alone = ALONE.lock().unwrap();
    let pending = mem::take(&mut *PENDING.lock().unwrap());
    for (folder, changes) in pending {
        // Like the other settings, marks that cannot be stored still work until Glint closes.
        let _ = apply(store, &folder, changes);
    }
}

/// Does nothing when another window that shows the folder was faster.
fn move_marks(store: &Path, from: &Path, to: &Path) -> io::Result<()> {
    let (Some(from), Some(to)) = (from.to_str(), to.to_str()) else {
        return Ok(());
    };
    let names = read(store, from)?;
    if names.is_empty() {
        return Ok(());
    }
    // What is there belongs to an earlier folder of that name.
    write(store, to, names)?;
    fs::remove_file(file_for(store, from))
}

/// Takes the stored marks along when a folder gets another name. Call it off the UI thread.
pub(crate) fn folder_renamed(from: &Path, to: &Path) {
    if let Some(store) = store() {
        let _writing = Writing::begin();
        write_pending(&store);
        let _alone = ALONE.lock().unwrap();
        let _ = move_marks(&store, from, to);
    }
}

/// Stores the changes off the UI thread.
pub(crate) fn change(folder: &Path, changes: Changes) {
    let Some(store) = store().filter(|_| !changes.is_empty()) else {
        return;
    };
    PENDING
        .lock()
        .unwrap()
        .push((folder.to_path_buf(), changes));
    let writing = Writing::begin();
    std::thread::spawn(move || {
        let _writing = writing;
        write_pending(&store);
    });
}

/// The marked files of `folder`. Call it off the UI thread.
pub(crate) fn load(folder: &Path) -> HashSet<OsString> {
    let (Some(store), Some(folder)) = (store(), folder.to_str()) else {
        return HashSet::new();
    };
    // Marks set just before leaving a folder may still be on their way.
    write_pending(&store);
    let names = read(&store, folder).unwrap_or_default();
    names.into_iter().map(OsString::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_survive_and_windows_do_not_undo_each_other() {
        let store = std::env::temp_dir().join(format!("glint-marks-{}", std::process::id()));
        // An earlier process with this number may have left its folder.
        let _ = fs::remove_dir_all(&store);
        let folder = Path::new(r"\\?\C:\相片 1");
        let names = |folder: &Path| -> Vec<String> {
            let names = read(&store, folder.to_str().unwrap()).unwrap();
            names.into_iter().collect()
        };
        let set = |folder: &Path, changes: &[(&str, bool)]| {
            let changes = changes.iter().map(|(name, on)| (OsString::from(name), *on));
            apply(&store, folder, changes.collect()).unwrap();
        };
        // Windows may list a deleted file for a moment, and not in every listing.
        let settles_at = |expected: usize| {
            (0..200).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(10));
                fs::read_dir(&store).unwrap().count() == expected
            })
        };
        set(folder, &[("gone.jpg", false)]);
        assert!(!store.exists(), "nothing is stored without marks");
        set(folder, &[("海 邊.jpg", true), ("b.jpg", true)]);
        // Another window knows only its own changes.
        set(folder, &[("c.jpg", true), ("b.jpg", false)]);
        assert_eq!(names(folder), ["c.jpg", "海 邊.jpg"]);
        assert!(names(Path::new(r"\\?\C:\相片 2")).is_empty());
        let renamed = Path::new(r"\\?\C:\相片 2");
        set(renamed, &[("old.jpg", true)]);
        move_marks(&store, folder, renamed).unwrap();
        assert_eq!(names(renamed), ["c.jpg", "海 邊.jpg"]);
        assert!(names(folder).is_empty());
        move_marks(&store, folder, renamed).unwrap();
        assert_eq!(names(renamed).len(), 2, "another window came first");
        move_marks(&store, renamed, folder).unwrap();
        let file = file_for(&store, folder.to_str().unwrap());
        assert!(settles_at(1));
        fs::write(&file, b"\xff\xfe").unwrap();
        assert!(names(folder).is_empty());
        set(folder, &[("a.jpg", true)]);
        assert_eq!(names(folder), ["a.jpg"]);
        set(folder, &[("a.jpg", false)]);
        assert!(!file.exists(), "the last mark takes the file with it");
        assert!(settles_at(0));
        // Windows may still be letting go of the deleted file.
        let _ = fs::remove_dir(store);
    }

    #[test]
    fn folders_keep_their_file_between_versions() {
        let file = file_for(Path::new("x"), "a");
        assert_eq!(file, Path::new("x").join("af63dc4c8601ec8c.txt"));
    }
}
