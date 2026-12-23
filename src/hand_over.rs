//! Hands the photo on screen to other programs, the desktop and the printer.
use crate::{AppWindow, Event, Events, State, editing, share, shell_actions, window_state};
use image::RgbaImage;
use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

const QUALITY: u8 = 95;
/// Enough for a 4K display. Windows shrinks larger pictures itself, and less well.
const WALLPAPER_SIDE: u32 = 3840;
/// What Windows' print dialog reads without extra codecs.
const PRINTABLE: [&str; 7] = ["jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff"];
/// Written for printing, and deleted when Glint closes.
const PRINT_FILE: &str = "print.jpg";
static PRINT_FILE_WRITTEN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq)]
enum Action {
    OpenWith,
    Wallpaper,
    Print,
}

/// The photo as it is shown, in a file of Glint's own.
fn write_shown(
    pixels: &SharedPixelBuffer<Rgba8Pixel>,
    turns: i32,
    longest: u32,
    name: &str,
) -> Result<PathBuf, String> {
    let target = window_state::settings_file(name).ok_or("找不到使用者資料夾")?;
    if let Some(folder) = target.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let image = RgbaImage::from_raw(pixels.width(), pixels.height(), pixels.as_bytes().to_vec())
        .ok_or("影像資料不完整")?;
    let shown = share::fit(share::upright(&image, turns), longest);
    let (bytes, _) = editing::jpeg(&shown, QUALITY, None)?;
    std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
    Ok(target)
}

/// Whether Windows prints the file itself the way it is shown.
fn prints_as_is(path: &Path, turns: i32) -> bool {
    turns == 0
        && path.extension().is_some_and(|extension| {
            PRINTABLE
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

fn perform(
    action: Action,
    path: &Path,
    pixels: Option<SharedPixelBuffer<Rgba8Pixel>>,
    turns: i32,
) -> Result<(), String> {
    let shown = || pixels.as_ref().ok_or_else(|| "影像資料不完整".to_string());
    let file = match action {
        Action::OpenWith => path.to_path_buf(),
        Action::Wallpaper => write_shown(shown()?, turns, WALLPAPER_SIDE, "wallpaper.jpg")?,
        Action::Print if prints_as_is(path, turns) => path.to_path_buf(),
        Action::Print => {
            PRINT_FILE_WRITTEN.store(true, Ordering::Relaxed);
            write_shown(shown()?, turns, 0, PRINT_FILE)?
        }
    };
    #[cfg(feature = "self-test")]
    if std::env::var_os("GLINT_SELF_TEST").is_some() {
        return Ok(());
    }
    match action {
        Action::OpenWith => shell_actions::open_with(&file),
        Action::Wallpaper => shell_actions::set_wallpaper(&file),
        Action::Print => shell_actions::print(&file),
    }
}

fn start(ui: &AppWindow, state: &State, tx: &Events, action: Action) {
    let Some(path) = state.files.get(state.index).cloned() else {
        return;
    };
    let pixels = match action {
        Action::OpenWith => None,
        Action::Wallpaper | Action::Print => ui.get_photo().to_rgba8(),
    };
    let turns = ui.get_quarter_turns();
    let tx = tx.clone();
    // The chooser stays open as long as the user likes, so it keeps nothing waiting.
    if action != Action::OpenWith {
        ui.set_filing(true);
    }
    std::thread::spawn(move || {
        let result = perform(action, &path, pixels, turns);
        let message = match (action, result) {
            (Action::Wallpaper, Ok(())) => Ok("已設為桌布"),
            (_, Ok(())) => Ok(""),
            (Action::OpenWith, Err(error)) => Err(format!("無法開啟：{error}")),
            (Action::Wallpaper, Err(error)) => Err(format!("無法設為桌布：{error}")),
            (Action::Print, Err(error)) => Err(format!("無法列印：{error}")),
        };
        let _ = tx.send(Event::HandedOver(action != Action::OpenWith, message));
    });
}

pub(crate) fn install(ui: &AppWindow, state: &Rc<RefCell<State>>, tx: &Events) {
    let connect = |action| {
        let (weak, state, tx) = (ui.as_weak(), state.clone(), tx.clone());
        move || {
            if let Some(ui) = weak.upgrade() {
                start(&ui, &state.borrow(), &tx, action);
            }
        }
    };
    ui.on_open_with(connect(Action::OpenWith));
    ui.on_set_wallpaper(connect(Action::Wallpaper));
    ui.on_print_photo(connect(Action::Print));
}

/// The print dialog runs inside Glint, so nothing needs the file any more.
pub(crate) fn clean_up() {
    if PRINT_FILE_WRITTEN.load(Ordering::Relaxed) {
        if let Some(file) = window_state::settings_file(PRINT_FILE) {
            let _ = std::fs::remove_file(file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_upright_common_formats_are_printed_directly() {
        assert!(prints_as_is(Path::new("a.JPG"), 0));
        assert!(!prints_as_is(Path::new("a.jpg"), 1));
        assert!(!prints_as_is(Path::new("a.heic"), 0));
        assert!(!prints_as_is(Path::new("a.webp"), 0));
    }
}
