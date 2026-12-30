//! The folders opened last, offered on the start screen and kept in `folders.txt`.
use crate::{
    AppWindow, Events, RecentFolder, State, filing::Writing, opening, photo_info::display_path,
    window_state::settings_file,
};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{
    cell::{Cell, RefCell},
    io::ErrorKind,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Mutex, PoisonError},
};

/// As many as the start screen shows, so nothing else is kept.
const KEPT: usize = 4;

/// Held while the file is read and written again.
static FILE: Mutex<()> = Mutex::new(());

/// One that was taken off the list, and where it was.
pub(crate) type Forgotten = (usize, String);

pub(crate) fn install(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    tx: &Events,
    request: &Rc<Cell<u64>>,
) {
    let weak = ui.as_weak();
    let loader = state.borrow().loader.clone();
    let (tx, request) = (tx.clone(), request.clone());
    ui.on_open_recent(move |path| {
        if let Some(ui) = weak.upgrade().filter(|ui| !ui.get_picking()) {
            opening::request_open(&ui, PathBuf::from(path.as_str()), &tx, &loader, &request);
        }
    });
    let (weak, shared) = (ui.as_weak(), state.clone());
    ui.on_forget_folder(move |path| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let mut forgotten = None;
        let saved = change(|folders| forgotten = take_out(folders, &path));
        show(&ui);
        // Another window may have removed it already.
        if saved && forgotten.is_some() {
            shared.borrow_mut().forgotten = forgotten;
            let message =
                crate::lang::tr("已從「最近的資料夾」移除", "Removed from Recent folders");
            ui.invoke_show_toast(message.into(), true);
        }
    });
    let (weak, shared) = (ui.as_weak(), state.clone());
    ui.on_forget_folders(move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        if let Err(error) = clear() {
            let message = crate::say!("無法清除：{error}", "Unable to clear: {error}");
            ui.invoke_show_toast(message.into(), false);
            return;
        }
        if shared.borrow_mut().forgotten.take().is_some() {
            ui.invoke_hide_undo();
        }
        show(&ui);
        let message = crate::lang::tr("資料夾紀錄已清除", "The folder history is cleared");
        ui.invoke_show_toast(message.into(), false);
    });
}

/// Undoes the last removal from the list.
pub(crate) fn put_back(ui: &AppWindow, (place, folder): Forgotten) {
    change(|folders| {
        // It may have been opened again in another window.
        if !folders.contains(&folder) {
            folders.insert(place.min(folders.len()), folder);
            folders.truncate(KEPT);
        }
    });
    show(ui);
    ui.invoke_hide_undo();
}

fn take_out(folders: &mut Vec<String>, folder: &str) -> Option<Forgotten> {
    let place = folders.iter().position(|other| other == folder)?;
    Some((place, folders.remove(place)))
}

/// Reads the list again, because another window may have changed it.
pub(crate) fn show(ui: &AppWindow) {
    let folders = {
        let _file = FILE.lock().unwrap_or_else(PoisonError::into_inner);
        read().unwrap_or_default()
    };
    let rows = folders.into_iter().map(|path| RecentFolder {
        name: name(&path).into(),
        path: path.into(),
    });
    ui.set_recent_folders(ModelRc::new(VecModel::from_iter(rows)));
}

/// Puts a folder first. In the background, because the first photo is on its way.
pub(crate) fn remember(folder: &Path) {
    // A name that is not text could not be opened again, nor one that takes two lines, as Linux
    // allows.
    if folder
        .to_str()
        .is_none_or(|name| name.contains(['\n', '\r']))
    {
        return;
    }
    let folder = display_path(folder);
    let writing = Writing::begin();
    std::thread::spawn(move || {
        let _writing = writing;
        change(|folders| put_first(folders, folder));
    });
}

fn put_first(folders: &mut Vec<String>, folder: String) {
    folders.retain(|other| *other != folder);
    folders.insert(0, folder);
    folders.truncate(KEPT);
}

/// The last part of a path, or all of it for a drive.
fn name(path: &str) -> String {
    let last = Path::new(path).file_name();
    last.map_or_else(|| path.to_owned(), |last| last.to_string_lossy().into())
}

fn parse(text: &str) -> Vec<String> {
    let lines = text.lines().filter(|line| !line.trim().is_empty());
    lines.take(KEPT).map(str::to_owned).collect()
}

/// Nothing while the file cannot be read, so that the list is not taken for an empty one.
fn read() -> Option<Vec<String>> {
    match std::fs::read(settings_file("folders.txt")?) {
        Ok(saved) => Some(parse(&String::from_utf8_lossy(&saved))),
        Err(error) if error.kind() == ErrorKind::NotFound => Some(Vec::new()),
        Err(_) => None,
    }
}

/// Whatever is in the file, and what a program that was ended while writing left behind.
fn clear() -> std::io::Result<()> {
    let _file = FILE.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(file) = settings_file("folders.txt") else {
        return Ok(());
    };
    let folder = file.parent().and_then(|folder| folder.read_dir().ok());
    for entry in folder.into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("folders.") && name.ends_with(".new") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    match std::fs::remove_file(file) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Whether the list is saved as it was edited.
fn change(edit: impl FnOnce(&mut Vec<String>)) -> bool {
    let _file = FILE.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(file) = settings_file("folders.txt") else {
        return false;
    };
    let Some(before) = read() else {
        return false;
    };
    let mut folders = before.clone();
    edit(&mut folders);
    if folders == before {
        return true;
    }
    if folders.is_empty() {
        return std::fs::remove_file(file).is_ok();
    }
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    // In one step, because another window may read it at any time.
    let whole = file.with_extension(format!("{}.new", std::process::id()));
    let saved = std::fs::write(&whole, folders.join("\n") + "\n")
        .and_then(|()| std::fs::rename(&whole, &file))
        .is_ok();
    if !saved {
        let _ = std::fs::remove_file(whole);
    }
    saved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_opened_last_comes_first_and_only_once() {
        let mut folders = Vec::new();
        for folder in ["a", "b", "c", "b", "d", "e"] {
            put_first(&mut folders, folder.into());
        }
        assert_eq!(folders, ["e", "d", "b", "c"]);
        assert_eq!(take_out(&mut folders, "x"), None);
        assert_eq!(take_out(&mut folders, "b"), Some((2, "b".into())));
        folders.insert(2, "b".into());
        assert_eq!(parse(&(folders.join("\r\n") + "\r\n\r\n")), folders);
    }

    #[test]
    fn a_folder_goes_by_its_own_name_and_a_drive_by_its_letter() {
        if cfg!(windows) {
            assert_eq!(name(r"C:\相片\京都 2026"), "京都 2026");
            assert_eq!(name(r"D:\"), r"D:\");
            assert_eq!(name(r"\\server\photos\trip"), "trip");
        } else {
            assert_eq!(name("/home/me/相片/京都 2026"), "京都 2026");
            assert_eq!(name("/"), "/");
        }
    }
}
