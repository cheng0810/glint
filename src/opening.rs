//! File drops and command-line paths share the same asynchronous open pipeline.
use crate::{AppWindow, Event, Events, PhotoLoader, scan, window_state::Tracker};
use slint::ComponentHandle;
use slint::winit_030::{
    EventResult, WinitWindowAccessor,
    winit::{
        event::{ElementState, MouseButton, TouchPhase, WindowEvent},
        keyboard::{Key, NamedKey},
    },
};
use std::cell::Cell;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    rc::Rc,
};

/// Opens the photo named after it in the editor. Glisten calls Glint this way.
const EDIT_ARGUMENT: &str = "--edit";

pub struct Album {
    pub folder: PathBuf,
    pub files: Vec<PathBuf>,
    pub selected: usize,
    /// A photo was named, not only its folder.
    pub named: bool,
}

pub fn read_target(path: &Path) -> Result<Album, String> {
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    if path.is_dir() {
        return scan(&path).map(|files| Album {
            folder: path,
            files,
            selected: 0,
            named: false,
        });
    }
    if !path.is_file() || !supported(&path) {
        return Err(crate::lang::tr(
            "目前支援 JPEG、PNG、WebP、BMP、GIF、TIFF、HEIC／HEIF 圖片或資料夾",
            "Glint opens JPEG, PNG, WebP, BMP, GIF, TIFF and HEIC/HEIF pictures, and folders",
        )
        .into());
    }
    let folder = path
        .parent()
        .ok_or(crate::lang::tr(
            "找不到圖片所在資料夾",
            "The picture's folder was not found",
        ))?
        .to_path_buf();
    // An individually readable file remains usable even if its parent cannot be listed.
    let mut files = scan(&folder).unwrap_or_default();
    let selected = match files.iter().position(|p| p == &path) {
        Some(index) => index,
        None => {
            files.push(path);
            files.len() - 1
        }
    };
    Ok(Album {
        folder,
        files,
        selected,
        named: true,
    })
}

/// What the arguments ask for: a photo or folder, and whether to edit it at once.
pub fn target(mut arguments: impl Iterator<Item = OsString>) -> (Option<OsString>, bool) {
    match arguments.next() {
        Some(first) if first == EDIT_ARGUMENT => {
            let target = arguments.next();
            let edit = target.is_some();
            (target, edit)
        }
        first => (first, false),
    }
}

pub fn supported(path: &Path) -> bool {
    crate::formats::name(path).is_some()
}

pub fn next_request(request: &Cell<u64>) -> u64 {
    if request.get() != 0 {
        // A later open supersedes the launch photo, even if its decode is still running.
        crate::first_look::finish();
    }
    let id = request.get().wrapping_add(1);
    request.set(id);
    id
}

/// Starts decoding the target as soon as it is known, before the album reaches the UI.
pub fn open_in_background(path: PathBuf, id: u64, tx: Events, loader: PhotoLoader) {
    std::thread::spawn(move || {
        // A named file does not need to wait for its folder listing.
        if let Ok(target) = path.canonicalize() {
            if target.is_file() && supported(&target) {
                loader.warm_named(target);
            }
        }
        let result = read_target(&path);
        if let Some(selected) = result
            .as_ref()
            .ok()
            .and_then(|album| album.files.get(album.selected))
        {
            loader.warm(selected.clone());
        }
        let _ = tx.send(Event::Folder(id, Some(result)));
    });
}

pub fn request_open(
    ui: &AppWindow,
    path: PathBuf,
    tx: &Events,
    loader: &PhotoLoader,
    request: &Cell<u64>,
) {
    if ui.get_editing() {
        let hint = crate::lang::tr(
            "請先退出編輯，再開啟其他圖片",
            "Exit the editor before opening another picture",
        );
        // The status line may still hold the result of a batch.
        ui.invoke_show_toast(hint.into(), false);
        return;
    }
    let id = next_request(request);
    ui.set_picking(true);
    ui.set_status(crate::lang::tr("正在開啟…", "Opening…").into());
    open_in_background(path, id, tx.clone(), loader.clone());
}

/// A desktop on Linux may resize the window first and only then say that it is not maximized.
#[cfg(target_os = "linux")]
const SETTLING: std::time::Duration = std::time::Duration::from_millis(100);

fn follow_window(ui: &AppWindow, tracker: &Tracker) {
    tracker.update(ui);
    // Slint learns of the new state only after this hook returns.
    let maximized = ui
        .window()
        .with_winit_window(|window| window.is_maximized());
    ui.set_window_maximized(maximized.unwrap_or(false));
}

/// Lets go of the photo or the zoom slider, because the release may go to another window. Without
/// it, Slint would also give the next press to what was held.
pub(crate) fn leave_window(ui: &AppWindow) {
    if ui.get_holding() {
        let exited = slint::platform::WindowEvent::PointerExited;
        ui.window().dispatch_event(exited);
    }
}

pub type DropHandler = Rc<dyn Fn(&WindowEvent) -> EventResult>;
pub fn install(
    ui: &AppWindow,
    tx: Events,
    loader: PhotoLoader,
    request: Rc<Cell<u64>>,
    tracker: Rc<Tracker>,
) -> DropHandler {
    let weak = ui.as_weak();
    #[cfg(target_os = "linux")]
    let settled = slint::Timer::default();
    let fingers = Cell::new(0_u32);
    let handler: DropHandler = Rc::new(move |event| {
        let Some(ui) = weak.upgrade() else {
            return EventResult::Propagate;
        };
        #[cfg(target_os = "linux")]
        crate::linux::title_bar::follow_pointer(&ui, event);
        match event {
            WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                follow_window(&ui, &tracker);
                #[cfg(target_os = "linux")]
                {
                    let (weak, tracker) = (weak.clone(), tracker.clone());
                    settled.start(slint::TimerMode::SingleShot, SETTLING, move || {
                        if let Some(ui) = weak.upgrade() {
                            follow_window(&ui, &tracker);
                        }
                    });
                }
                return EventResult::Propagate;
            }
            // The choice may have been made in Windows meanwhile.
            WindowEvent::Focused(true) => {
                if ui.get_settings_open() {
                    ui.invoke_check_default_app();
                }
                ui.global::<crate::Theme>()
                    .set_moves(crate::shell_actions::animations_shown());
                return EventResult::Propagate;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let position = position.to_logical::<f32>(ui.window().scale_factor().into());
                ui.invoke_pointer_moved(position.x, position.y);
                return EventResult::Propagate;
            }
            // Only once every finger is up, or a tap would press a control that is not seen yet.
            WindowEvent::Touch(touch) => {
                match touch.phase {
                    TouchPhase::Started => fingers.set(fingers.get() + 1),
                    TouchPhase::Moved => {}
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        fingers.set(fingers.get().saturating_sub(1));
                        if fingers.get() == 0 {
                            ui.invoke_touched();
                        }
                    }
                }
                return EventResult::Propagate;
            }
            WindowEvent::CursorLeft { .. } => {
                ui.invoke_pointer_left();
                return EventResult::Propagate;
            }
            WindowEvent::Focused(false) => {
                fingers.set(0);
                leave_window(&ui);
                return EventResult::Propagate;
            }
            WindowEvent::HoveredFile(_) => ui.set_dragging_file(true),
            WindowEvent::HoveredFileCancelled => ui.set_dragging_file(false),
            WindowEvent::DroppedFile(path) => {
                ui.set_dragging_file(false);
                request_open(&ui, path.clone(), &tx, &loader, &request);
            }
            // Handled here so that it works wherever keyboard focus is.
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } if event.logical_key == Key::Named(NamedKey::F11) => {
                // Regaining focus reports keys still held as synthetic presses.
                if event.state == ElementState::Pressed
                    && !event.repeat
                    && !is_synthetic
                    && !ui.get_confirm_discard()
                {
                    ui.invoke_toggle_fullscreen();
                }
            }
            WindowEvent::MouseInput {
                state,
                button: button @ (MouseButton::Back | MouseButton::Forward),
                ..
            } => {
                if *state == ElementState::Pressed {
                    ui.invoke_side_button(if *button == MouseButton::Back { -1 } else { 1 });
                }
            }
            _ => return EventResult::Propagate,
        }
        EventResult::PreventDefault
    });
    let on_event = handler.clone();
    ui.window()
        .on_winit_window_event(move |_, event| on_event(event));
    handler
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_first_argument_asks_for_the_editor() {
        let read = |arguments: &[&str]| {
            let (path, edit) = target(arguments.iter().map(OsString::from));
            (path.map(|path| path.into_string().unwrap()), edit)
        };
        assert_eq!(read(&[]), (None, false));
        assert_eq!(read(&["a b.png"]), (Some("a b.png".into()), false));
        assert_eq!(read(&["--edit", "a b.png"]), (Some("a b.png".into()), true));
        assert_eq!(read(&["a.png", "--edit"]), (Some("a.png".into()), false));
        assert_eq!(read(&["--edit"]), (None, false));
    }

    #[test]
    fn file_target_selects_exact_image_and_keeps_neighbors() {
        let folder = PathBuf::from("test-output").join(format!("拖曳 圖片-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for file in ["01.jpg", "中間.PNG", "最後.jpeg", "ignored.txt"] {
            std::fs::write(folder.join(file), []).unwrap();
        }
        let target = folder.join("中間.PNG");
        let album = read_target(&target).unwrap();
        assert_eq!(album.files.len(), 3);
        assert_eq!(album.files[album.selected], target.canonicalize().unwrap());
        assert!(album.named);
        let whole = read_target(&folder).unwrap();
        assert_eq!((whole.selected, whole.named), (0, false));
        assert!(read_target(&folder.join("ignored.txt")).is_err());
        assert!(read_target(&folder.join("missing.png")).is_err());
        // Only the test-owned directory is removed.
        std::fs::remove_dir_all(folder).unwrap();
    }
}
