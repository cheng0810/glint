//! Hands the photo on screen to other programs, the desktop and the printer.
use crate::{
    AppWindow, Event, Events, State, detail::Shown, editing, share, shell_actions, window_state,
};
use image::{ImageDecoder, ImageReader, RgbaImage, metadata::Orientation};
use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer};
use std::{
    cell::RefCell,
    io::Write,
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

const QUALITY: u8 = 95;
/// Enough for a 4K display. Windows shrinks larger pictures itself, and less well.
const WALLPAPER_SIDE: u32 = 3840;
/// What Windows' print dialog reads without extra codecs.
const PRINTABLE: [&str; 7] = ["jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff"];
/// Extensions for a JPEG, in case another program took over printing the first.
const JPEG_NAMES: [&str; 3] = ["jpg", "jfif", "jpe"];
/// Pictures written for printing start with this. The uninstaller knows it too.
const PRINT_PREFIX: &str = "print-";
/// Older ones were left behind by a crash.
const PRINT_FILE_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const PRINT_ARGUMENT: &str = "--print";
const PRINT_STARTED: &str = "ok";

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
    let target = window_state::settings_file(name).ok_or(crate::lang::tr(
        "找不到使用者資料夾",
        "The user folder was not found",
    ))?;
    if let Some(folder) = target.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let image =
        RgbaImage::from_raw(pixels.width(), pixels.height(), pixels.as_bytes().to_vec()).ok_or(
            crate::lang::tr("影像資料不完整", "The image data is incomplete"),
        )?;
    let shown = share::fit(share::upright(&image, turns), longest);
    let (bytes, _) = editing::jpeg(&shown, QUALITY, None)?;
    std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
    Ok(target)
}

/// Whether the pixels are stored the way they are shown.
fn stored_upright(path: &Path) -> bool {
    let decoder = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map(ImageReader::into_decoder);
    let Ok(Ok(mut decoder)) = decoder else {
        return false;
    };
    matches!(decoder.orientation(), Ok(Orientation::NoTransforms))
}

fn is_print_file(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with(PRINT_PREFIX)
        && window_state::settings_file(&name).is_some_and(|own| own == path)
}

/// Only if Glint wrote it, and not a photo that is printed as it is.
pub(crate) fn delete_print_file(path: &Path) {
    if is_print_file(path) {
        let _ = std::fs::remove_file(path);
    }
}

fn delete_old_print_files() {
    let folder = window_state::settings_file("").and_then(|folder| folder.read_dir().ok());
    for entry in folder.into_iter().flatten().flatten() {
        let age = entry.metadata().and_then(|data| data.modified());
        let old = age.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > PRINT_FILE_AGE));
        if old && is_print_file(&entry.path()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// A picture of its own for each print, because several dialogs may be open.
fn write_print_file(pixels: &SharedPixelBuffer<Rgba8Pixel>, turns: i32) -> Result<PathBuf, String> {
    static WRITTEN: AtomicU32 = AtomicU32::new(0);
    delete_old_print_files();
    let extension = JPEG_NAMES
        .into_iter()
        .find(|extension| shell_actions::windows_prints(extension))
        .ok_or(crate::lang::tr(
            "這台電腦沒有 Windows 的列印圖片功能",
            "This PC does not have the Windows picture printing dialog",
        ))?;
    let number = WRITTEN.fetch_add(1, Ordering::Relaxed);
    let name = format!("{PRINT_PREFIX}{}-{number}.{extension}", std::process::id());
    write_shown(pixels, turns, 0, &name)
}

/// Whether the arguments ask for `print_in_background`, with the file to print.
pub(crate) fn print_request() -> Option<PathBuf> {
    let mut arguments = std::env::args_os().skip(1);
    let asked = arguments
        .next()
        .is_some_and(|first| first == PRINT_ARGUMENT);
    arguments.next().filter(|_| asked).map(PathBuf::from)
}

/// Runs in a process of its own. The dialog of Windows lives inside the process that opened it, so
/// closing Glint would cut off a photo that is still printing.
pub(crate) fn print_in_background(file: &Path) {
    let result = shell_actions::print(file);
    let answer = result.as_ref().err().map_or(PRINT_STARTED, |error| error);
    // Glint may have been closed meanwhile, which must not stop the print.
    let _ = writeln!(std::io::stdout(), "{answer}");
    if result.is_ok() {
        shell_actions::wait_for_windows();
    }
    delete_print_file(file);
}

/// Returns once the dialog is closed. The desktop prints on without Glint.
#[cfg(target_os = "linux")]
use shell_actions::print;

/// Returns once the dialog has been asked for.
#[cfg(not(target_os = "linux"))]
fn print(file: &Path) -> Result<(), String> {
    use std::{
        ffi::OsStr,
        io::BufRead,
        process::{Command, Stdio},
    };
    let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
        .args([OsStr::new(PRINT_ARGUMENT), file.as_os_str()])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut answer = String::new();
    if let Some(output) = child.stdout.take() {
        let _ = std::io::BufReader::new(output).read_line(&mut answer);
    }
    match answer.trim() {
        PRINT_STARTED => Ok(()),
        "" => Err(crate::lang::tr("列印程序沒有回應", "The print dialog did not respond").into()),
        error => Err(error.into()),
    }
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

fn perform(action: Action, path: &Path, shown: Option<Shown>, turns: i32) -> Result<(), String> {
    let shown = || {
        shown
            .ok_or_else(|| {
                crate::lang::tr("影像資料不完整", "The image data is incomplete").to_string()
            })?
            .whole()
    };
    let file = match action {
        Action::OpenWith => path.to_path_buf(),
        Action::Wallpaper => write_shown(&shown()?, turns, WALLPAPER_SIDE, "wallpaper.jpg")?,
        Action::Print
            if cfg!(not(target_os = "linux"))
                && prints_as_is(path, turns)
                && path
                    .extension()
                    .is_some_and(|name| shell_actions::windows_prints(&name.to_string_lossy()))
                && stored_upright(path) =>
        {
            path.to_path_buf()
        }
        Action::Print => write_print_file(&shown()?, turns)?,
    };
    #[cfg(feature = "self-test")]
    if std::env::var_os("GLINT_SELF_TEST").is_some() {
        return Ok(());
    }
    match action {
        Action::OpenWith => shell_actions::open_with(&file),
        Action::Wallpaper => shell_actions::set_wallpaper(&file),
        Action::Print => print(&file),
    }
}

fn start(ui: &AppWindow, state: &State, tx: &Events, action: Action) {
    let Some(path) = state.files.get(state.index).cloned() else {
        return;
    };
    let shown = match action {
        Action::OpenWith => None,
        Action::Wallpaper | Action::Print => Shown::new(ui, &path),
    };
    let turns = ui.get_quarter_turns();
    let selection = state.generation.load(Ordering::Relaxed);
    let tx = tx.clone();
    // A dialog stays open as long as the user likes, so it keeps nothing waiting. On Linux
    // all have one, and GNOME's for the background does not even tell when Escape closes it.
    let in_dialog = action == Action::OpenWith || cfg!(target_os = "linux");
    if !in_dialog {
        ui.set_filing(true);
    }
    std::thread::spawn(move || {
        let result = perform(action, &path, shown, turns);
        let message = match (action, result) {
            (Action::Wallpaper, Ok(())) => Ok(crate::lang::tr("已設為桌布", "Set as background")),
            (_, Ok(())) => Ok(""),
            (Action::OpenWith, Err(error)) => {
                Err(crate::say!("無法開啟：{error}", "Unable to open: {error}"))
            }
            (_, Err(error)) if error == crate::recycle::cancelled() => Ok(""),
            (Action::Wallpaper, Err(error)) => Err(crate::say!(
                "無法設為桌布：{error}",
                "Unable to set as background: {error}"
            )),
            (Action::Print, Err(error)) => {
                Err(crate::say!("無法列印：{error}", "Unable to print: {error}"))
            }
        };
        let _ = tx.send(Event::HandedOver(selection, !in_dialog, message));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_own_print_files_are_deleted() {
        let own = window_state::settings_file("print-1-0.jpg").unwrap();
        assert!(is_print_file(&own));
        assert!(!is_print_file(&own.with_file_name("wallpaper.jpg")));
        assert!(!is_print_file(Path::new("C:/photos/print-1-0.jpg")));
    }

    #[test]
    fn only_upright_common_formats_are_printed_directly() {
        assert!(prints_as_is(Path::new("a.JPG"), 0));
        assert!(!prints_as_is(Path::new("a.jpg"), 1));
        assert!(!prints_as_is(Path::new("a.heic"), 0));
        assert!(!prints_as_is(Path::new("a.webp"), 0));
    }
}
