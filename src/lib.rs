use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ffi::OsString,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

slint::include_modules!();
mod animation;
mod annotate;
mod batch;
mod callbacks;
#[cfg_attr(target_os = "linux", path = "linux/clipboard.rs")]
mod clipboard;
mod color;
mod compare;
mod crew;
mod decode;
mod default_app;
mod detail;
mod early_photo;
mod editing;
mod editor_document;
mod editor_geometry;
mod editor_ui;
mod editor_worker;
mod events;
mod exif_copy;
mod file_actions;
mod file_order;
mod filing;
#[cfg_attr(target_os = "linux", path = "linux/first_look.rs")]
mod first_look;
#[cfg_attr(target_os = "linux", path = "linux/folder_watch.rs")]
mod folder_watch;
mod fonts;
mod formats;
mod hand_over;
mod heic;
mod heif_color;
mod lang;
#[cfg(target_os = "linux")]
mod linux;
mod marks;
mod opening;
mod palette;
mod photo_info;
mod photo_loader;
mod recent;
#[cfg_attr(target_os = "linux", path = "linux/recycle.rs")]
mod recycle;
mod reduced_jpeg;
#[cfg_attr(target_os = "linux", path = "linux/reveal.rs")]
mod reveal;
mod settings;
mod shape_edit;
mod share;
#[cfg_attr(target_os = "linux", path = "linux/shell_actions.rs")]
mod shell_actions;
mod slideshow;
mod startup_metrics;
mod thumbnail_cache;
mod title_bar;
mod updates;
#[cfg_attr(target_os = "linux", path = "linux/web.rs")]
mod web;
mod window_state;
mod zoom;
use animation::{Frames, animate, may_animate, read_animation_later};
#[cfg(test)]
pub(crate) use decode::decode;
pub(crate) use decode::{Pixels, read_image};
use photo_loader::{PhotoLoader, Selection, ThumbnailJob, ThumbnailWorkers};
use thumbnail_cache::ThumbnailCache;

#[cfg(feature = "self-test")]
mod editing_test;
#[cfg(feature = "self-test")]
mod readme_shots;
#[cfg(feature = "self-test")]
mod self_test;
#[cfg(feature = "self-test")]
mod viewing_test;

pub(crate) const THUMBNAIL_WIDTH: u32 = 144;
pub(crate) const THUMBNAIL_HEIGHT: u32 = 112;

fn scan(folder: &Path) -> Result<Vec<PathBuf>, String> {
    loop {
        let order = file_order::current();
        let files = scan_in(folder, order)?;
        // Another order may have been chosen while the folder was read.
        if order == file_order::current() {
            return Ok(files);
        }
    }
}

fn scan_in(folder: &Path, order: file_order::Order) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if entry.file_type().map_err(|e| e.to_string())?.is_file() && opening::supported(&path) {
            files.push((file_order::rank(order, &entry), path));
        }
    }
    files.sort_by_cached_key(|(rank, path)| (*rank, file_order::key(path)));
    if order == file_order::Order::NameReversed {
        files.reverse();
    }
    Ok(files.into_iter().map(|(_, path)| path).collect())
}

fn thumbnail_range(index: usize, count: usize) -> std::ops::Range<usize> {
    let start = index.saturating_sub(4).min(count.saturating_sub(9));
    start..(start + 9).min(count)
}

enum Event {
    Folder(u64, Option<Result<opening::Album, String>>),
    /// A small stand-in, with the size of the photo it stands for.
    Preview(u64, Pixels, (u32, u32)),
    Photo(u64, Result<Pixels, String>, photo_info::Basic),
    /// Every pixel of the photo that is on the screen already.
    Whole(u64, Pixels),
    /// The same for the pinned photo, by its file name.
    PinnedWhole(OsString, Pixels),
    Info(u64, u64, photo_info::Details),
    Thumb(u64, usize, Result<Pixels, String>),
    /// The same for the view of all selected photos.
    LargeThumb(u64, usize, Result<Pixels, String>),
    Deleted(Deletion),
    Restored(Restoration),
    Copied(u64, u64, Result<(), String>),
    Filed(filing::Filed),
    /// Which of how many selected photos it is at.
    Working(Work, usize, usize),
    /// How many of how many photos have been exported.
    Exporting(usize, usize),
    /// Whether file actions waited for it, and what to say.
    /// The selection it was asked for, whether Glint waited, and what to say.
    HandedOver(u64, bool, Result<&'static str, String>),
    /// The selection it was asked for, and the copy with whether its EXIF was kept.
    Shared(u64, Option<Result<(PathBuf, bool), String>>),
    /// The folder, which may have been renamed, and its photos. A folder that is gone has none.
    FolderChanged(u64, PathBuf, Vec<PathBuf>),
    /// Asks again whether a held folder change can be taken on.
    FolderHeld(u64),
    Animation(u64, Frames),
    Update(updates::Found),
}

#[derive(Clone, Copy, PartialEq)]
enum Work {
    Copying,
    Moving,
    Deleting,
}

/// Photos on their way to the Recycle Bin, together.
struct Deletion {
    album: u64,
    gone: Vec<recycle::Recycled>,
    failed: usize,
    first_error: String,
}

/// Photos on their way back.
struct Restoration {
    /// The open request whose album they were deleted from.
    id: u64,
    back: Vec<PathBuf>,
    /// Those that may return another time.
    kept: Vec<recycle::Recycled>,
    failed: usize,
    first_error: Option<recycle::RestoreError>,
    /// The folder's photos afterwards.
    files: Vec<PathBuf>,
}

thread_local! {
    static EVENT_HANDLER: RefCell<Option<Box<dyn FnMut()>>> = const { RefCell::new(None) };
}

fn dispatch_events() {
    EVENT_HANDLER.with(|handler| {
        if let Ok(mut handler) = handler.try_borrow_mut() {
            if let Some(handler) = handler.as_mut() {
                handler();
            }
        }
    });
}

/// Before the backend exists this fails; `run` drains those events once it does.
fn dispatch_soon() {
    let _ = slint::invoke_from_event_loop(dispatch_events);
}

/// Wakes the event loop for each result, so an idle viewer runs no polling timer.
#[derive(Clone)]
struct Events(mpsc::SyncSender<Event>);
impl Events {
    fn send(&self, event: Event) -> Result<(), mpsc::SendError<Event>> {
        self.0.send(event)?;
        dispatch_soon();
        Ok(())
    }

    /// Drops the event when the channel is full, so work goes on after the window has closed.
    fn offer(&self, event: Event) {
        if self.0.try_send(event).is_ok() {
            dispatch_soon();
        }
    }
}

struct State {
    files: Arc<Vec<PathBuf>>,
    index: usize,
    generation: Arc<AtomicU64>,
    loader: PhotoLoader,
    thumbnail_workers: ThumbnailWorkers,
    album: u64,
    thumbnails: Rc<VecModel<Thumbnail>>,
    thumbnail_cache: ThumbnailCache<slint::Image>,
    /// The open folder, followed when it is renamed.
    folder: PathBuf,
    watch: Option<folder_watch::Watch>,
    /// The photo that was the last to be moved away or deleted here.
    removed: Option<PathBuf>,
    /// The newest folder and its contents, waiting for the editor to close.
    held_files: Option<(PathBuf, Vec<PathBuf>)>,
    /// The open request whose album is shown. Later requests may fail or be cancelled.
    shown_request: u64,
    /// The photo being copied and how far it is turned.
    copying: Option<(PathBuf, i32)>,
    copy_request: Arc<AtomicU64>,
    /// The only owner of the frames playing, so leaving the photo frees them at once.
    playing: Option<Frames>,
    /// Clockwise quarter turns of the photos turned in the open folder, by file name.
    turns: HashMap<OsString, i32>,
    marks: marks::Marks,
    /// The file name of the photo being compared with, while the pair is open.
    pinned: Option<OsString>,
    /// Whether every pixel of the pinned photo is there or on its way.
    pinned_whole: bool,
    /// Photos deleted from the open folder that can be brought back, those deleted together in one
    /// step, newest last.
    deleted: Vec<Vec<recycle::Recycled>>,
    info_worker: Option<photo_info::Worker>,
    info_request: u64,
    /// A failure to show once the photo has loaded.
    notice: String,
    /// No photo of the open folder has been on screen yet, so there is no view to keep.
    fresh: bool,
    to_edit: Option<ToEdit>,
    /// The last folder taken off the start screen, until another one is opened.
    forgotten: Option<recent::Forgotten>,
}

/// The photo that Glint was started to edit, until it is on screen or another one is chosen.
#[derive(Clone, Copy, PartialEq)]
enum ToEdit {
    /// The one named by this open request.
    Album(u64),
    /// The one of this selection.
    Photo(u64),
}

fn prepare_thumbnails(state: &mut State, index: usize) -> Vec<usize> {
    // Keep the strip stationary while selecting any currently visible photo.
    let visible = state.thumbnails.row_data(0).map(|thumb| {
        let start = thumb.index as usize;
        start..start + state.thumbnails.row_count()
    });
    let range = visible
        .filter(|range| {
            range.contains(&index)
                && !(index == range.end - 1 && range.end < state.files.len())
                && !(index == range.start && range.start > 0)
        })
        .unwrap_or_else(|| thumbnail_range(index, state.files.len()));
    let mut missing = Vec::new();
    for (row, i) in range.clone().enumerate() {
        let cached = state.thumbnail_cache.get(i);
        if cached.is_none() {
            missing.push(i);
        }
        // Retain the existing row, image and hover state while its file is unchanged.
        if state
            .thumbnails
            .row_data(row)
            .is_some_and(|thumb| thumb.index == i as i32)
        {
            continue;
        }
        let thumb = Thumbnail {
            index: i as i32,
            label: state.files[i]
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .as_ref()
                .into(),
            image: cached.unwrap_or_default(),
            marked: state.marks.contains(&state.files[i]),
        };
        if row < state.thumbnails.row_count() {
            state.thumbnails.set_row_data(row, thumb);
        } else {
            state.thumbnails.push(thumb);
        }
    }
    while state.thumbnails.row_count() > range.len() {
        state.thumbnails.remove(state.thumbnails.row_count() - 1);
    }
    missing
}

fn accept_thumbnail(state: &mut State, album: u64, index: usize, image: slint::Image) {
    if album != state.album {
        return;
    }
    state.thumbnail_cache.insert(index, image.clone());
    for row in 0..state.thumbnails.row_count() {
        if let Some(mut thumb) = state.thumbnails.row_data(row) {
            if thumb.index == index as i32 {
                thumb.image = image;
                state.thumbnails.set_row_data(row, thumb);
                break;
            }
        }
    }
}

fn request_info(ui: &AppWindow, state: &mut State, tx: &Events) {
    state.info_request = state.info_request.wrapping_add(1);
    ui.set_info_fields(ModelRc::default());
    ui.set_info_notice("".into());
    ui.set_info_loading(false);
    if !ui.get_info_open() || state.files.is_empty() || ui.get_loading() {
        return;
    }
    let job = photo_info::Request {
        id: state.info_request,
        selection: state.generation.load(Ordering::Relaxed),
        path: state.files[state.index].clone(),
        // The panel describes the file, however it is turned.
        dimensions: (ui.get_image_width() > 0)
            .then(|| {
                turned(
                    (ui.get_image_width(), ui.get_image_height()),
                    ui.get_quarter_turns(),
                )
            })
            .map(|(width, height)| (width as u32, height as u32)),
    };
    ui.set_info_loading(true);
    state
        .info_worker
        .get_or_insert_with(|| photo_info::Worker::new(tx.clone()))
        .request(job);
}

/// Says what just happened, for a moment over the photo and then in the status line.
pub(crate) fn announce(ui: &AppWindow, message: impl Into<slint::SharedString>) {
    let message = message.into();
    ui.set_status(message.clone());
    ui.invoke_show_toast(message, false);
}

/// They are about the photo on screen, so they go when it does.
fn close_dialogs(ui: &AppWindow) {
    ui.set_share_open(false);
    ui.set_rename_open(false);
    ui.invoke_close_menu();
}

/// Shows a failure even when it arrives while the next photo loads, which clears the status.
pub(crate) fn report(ui: &AppWindow, state: &Rc<RefCell<State>>, message: String) {
    announce(ui, message.as_str());
    if ui.get_editing() {
        // Every editing preview replaces the status.
        ui.set_batch_note(message.as_str().into());
    }
    if ui.get_loading() {
        state.borrow_mut().notice = message;
    }
}

fn select(ui: &AppWindow, state: &Rc<RefCell<State>>, index: usize) {
    if ui.get_editing() {
        return;
    }
    let mut state = state.borrow_mut();
    if index >= state.files.len() {
        return;
    }
    close_dialogs(ui);
    // The next photo must not take over a view that lasts only while the button is held.
    ui.invoke_end_peek();
    let forward = index >= state.index;
    state.index = index;
    state.playing = None;
    let id = state.generation.fetch_add(1, Ordering::Relaxed) + 1;
    ui.set_current(index as i32);
    ui.set_filename(
        state.files[index]
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .as_ref()
            .into(),
    );
    ui.set_photo_summary("".into());
    ui.set_info_path(photo_info::display_path(&state.files[index]).into());
    ui.set_info_fields(ModelRc::default());
    ui.set_info_notice("".into());
    ui.set_info_loading(ui.get_info_open());
    // The previous photo stays until the next one is ready, so browsing never flashes empty.
    ui.set_loading(true);
    ui.set_preview_shown(false);
    ui.set_status("".into());
    ui.invoke_restart_slide();
    state.loader.select(Selection {
        id,
        files: state.files.clone(),
        index,
        forward,
    });
    let mut indexes = prepare_thumbnails(&mut state, index);
    marks::refresh(ui, &state);
    indexes.sort_by_key(|&i| std::cmp::Reverse(i.abs_diff(index)));
    state.thumbnail_workers.set_photo_shown(false);
    state.thumbnail_workers.request(ThumbnailJob {
        album: state.album,
        files: state.files.clone(),
        indexes,
    });
}

/// Moves the current photo to the Recycle Bin, one at a time and off the UI thread.
fn delete_selected(ui: &AppWindow, state: &State, tx: &Events) {
    // While a photo loads the previous one is still on screen, so the target would be unseen.
    let busy = ui.get_deleting()
        || ui.get_filing()
        || ui.get_editing()
        || ui.get_picking()
        || ui.get_loading();
    if busy || state.files.is_empty() {
        return;
    }
    delete_photos(ui, state, tx, vec![state.files[state.index].clone()]);
}

fn recycle_photo(path: &Path) -> Result<recycle::Recycled, String> {
    #[cfg(feature = "self-test")]
    if std::env::var_os("GLINT_SELF_TEST").is_some() {
        return recycle::fake::send(path);
    }
    recycle::send(path)
}

fn restore_photo(recycled: &recycle::Recycled) -> Result<(), recycle::RestoreError> {
    #[cfg(feature = "self-test")]
    if std::env::var_os("GLINT_SELF_TEST").is_some() {
        return recycle::fake::restore(recycled);
    }
    recycle::restore(recycled)
}

/// Moves photos to the Recycle Bin off the UI thread. They come back together too.
pub(crate) fn delete_photos(ui: &AppWindow, state: &State, tx: &Events, files: Vec<PathBuf>) {
    let mut deletion = Deletion {
        album: state.album,
        gone: Vec::new(),
        failed: 0,
        first_error: String::new(),
    };
    let tx = tx.clone();
    // Closing Glint must not leave half of them behind.
    let writing = filing::Writing::begin();
    ui.set_deleting(true);
    std::thread::spawn(move || {
        for (done, path) in files.iter().enumerate() {
            if files.len() > 1 {
                tx.offer(Event::Working(Work::Deleting, done + 1, files.len()));
            }
            match recycle_photo(path) {
                Ok(recycled) => deletion.gone.push(recycled),
                Err(error) => {
                    // Whoever refuses once is not asked about each of the others.
                    let stop = error == recycle::cancelled();
                    if deletion.failed == 0 {
                        deletion.first_error = error;
                    }
                    deletion.failed += 1;
                    if stop {
                        deletion.failed += files.len() - done - 1;
                        break;
                    }
                }
            }
        }
        // Nobody takes the result of a closed window, so closing must not wait for that.
        drop(writing);
        let _ = tx.send(Event::Deleted(deletion));
    });
}

/// Brings back what was deleted last from the open folder.
fn undo_delete(ui: &AppWindow, state: &mut State, tx: &Events) {
    if ui.get_deleting() || ui.get_filing() || ui.get_editing() || ui.get_picking() {
        return;
    }
    let Some(deleted) = state.deleted.pop() else {
        return;
    };
    ui.invoke_hide_undo();
    let id = state.shown_request;
    let tx = tx.clone();
    let writing = filing::Writing::begin();
    ui.set_deleting(true);
    std::thread::spawn(move || {
        let mut restoration = Restoration {
            id,
            back: Vec::new(),
            kept: Vec::new(),
            failed: 0,
            first_error: None,
            files: Vec::new(),
        };
        for recycled in deleted {
            match restore_photo(&recycled) {
                Ok(()) => restoration.back.push(recycled.target),
                Err(error) => {
                    if matches!(error, recycle::RestoreError::Failed(_)) {
                        restoration.kept.push(recycled);
                    }
                    restoration.failed += 1;
                    restoration.first_error.get_or_insert(error);
                }
            }
        }
        let folder = restoration.back.first().and_then(|path| path.parent());
        let files = folder.map(scan).and_then(Result::ok);
        restoration.files = files.unwrap_or_default();
        drop(writing);
        let _ = tx.send(Event::Restored(restoration));
    });
}

/// Puts restored photos in their places in the album and shows the first of them.
fn show_restored(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    paths: &[PathBuf],
    scanned: Vec<PathBuf>,
) {
    let (folder, files) = {
        let state = state.borrow();
        let mut files = scanned;
        // The folder may have been renamed since, or may not be readable.
        if !paths.iter().all(|path| files.contains(path)) {
            files = state.files.to_vec();
            for path in paths {
                if !files.contains(path) {
                    files.push(path.clone());
                }
            }
        }
        (state.folder.clone(), files)
    };
    let Some(index) = files.iter().position(|file| paths.first() == Some(file)) else {
        return;
    };
    let kept = apply_folder_change(ui, state, folder, files);
    // Without a photo to keep, the change already selected one.
    if kept || state.borrow().index != index {
        select(ui, state, index);
    }
}

/// The size of an image after `turns` quarter turns.
pub(crate) fn turned((width, height): (i32, i32), turns: i32) -> (i32, i32) {
    if turns % 2 == 0 {
        (width, height)
    } else {
        (height, width)
    }
}

/// Shows the selected photo, or its preview, turned as it was left. `size` is the photo's.
fn show_pixels(ui: &AppWindow, state: &State, mut pixels: Pixels, size: (u32, u32)) {
    let turns = state
        .files
        .get(state.index)
        .and_then(|file| state.turns.get(file.file_name()?))
        .map_or(0, |turns| *turns);
    let (width, height) = turned((size.0 as i32, size.1 as i32), turns);
    if let Some(backdrop) = pixels.backdrop.take() {
        ui.set_backdrop(backdrop.into_image());
    }
    ui.set_quarter_turns(turns);
    ui.set_image_width(width);
    ui.set_image_height(height);
    ui.set_photo(pixels.into_image());
}

/// Beside a pinned photo the zoom follows the fitted size, so the pinned one stays as it is.
/// Returns how much the zoom changed.
fn keep_pinned_zoom(ui: &AppWindow, fit_before: f32) -> f32 {
    if !ui.get_pair_open() || ui.get_fit() || fit_before <= 0. {
        return 1.;
    }
    let before = ui.get_zoom();
    ui.set_zoom((before * ui.get_display_fit_scale() / fit_before).clamp(0.02, 16.));
    ui.get_zoom() / before
}

/// Replaces the photo on screen with the next one. A zoomed view stays at the same scale and at
/// the same place in the photo, so details can be compared.
fn show_next(ui: &AppWindow, state: &mut State, pixels: Pixels, size: (u32, u32)) {
    ui.invoke_end_peek();
    let place = |ui: &AppWindow| {
        let scale = ui.get_display_scale();
        (
            ui.get_image_width() as f32 * scale,
            ui.get_image_height() as f32 * scale,
        )
    };
    let fresh = std::mem::take(&mut state.fresh);
    let (width, height) = place(ui);
    // Two photos side by side always share their view.
    let keep = (ui.get_keep_view() || ui.get_pair_open())
        && !fresh
        && !ui.get_fit()
        && width > 0.
        && height > 0.;
    if !keep {
        ui.invoke_reset_view();
        show_pixels(ui, state, pixels, size);
        return;
    }
    let (x, y) = (ui.get_pan_x() / width, ui.get_pan_y() / height);
    let fit = ui.get_display_fit_scale();
    ui.invoke_restart_slide();
    show_pixels(ui, state, pixels, size);
    keep_pinned_zoom(ui, fit);
    let (width, height) = place(ui);
    let (limit_x, limit_y) = (ui.get_pan_limit_x(), ui.get_pan_limit_y());
    ui.set_pan_x((x * width).clamp(-limit_x, limit_x));
    ui.set_pan_y((y * height).clamp(-limit_y, limit_y));
}

/// Turns the photo on screen without touching its file. The zoom and the viewed center stay.
fn rotate_selected(ui: &AppWindow, state: &mut State, clockwise: bool) {
    let busy = ui.get_editing() || ui.get_picking() || ui.get_loading();
    if busy || ui.get_image_width() == 0 {
        return;
    }
    let Some(name) = state
        .files
        .get(state.index)
        .and_then(|file| file.file_name())
    else {
        return;
    };
    ui.invoke_end_peek();
    let turns = (ui.get_quarter_turns() + if clockwise { 1 } else { 3 }) % 4;
    if turns == 0 {
        state.turns.remove(name);
    } else {
        state.turns.insert(name.to_owned(), turns);
    }
    let (x, y) = (ui.get_pan_x(), ui.get_pan_y());
    let (width, height) = turned((ui.get_image_width(), ui.get_image_height()), 1);
    let fit = ui.get_display_fit_scale();
    ui.set_quarter_turns(turns);
    ui.set_image_width(width);
    ui.set_image_height(height);
    let grown = keep_pinned_zoom(ui, fit);
    let (x, y) = (x * grown, y * grown);
    let (x, y) = if clockwise { (-y, x) } else { (y, -x) };
    let (limit_x, limit_y) = (ui.get_pan_limit_x(), ui.get_pan_limit_y());
    ui.set_pan_x(x.clamp(-limit_x, limit_x));
    ui.set_pan_y(y.clamp(-limit_y, limit_y));
}

/// Copies the photo as it is shown. A newer copy of another photo replaces one still in progress.
fn copy_selected(ui: &AppWindow, state: &mut State, tx: &Events) {
    let busy = ui.get_editing() || ui.get_picking() || ui.get_loading();
    if busy || state.files.is_empty() {
        return;
    }
    let path = state.files[state.index].clone();
    let turns = ui.get_quarter_turns();
    if state.copying.as_ref() == Some(&(path.clone(), turns)) {
        return;
    }
    let Some(shown) = detail::Shown::new(ui, &path) else {
        return;
    };
    let id = state.copy_request.fetch_add(1, Ordering::Relaxed) + 1;
    let latest = state.copy_request.clone();
    let generation = state.generation.load(Ordering::Relaxed);
    let tx = tx.clone();
    state.copying = Some((path, turns));
    ui.set_copying(true);
    std::thread::spawn(move || {
        let wanted = || latest.load(Ordering::Relaxed) == id;
        let result = shown
            .whole()
            .and_then(|pixels| {
                let (width, height) = (pixels.width(), pixels.height());
                image::RgbaImage::from_raw(width, height, pixels.as_bytes().to_vec()).ok_or_else(
                    || {
                        crate::lang::tr("影像資料不完整", "The image data is incomplete")
                            .to_string()
                    },
                )
            })
            .and_then(|image| {
                let image = match turns {
                    1 => image::imageops::rotate90(&image),
                    2 => image::imageops::rotate180(&image),
                    3 => image::imageops::rotate270(&image),
                    _ => image,
                };
                clipboard::copy(image, wanted)
            });
        let _ = tx.send(Event::Copied(id, generation, result));
    });
}

/// Whether the folder was listed before the photo on screen got its name, or before the last one
/// taken away had left. That change is noticed too and brings a newer list.
fn scanned_too_early(state: &State, folder: &Path, files: &[PathBuf]) -> bool {
    // A change of letter case alone leaves the old name working, so ask how it is spelled now.
    let current = |shown: &PathBuf| shown.canonicalize().is_ok_and(|now| now == *shown);
    let shown = state.files.get(state.index);
    let left = |removed: &PathBuf| files.contains(removed) && !removed.exists();
    state.folder == folder
        && !files.is_empty()
        && (shown.is_some_and(|shown| !files.contains(shown) && current(shown))
            || state.removed.as_ref().is_some_and(left))
}

fn hold_folder(tx: &Events, id: u64) {
    let tx = tx.clone();
    slint::Timer::single_shot(Duration::from_secs(1), move || {
        // Waiting for room would never end here, because this thread is the one that makes it.
        match tx.0.try_send(Event::FolderHeld(id)) {
            Ok(()) => dispatch_soon(),
            Err(mpsc::TrySendError::Full(_)) => hold_folder(&tx, id),
            Err(mpsc::TrySendError::Disconnected(_)) => {}
        }
    });
}

/// Takes on a changed folder. The photo on screen, and how it is viewed, stay if it still exists.
/// Returns whether that photo stayed.
pub(crate) fn apply_folder_change(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    folder: PathBuf,
    files: Vec<PathBuf>,
) -> bool {
    {
        let mut state = state.borrow_mut();
        if state.folder != folder {
            // A renamed folder holds the same photos under its new name.
            let renamed = state
                .files
                .iter()
                .map(|file| folder.join(file.file_name().unwrap_or_default()))
                .collect();
            state.files = Arc::new(renamed);
            for recycled in state.deleted.iter_mut().flatten() {
                let name = recycled.target.file_name().unwrap_or_default();
                recycled.target = folder.join(name);
            }
            ui.set_folder_label(folder.to_string_lossy().as_ref().into());
            if let Some(file) = state.files.get(state.index) {
                ui.set_info_path(photo_info::display_path(file).into());
            }
            state.folder = folder;
            if !state.files.is_empty() {
                state.loader.moved(state.files.clone(), state.index);
            }
        }
        state
            .turns
            .retain(|name, _| files.iter().any(|file| file.file_name() == Some(name)));
        if *state.files == files {
            return true;
        }
    }
    replace_album(ui, state, files)
}

/// Shows `files` as the album. Returns whether the photo on screen is still among them.
pub(crate) fn replace_album(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    files: Vec<PathBuf>,
) -> bool {
    let kept = {
        let mut state = state.borrow_mut();
        let places: HashMap<&PathBuf, usize> = files
            .iter()
            .enumerate()
            .map(|(place, file)| (file, place))
            .collect();
        let old = state.files.clone();
        let kept = old
            .get(state.index)
            .and_then(|file| places.get(file).copied());
        state
            .thumbnail_cache
            .remap(|index| places.get(old.get(index)?).copied());
        let still: HashSet<&PathBuf> = places.into_keys().collect();
        let index = kept.unwrap_or_else(|| {
            // The photo after it takes its place, however many before it are gone too.
            let before = old.iter().take(state.index);
            let left = before.filter(|file| still.contains(file)).count();
            let next = left.min(files.len().saturating_sub(1));
            compare::pass_over(ui, &state, &files, next)
        });
        state.files = Arc::new(files);
        state.index = index;
        state.album += 1;
        state.thumbnails.set_vec(Vec::new());
        kept
    };
    let (total, index) = {
        let state = state.borrow();
        (state.files.len(), state.index)
    };
    ui.set_total(total as i32);
    if total == 0 {
        let mut state = state.borrow_mut();
        state.generation.fetch_add(1, Ordering::Relaxed);
        state.playing = None;
        drop(state);
        show_empty_album(ui);
    } else if kept.is_some() {
        ui.set_current(index as i32);
        let mut state = state.borrow_mut();
        state.loader.moved(state.files.clone(), index);
        let mut indexes = prepare_thumbnails(&mut state, index);
        marks::refresh(ui, &state);
        indexes.sort_by_key(|&i| std::cmp::Reverse(i.abs_diff(index)));
        let job = ThumbnailJob {
            album: state.album,
            files: state.files.clone(),
            indexes,
        };
        state.thumbnail_workers.request(job);
    } else {
        select(ui, state, index);
    }
    kept.is_some()
}

/// Hides the message again, because it takes the place of the photo summary.
fn show_copied(ui: &AppWindow) {
    let copied = crate::lang::tr("已複製圖片", "Picture copied");
    if ui.get_editing() {
        // The status line keeps describing the preview.
        ui.invoke_show_toast(copied.into(), false);
        return;
    }
    announce(ui, copied);
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_secs(2), move || {
        if let Some(ui) = weak.upgrade() {
            if ui.get_status() == copied {
                ui.set_status("".into());
            }
        }
    });
}

/// The album without `path`, where `path` was, and the photo that takes its place.
fn without_photo(
    files: &[PathBuf],
    index: usize,
    path: &Path,
) -> Option<(Vec<PathBuf>, usize, usize)> {
    let removed = files.iter().position(|file| file == path)?;
    let mut remaining = files.to_vec();
    remaining.remove(removed);
    let next = if removed < index { index - 1 } else { index };
    let next = next.min(remaining.len().saturating_sub(1));
    Some((remaining, removed, next))
}

/// The new album number rejects work under the old indexes. Finished thumbnails stay.
fn replace_album_after_delete(
    state: &mut State,
    files: Vec<PathBuf>,
    removed: usize,
    index: usize,
) {
    state.generation.fetch_add(1, Ordering::Relaxed);
    state.files = Arc::new(files);
    state.index = index;
    state.album += 1;
    state.thumbnail_cache.remove(removed);
    state.thumbnails.set_vec(Vec::new());
}

/// Drops a photo that left the folder, and shows the one that takes its place.
pub(crate) fn remove_photo(ui: &AppWindow, state: &Rc<RefCell<State>>, path: &Path) {
    let remaining = {
        let state = state.borrow();
        without_photo(&state.files, state.index, path)
    };
    let Some((files, removed, index)) = remaining else {
        return;
    };
    state.borrow_mut().removed = Some(path.to_path_buf());
    if removed != state.borrow().index {
        // The photo on screen, and how it is viewed, has nothing to do with it.
        replace_album(ui, state, files);
        return;
    }
    let index = compare::pass_over(ui, &state.borrow(), &files, index);
    ui.set_total(files.len() as i32);
    replace_album_after_delete(&mut state.borrow_mut(), files, removed, index);
    if state.borrow().files.is_empty() {
        state.borrow_mut().playing = None;
        show_empty_album(ui);
    } else {
        select(ui, state, index);
    }
}

/// Drops photos that left the folder together. The one on screen, and how it is viewed, stays
/// unless it is among them.
pub(crate) fn remove_photos(ui: &AppWindow, state: &Rc<RefCell<State>>, paths: &[PathBuf]) {
    if let [path] = paths {
        remove_photo(ui, state, path);
        return;
    }
    let gone: HashSet<&PathBuf> = paths.iter().collect();
    let files = {
        let state = state.borrow();
        let left = state.files.iter().filter(|file| !gone.contains(file));
        left.cloned().collect::<Vec<_>>()
    };
    if files.len() == state.borrow().files.len() {
        return;
    }
    state.borrow_mut().removed = paths.last().cloned();
    replace_album(ui, state, files);
}

/// The number of a photo as it was typed, if there is one with it.
fn photo_number(text: &str, total: i32) -> Option<i32> {
    let number = text.trim().parse().ok()?;
    (1..=total).contains(&number).then_some(number)
}

fn show_empty_album(ui: &AppWindow) {
    recent::show(ui);
    ui.invoke_end_peek();
    compare::end(ui);
    ui.set_marked_open(false);
    close_dialogs(ui);
    ui.set_info_open(false);
    ui.set_info_path("".into());
    ui.set_info_fields(ModelRc::default());
    ui.set_info_notice("".into());
    ui.set_info_loading(false);
    ui.set_photo_summary("".into());
    ui.set_current(-1);
    ui.set_marked(false);
    ui.set_marked_count(0);
    ui.set_photo(slint::Image::default());
    ui.set_quarter_turns(0);
    ui.set_backdrop(slint::Image::default());
    ui.set_image_width(0);
    ui.set_image_height(0);
    ui.set_loading(false);
    ui.set_preview_shown(false);
    ui.set_filename("Glint".into());
    ui.set_status(
        crate::lang::tr(
            "這個資料夾沒有支援的圖片（不含子資料夾）",
            "No supported pictures in this folder (subfolders are not included)",
        )
        .into(),
    );
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let settings = settings::load();
    if let Some(file) = hand_over::print_request() {
        hand_over::print_in_background(&file);
        return Ok(());
    }
    let launch_trace = startup_metrics::begin();
    let (sender, rx) = mpsc::sync_channel(24);
    let tx = Events(sender);
    let loader = PhotoLoader::new(tx.clone());
    let open_request = Rc::new(std::cell::Cell::new(0_u64));
    // Absolute, because the working directory changes below.
    let (startup_target, edit_at_launch) = opening::target(std::env::args_os().skip(1));
    let startup_target = startup_target
        .map(|target| std::path::absolute(&target).map_or(target, PathBuf::into_os_string));
    #[cfg(feature = "self-test")]
    let testing = std::env::var_os("GLINT_SELF_TEST").is_some();
    #[cfg(not(feature = "self-test"))]
    let testing = false;
    #[cfg(feature = "self-test")]
    let named = std::env::var_os("GLINT_README").is_some()
        || std::env::var_os("GLINT_TEST_EDITING").is_some();
    #[cfg(feature = "self-test")]
    let viewing = std::env::var_os("GLINT_TEST_VIEWING").is_some();
    #[cfg(feature = "self-test")]
    let startup_target = if testing && viewing {
        Some(viewing_test::fixtures().into_os_string())
    } else if testing && !named {
        Some(self_test::fixtures().into_os_string())
    } else {
        startup_target
    };
    // Windows starts Glint in the folder of a double-clicked photo, and a working directory
    // there keeps a USB drive from being safely removed. Tests and benchmarks use relative paths.
    if !testing && std::env::var_os("GLINT_BENCH").is_none() {
        if let Some(folder) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
        {
            let _ = std::env::set_current_dir(folder);
        }
    }
    // Scanning and decoding overlap window and renderer initialization.
    let opening_at_launch = startup_target.is_some();
    let placement = window_state::saved();
    let _first_look = placement
        .filter(|_| opening_at_launch && !testing)
        .map(first_look::prepare);
    let mut to_edit = None;
    if let Some(target) = startup_target {
        let id = opening::next_request(&open_request);
        to_edit = edit_at_launch.then_some(ToEdit::Album(id));
        opening::open_in_background(PathBuf::from(target), id, tx.clone(), loader.clone());
    }
    slint::BackendSelector::new()
        .with_winit_window_attributes_hook(move |attributes| {
            // Without the system frame, Windows still draws the window's shadow.
            #[cfg(windows)]
            {
                use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
                attributes.with_undecorated_shadow(true)
            }
            // Desktops find Glint's name and icon by this. Wayland reads the same value.
            #[cfg(target_os = "linux")]
            {
                use slint::winit_030::winit::platform::x11::WindowAttributesExtX11;
                attributes
                    .with_name("glint", "glint")
                    // Wayland decides the size before the window opens, X11 after that.
                    .with_maximized(placement.is_some_and(|placement| placement.maximized))
            }
        })
        .select()?;
    #[cfg(target_os = "linux")]
    {
        linux::fonts::install();
        linux::icons::install();
    }
    let ui = AppWindow::new()?;
    #[cfg(target_os = "linux")]
    {
        ui.global::<Platform>().set_windows(false);
        linux::motion::follow(&ui);
    }
    settings::install(&ui, settings);
    default_app::install(&ui);
    title_bar::install(&ui);
    ui.on_next_zoom(zoom::step);
    ui.on_zoom_slider_position(zoom::slider_position);
    ui.on_zoom_slider_scale(zoom::slider_scale);
    ui.on_parse_zoom(|text| zoom::parse_percentage(text.as_str()).unwrap_or(0.));
    ui.on_parse_photo_number(|text, total| photo_number(&text, total).unwrap_or(0));
    startup_metrics::install(&ui, launch_trace)?;
    let window_tracker = Rc::new(window_state::restore(&ui, placement));
    if let Some(placement) = placement {
        first_look::hand_over(&ui, placement);
    }
    title_bar::animate_after_launch(&ui);
    let _drop_handler = opening::install(
        &ui,
        tx.clone(),
        loader.clone(),
        open_request.clone(),
        window_tracker.clone(),
    );
    let generation = Arc::new(AtomicU64::new(0));
    let thumbnails = Rc::new(VecModel::default());
    ui.set_thumbnails(ModelRc::from(thumbnails.clone()));
    let state = Rc::new(RefCell::new(State {
        files: Arc::new(Vec::new()),
        index: 0,
        generation: generation.clone(),
        loader,
        thumbnail_workers: ThumbnailWorkers::new(tx.clone(), decode::ThumbnailSize::Small),
        album: 0,
        thumbnails,
        thumbnail_cache: ThumbnailCache::new(64),
        folder: PathBuf::new(),
        watch: None,
        removed: None,
        held_files: None,
        shown_request: 0,
        copying: None,
        copy_request: Arc::new(AtomicU64::new(0)),
        playing: None,
        turns: HashMap::new(),
        marks: marks::Marks::default(),
        pinned: None,
        pinned_whole: false,
        deleted: Vec::new(),
        info_worker: None,
        info_request: 0,
        notice: String::new(),
        fresh: true,
        to_edit,
        forgotten: None,
    }));
    callbacks::install(&ui, &state, &tx, &open_request);
    recent::install(&ui, &state, &tx, &open_request);
    filing::install(&ui, &state, &tx);
    marks::install(&ui, &state, &tx);
    compare::install(&ui, &state);
    detail::install(&ui, &state, &tx);
    hand_over::install(&ui, &state, &tx);
    slideshow::install(&ui);
    let _editor = editor_ui::install(&ui, state.clone(), &tx);
    let updates = updates::install(&ui, &tx);
    let handler = {
        let (weak, state, tx) = (ui.as_weak(), state.clone(), tx.clone());
        let (request, updates) = (open_request.clone(), updates.clone());
        Box::new(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            for event in rx.try_iter() {
                match event {
                    Event::Update(found) => updates::handle(&ui, &updates, found),
                    event => events::handle(&ui, &state, &tx, &request, event),
                }
            }
        })
    };
    EVENT_HANDLER.with(|slot| *slot.borrow_mut() = Some(handler));
    // Results sent before the backend started have no wake-up of their own.
    slint::Timer::single_shot(Duration::ZERO, dispatch_events);
    if opening_at_launch {
        ui.set_launching(true);
        ui.set_picking(true);
        ui.set_status(crate::lang::tr("正在開啟…", "Opening…").into());
    } else {
        recent::show(&ui);
    }
    #[cfg(feature = "self-test")]
    let _self_test =
        std::env::var_os("GLINT_SELF_TEST").map(|_| match std::env::var_os("GLINT_README") {
            Some(_) => readme_shots::start(&ui),
            None if std::env::var_os("GLINT_TEST_EDITING").is_some() => editing_test::start(&ui),
            None if viewing => viewing_test::start(&ui),
            None => self_test::start(&ui, _drop_handler),
        });
    let result = ui.run();
    window_tracker.save();
    filing::wait_for_writes();
    let shown = state.try_borrow().ok();
    let shown = shown.and_then(|state| state.files.get(state.index).cloned());
    updates::finish(&ui, &updates, shown);
    // Release the channel and state here, not in thread-local teardown during process exit.
    EVENT_HANDLER.with(|slot| slot.borrow_mut().take());
    result?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::validate_rgba_dimensions;
    use slint::SharedPixelBuffer;
    fn thumbnail_state() -> State {
        let (sender, _) = mpsc::sync_channel(1);
        let events = Events(sender);
        State {
            files: Arc::new((0..12).map(|i| PathBuf::from(format!("{i}.png"))).collect()),
            index: 0,
            generation: Arc::new(AtomicU64::new(0)),
            loader: PhotoLoader::new(events.clone()),
            thumbnail_workers: ThumbnailWorkers::new(events, decode::ThumbnailSize::Small),
            album: 1,
            thumbnails: Rc::new(VecModel::default()),
            thumbnail_cache: ThumbnailCache::new(64),
            folder: PathBuf::new(),
            watch: None,
            removed: None,
            held_files: None,
            shown_request: 0,
            copying: None,
            copy_request: Arc::new(AtomicU64::new(0)),
            playing: None,
            turns: HashMap::new(),
            marks: marks::Marks::default(),
            pinned: None,
            pinned_whole: false,
            deleted: Vec::new(),
            info_worker: None,
            info_request: 0,
            notice: String::new(),
            fresh: true,
            to_edit: None,
            forgotten: None,
        }
    }

    fn test_image(value: u8) -> slint::Image {
        slint::Image::from_rgba8(SharedPixelBuffer::clone_from_slice(
            &[value, 0, 0, 255],
            1,
            1,
        ))
    }

    #[test]
    fn deleting_moves_to_the_next_photo_or_the_new_last_one() {
        let files: Vec<PathBuf> = ["a", "b", "c"].iter().map(PathBuf::from).collect();
        let names = |result: Option<(Vec<PathBuf>, usize, usize)>| {
            let (files, _, index) = result.unwrap();
            (files.len(), index)
        };
        assert_eq!(names(without_photo(&files, 1, Path::new("b"))), (2, 1));
        assert_eq!(names(without_photo(&files, 2, Path::new("c"))), (2, 1));
        assert_eq!(names(without_photo(&files, 2, Path::new("a"))), (2, 1));
        assert_eq!(names(without_photo(&files[..1], 0, Path::new("a"))), (0, 0));
        assert!(without_photo(&files, 0, Path::new("missing")).is_none());
    }

    #[test]
    fn deleting_keeps_the_thumbnails_of_the_remaining_photos() {
        let mut state = thumbnail_state();
        for i in 0..12 {
            state.thumbnail_cache.insert(i, test_image(i as u8));
        }
        prepare_thumbnails(&mut state, 2);
        let (files, removed, index) = without_photo(&state.files, 2, Path::new("2.png")).unwrap();
        let album = state.album;
        replace_album_after_delete(&mut state, files, removed, index);
        assert_ne!(state.album, album);
        assert!(prepare_thumbnails(&mut state, index).is_empty());
        let moved_up = (0..state.thumbnails.row_count())
            .filter_map(|row| state.thumbnails.row_data(row))
            .find(|thumb| thumb.index == 2)
            .unwrap();
        assert_eq!(moved_up.label, "3.png");
        assert_eq!(moved_up.image.to_rgba8().unwrap().as_bytes()[0], 3);
    }

    #[test]
    fn selection_reuses_loaded_thumbnails_and_only_requests_new_neighbors() {
        let mut state = thumbnail_state();
        assert_eq!(
            prepare_thumbnails(&mut state, 0),
            (0..9).collect::<Vec<_>>()
        );
        for i in 0..9 {
            accept_thumbnail(&mut state, 1, i, test_image(i as u8));
        }
        let existing = state.thumbnails.row_data(1).unwrap().image;
        assert!(prepare_thumbnails(&mut state, 1).is_empty());
        assert_eq!(state.thumbnails.row_data(1).unwrap().image, existing);
        assert!(
            prepare_thumbnails(&mut state, 5).is_empty(),
            "selecting a visible photo must not shift the strip"
        );
        assert_eq!(state.thumbnails.row_data(0).unwrap().index, 0);
        let overlap = state.thumbnails.row_data(3).unwrap().image;
        assert_eq!(
            prepare_thumbnails(&mut state, 8),
            vec![9, 10, 11],
            "the last visible tile must reveal following photos"
        );
        assert_eq!(state.thumbnails.row_data(0).unwrap().index, 3);
        assert_eq!(state.thumbnails.row_data(0).unwrap().image, overlap);
        assert_eq!(state.thumbnails.row_data(8).unwrap().index, 11);
        assert!(
            prepare_thumbnails(&mut state, 0).is_empty(),
            "returning to earlier photos uses cache"
        );
    }

    #[test]
    fn stale_folder_results_are_rejected_and_failed_thumbnails_are_not_retried() {
        let mut state = thumbnail_state();
        prepare_thumbnails(&mut state, 0);
        state.album = 2;
        state.thumbnail_cache.clear();
        state.thumbnails.set_vec(Vec::new());
        prepare_thumbnails(&mut state, 0);
        accept_thumbnail(&mut state, 1, 0, test_image(200));
        assert_eq!(state.thumbnails.row_data(0).unwrap().image.size().width, 0);
        assert!(prepare_thumbnails(&mut state, 0).contains(&0));
        accept_thumbnail(&mut state, 2, 0, slint::Image::default());
        assert!(!prepare_thumbnails(&mut state, 1).contains(&0));
        accept_thumbnail(&mut state, 2, 1, test_image(100));
        assert_eq!(state.thumbnails.row_data(1).unwrap().image.size().width, 1);
    }

    #[test]
    fn only_numbers_of_photos_are_taken() {
        for (text, number) in [("1", 1), (" 2386 ", 2386), ("007", 7)] {
            assert_eq!(photo_number(text, 2386), Some(number), "{text}");
        }
        for text in ["", "0", "-1", "2387", "1.5", "a", "99999999999999999999"] {
            assert_eq!(photo_number(text, 2386), None, "{text}");
        }
    }

    #[test]
    fn thumbnail_window_stays_in_bounds() {
        assert_eq!(thumbnail_range(0, 0), 0..0);
        assert_eq!(thumbnail_range(1, 3), 0..3);
        assert_eq!(thumbnail_range(0, 30), 0..9);
        assert_eq!(thumbnail_range(15, 30), 11..20);
        assert_eq!(thumbnail_range(29, 30), 21..30);
    }
    #[test]
    fn decoding_rejects_invalid_data() {
        assert!(decode(Path::new("Cargo.toml"), false).is_err());
    }
    #[test]
    fn rgba_expansion_is_bounded_before_pixel_decoding() {
        assert!(validate_rgba_dimensions((12000, 8000)).is_ok());
        assert!(validate_rgba_dimensions((24000, 5000)).is_err());
        assert!(validate_rgba_dimensions((u32::MAX, u32::MAX)).is_err());
        // A 24-bit BMP's 360 MB RGB buffer fits, but its 480 MB RGBA buffer does not.
        // Only its header is needed: rejection must precede pixel allocation/reading.
        let mut header = vec![0_u8; 54];
        header[..2].copy_from_slice(b"BM");
        header[2..6].copy_from_slice(&54_u32.to_le_bytes());
        header[10..14].copy_from_slice(&54_u32.to_le_bytes());
        header[14..18].copy_from_slice(&40_u32.to_le_bytes());
        header[18..22].copy_from_slice(&24000_i32.to_le_bytes());
        header[22..26].copy_from_slice(&5000_i32.to_le_bytes());
        header[26..28].copy_from_slice(&1_u16.to_le_bytes());
        header[28..30].copy_from_slice(&24_u16.to_le_bytes());
        let folder = PathBuf::from(".codex/tmp/security-tests");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("oversized-{}.bmp", std::process::id()));
        std::fs::write(&path, header).unwrap();
        let error = read_image(&path).unwrap_err();
        std::fs::remove_file(path).unwrap();
        assert!(error.contains("RGBA"), "{error}");
    }
    fn tagged_png(path: &Path, profile: Vec<u8>) {
        use image::ImageEncoder;
        let mut encoder = image::codecs::png::PngEncoder::new(std::fs::File::create(path).unwrap());
        encoder.set_icc_profile(profile).unwrap();
        encoder
            .write_image(
                image::RgbImage::from_pixel(200, 200, image::Rgb([200, 100, 100])).as_raw(),
                200,
                200,
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
    }

    #[test]
    fn photos_thumbnails_and_editor_sources_show_embedded_profiles_as_srgb() {
        let root = PathBuf::from("test-output").join(format!("color-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let wide = root.join("wide.png");
        let broken = root.join("broken.png");
        tagged_png(
            &wide,
            moxcms::ColorProfile::new_display_p3().encode().unwrap(),
        );
        tagged_png(&broken, b"not a color profile".to_vec());
        let edited = read_image(&wide).unwrap().into_rgb8();
        let full = decode(&wide, false).unwrap();
        let thumbnail = decode(&wide, true).unwrap();
        let unusable = decode(&broken, false).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(edited.get_pixel(0, 0)[0] > 200);
        assert_eq!(full.buffer.as_bytes()[..3], edited.get_pixel(0, 0).0);
        assert_eq!(thumbnail.buffer.as_bytes()[..3], edited.get_pixel(0, 0).0);
        assert_eq!(unusable.buffer.as_bytes()[..3], [200, 100, 100]);
    }

    #[test]
    fn tiff_and_webp_profiles_are_read() {
        use image::{ExtendedColorType, ImageEncoder, Rgb, RgbImage};
        fn write(mut encoder: impl ImageEncoder, size: u32) {
            let icc = moxcms::ColorProfile::new_display_p3().encode().unwrap();
            encoder.set_icc_profile(icc).unwrap();
            let pixels = RgbImage::from_pixel(size, size, Rgb([200, 100, 100]));
            encoder
                .write_image(pixels.as_raw(), size, size, ExtendedColorType::Rgb8)
                .unwrap();
        }
        let root = PathBuf::from("test-output").join(format!("formats-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let tiff = root.join("wide.tiff");
        let webp = root.join("wide.webp");
        let file = |path: &Path| std::fs::File::create(path).unwrap();
        write(image::codecs::tiff::TiffEncoder::new(file(&tiff)), 200);
        write(
            image::codecs::webp::WebPEncoder::new_lossless(file(&webp)),
            200,
        );
        // A profile over about 1/32 of the decoded size exceeds the TIFF decoder's limits.
        let small = root.join("small.tiff");
        write(image::codecs::tiff::TiffEncoder::new(file(&small)), 32);
        let shown = [read_image(&tiff), read_image(&webp), read_image(&small)]
            .map(|image| image.unwrap().into_rgb8().get_pixel(0, 0).0);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(shown[0][0] > 205 && shown[1][0] > 205, "{shown:?}");
        assert_eq!(shown[2], [200, 100, 100]);
    }

    #[test]
    fn jpeg_profiles_are_read() {
        use image::ImageEncoder;
        let path = PathBuf::from("test-output").join(format!("color-{}.jpg", std::process::id()));
        let file = std::fs::File::create(&path).unwrap();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(file, 100);
        encoder
            .set_icc_profile(moxcms::ColorProfile::new_adobe_rgb().encode().unwrap())
            .unwrap();
        encoder
            .write_image(
                image::RgbImage::from_pixel(32, 32, image::Rgb([200, 100, 100])).as_raw(),
                32,
                32,
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        let shown = read_image(&path).unwrap().into_rgb8();
        std::fs::remove_file(&path).unwrap();
        assert!(shown.get_pixel(16, 16)[0] > 220);
    }

    #[test]
    fn folder_scan_orders_numbered_names_by_value() {
        let root = PathBuf::from("test-output").join(format!("order-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        for name in ["IMG_10.jpg", "IMG_9.jpg", "IMG_2.jpg"] {
            std::fs::write(root.join(name), []).unwrap();
        }
        let files = scan(&root).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        let names: Vec<_> = files.iter().filter_map(|path| path.file_name()).collect();
        assert_eq!(names, ["IMG_2.jpg", "IMG_9.jpg", "IMG_10.jpg"]);
    }

    #[test]
    fn every_order_can_be_reversed() {
        use file_order::Order;
        let root = PathBuf::from("test-output").join(format!("orders-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        // Two photos are equally large, and their names decide.
        for (name, size, age) in [("1.jpg", 5, 20), ("2.jpg", 9, 30), ("10.jpg", 5, 10)] {
            let path = root.join(name);
            std::fs::write(&path, vec![0; size]).unwrap();
            let time = std::time::SystemTime::now() - Duration::from_secs(age * 3600);
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(time).unwrap();
        }
        let orders = [
            (Order::Name, ["1.jpg", "2.jpg", "10.jpg"]),
            (Order::NameReversed, ["10.jpg", "2.jpg", "1.jpg"]),
            (Order::Newest, ["10.jpg", "1.jpg", "2.jpg"]),
            (Order::Oldest, ["2.jpg", "1.jpg", "10.jpg"]),
            (Order::Largest, ["2.jpg", "1.jpg", "10.jpg"]),
            (Order::Smallest, ["1.jpg", "10.jpg", "2.jpg"]),
        ];
        for (order, expected) in orders {
            let files = scan_in(&root, order).unwrap();
            let names: Vec<_> = files.iter().filter_map(|path| path.file_name()).collect();
            assert_eq!(names, expected, "{order:?}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_a_listing_older_than_the_shown_name_is_ignored() {
        let root = PathBuf::from("test-output").join(format!("early-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let (old, new) = (root.join("old.jpg"), root.join("New.jpg"));
        std::fs::write(&new, "").unwrap();
        let mut state = thumbnail_state();
        state.folder = root.clone();
        state.files = vec![new.clone()].into();
        state.index = 0;
        let early = |state: &State, folder: &Path| {
            scanned_too_early(state, folder, std::slice::from_ref(&old))
        };
        assert!(early(&state, &root));
        assert!(!scanned_too_early(&state, &root, &[]));
        assert!(!early(&state, &root.join("renamed")));
        // A photo moved away must not return with a list from before it left.
        let list = [old.clone(), new.clone()];
        assert!(!scanned_too_early(&state, &root, &list));
        state.removed = Some(old.clone());
        assert!(scanned_too_early(&state, &root, &list));
        std::fs::write(&old, "").unwrap();
        assert!(!scanned_too_early(&state, &root, &list), "brought back");
        std::fs::rename(&new, root.join("new.jpg")).unwrap();
        assert!(!early(&state, &root), "only the letter case changed");
        state.removed = None;
        std::fs::remove_dir_all(&root).unwrap();
        assert!(!early(&state, &root), "the photo is gone");
    }

    #[test]
    fn folder_scan_and_image_pipeline() {
        let root = PathBuf::from("test-output").join(format!("unit-{}", std::process::id()));
        std::fs::create_dir_all(root.join("nested")).unwrap();
        let png = root.join("中文 image.PNG");
        image::RgbImage::from_pixel(320, 200, image::Rgb([40, 90, 140]))
            .save(&png)
            .unwrap();
        image::RgbImage::new(40, 60)
            .save(root.join("a.jpg"))
            .unwrap();
        image::RgbImage::new(10, 10)
            .save(root.join("nested/hidden.png"))
            .unwrap();
        std::fs::write(root.join("notes.txt"), "not an image").unwrap();
        let files = scan(&root).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].file_name().unwrap(), "a.jpg");
        let full = decode(&png, false).unwrap();
        assert_eq!(
            (full.width(), full.height(), full.buffer.as_bytes().len()),
            (320, 200, 320 * 200 * 4)
        );
        assert_eq!(full.buffer.as_bytes()[..4], [40, 90, 140, 255]);
        let thumb = decode(&png, true).unwrap();
        assert!(thumb.width() <= 144 && thumb.height() <= 112);
        assert!(thumb.backdrop.is_none());
        let backdrop = full.backdrop.unwrap();
        assert!(backdrop.width() <= 96 && backdrop.height() <= 64);
        assert!(decode(&files[0], false).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }
}
