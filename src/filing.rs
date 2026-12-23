//! Renaming the photo on screen, and copying or moving it to another folder.
use crate::{
    AppWindow, Event, Events, State, file_actions, photo_info::display_path, remove_photo,
    replace_album, request_info, scan,
};
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::Ordering,
};

pub enum Filed {
    /// The old path, the new one, and the folder's photos afterwards.
    Renamed(PathBuf, Result<(PathBuf, Vec<PathBuf>), String>),
    /// The selection it was asked for. Nothing when no folder was chosen.
    Copied(u64, Option<Result<PathBuf, String>>),
    Moved(PathBuf, Option<Result<PathBuf, String>>),
}

fn send_to(ui: &AppWindow, state: &State, tx: &Events, moving: bool) {
    let Some(path) = state.files.get(state.index).cloned() else {
        return;
    };
    let selection = state.generation.load(Ordering::Relaxed);
    let tx = tx.clone();
    ui.set_filing(true);
    std::thread::spawn(move || {
        let action = if moving {
            file_actions::move_to
        } else {
            file_actions::copy_to
        };
        let title = if moving {
            "移動到資料夾"
        } else {
            "複製到資料夾"
        };
        let result = choose_folder(title).map(|folder| action(&path, &folder));
        let _ = tx.send(Event::Filed(if moving {
            Filed::Moved(path, result)
        } else {
            Filed::Copied(selection, result)
        }));
    });
}

/// Windows opens the dialog at the folder used last, which suits sorting many photos.
fn choose_folder(title: &str) -> Option<PathBuf> {
    #[cfg(feature = "self-test")]
    if std::env::var_os("GLINT_SELF_TEST").is_some() {
        return Some(PathBuf::from("test-output/整理"));
    }
    rfd::FileDialog::new().set_title(title).pick_folder()
}

fn begin_rename(ui: &AppWindow, state: &State) {
    let Some(path) = state.files.get(state.index) else {
        return;
    };
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    ui.set_rename_text(stem.as_ref().into());
    ui.set_rename_extension(if extension.is_empty() {
        "".into()
    } else {
        format!(".{extension}").into()
    });
    ui.set_rename_error("".into());
    ui.set_rename_open(true);
}

fn rename(ui: &AppWindow, state: &State, tx: &Events) {
    let Some(path) = state.files.get(state.index).cloned() else {
        return;
    };
    let stem = ui.get_rename_text().to_string();
    let tx = tx.clone();
    ui.set_filing(true);
    std::thread::spawn(move || {
        let result = file_actions::rename(&path, &stem).map(|renamed| {
            // Sorting by date or size reads the files, so it happens here.
            let files = renamed.parent().map(scan).and_then(Result::ok);
            (renamed, files.unwrap_or_default())
        });
        let _ = tx.send(Event::Filed(Filed::Renamed(path, result)));
    });
}

/// Keeps the photo on screen, with its turn, under its new name and in its new place.
fn show_renamed(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    tx: &Events,
    old: &Path,
    renamed: PathBuf,
    scanned: Vec<PathBuf>,
) {
    let files = {
        let mut state = state.borrow_mut();
        // Another folder may have been opened meanwhile.
        let Some(place) = state.files.iter().position(|file| file == old) else {
            return;
        };
        let turns = old.file_name().and_then(|name| state.turns.remove(name));
        if let (Some(turns), Some(name)) = (turns, renamed.file_name()) {
            state.turns.insert(name.to_owned(), turns);
        }
        let mut files = state.files.to_vec();
        files[place] = renamed.clone();
        state.files = files.clone().into();
        if place == state.index {
            let name = renamed.file_name().unwrap_or_default().to_string_lossy();
            ui.set_filename(name.as_ref().into());
            ui.set_info_path(display_path(&renamed).into());
        }
        // The list may be missing it when the folder cannot be read.
        if scanned.contains(&renamed) {
            scanned
        } else {
            files
        }
    };
    replace_album(ui, state, files);
    if ui.get_info_open() {
        request_info(ui, &mut state.borrow_mut(), tx);
    }
}

pub(crate) fn finished(ui: &AppWindow, state: &Rc<RefCell<State>>, tx: &Events, filed: Filed) {
    ui.set_filing(false);
    match filed {
        Filed::Renamed(old, Ok((renamed, files))) => {
            ui.set_rename_open(false);
            show_renamed(ui, state, tx, &old, renamed, files);
        }
        Filed::Renamed(_, Err(error)) => {
            if ui.get_rename_open() {
                ui.set_rename_error(error.into());
            } else {
                ui.set_status(format!("無法重新命名：{error}").into());
            }
        }
        Filed::Copied(selection, Some(result)) => {
            // A message about another photo must not replace what this one shows.
            if selection == state.borrow().generation.load(Ordering::Relaxed) {
                ui.set_status(match result {
                    Ok(path) => format!("已複製到：{}", display_path(&path)).into(),
                    Err(error) => format!("無法複製：{error}").into(),
                });
            }
        }
        Filed::Moved(old, Some(Ok(_))) => remove_photo(ui, state, &old),
        Filed::Moved(_, Some(Err(error))) => {
            ui.set_status(format!("無法移動：{error}").into());
        }
        Filed::Copied(_, None) | Filed::Moved(_, None) => {}
    }
}

pub(crate) fn install(ui: &AppWindow, state: &Rc<RefCell<State>>, tx: &Events) {
    let connect = |action: fn(&AppWindow, &State, &Events)| {
        let (weak, state, tx) = (ui.as_weak(), state.clone(), tx.clone());
        move || {
            if let Some(ui) = weak.upgrade() {
                action(&ui, &state.borrow(), &tx);
            }
        }
    };
    ui.on_begin_rename(connect(|ui, state, _| begin_rename(ui, state)));
    ui.on_rename_photo(connect(rename));
    ui.on_copy_to_folder(connect(|ui, state, tx| send_to(ui, state, tx, false)));
    ui.on_move_to_folder(connect(|ui, state, tx| send_to(ui, state, tx, true)));
}
