use image::{DynamicImage, ImageDecoder, ImageReader};
use slint::{ComponentHandle, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::{
    cell::RefCell,
    collections::HashMap,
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
mod clipboard;
mod color;
mod editing;
mod editor_document;
mod editor_geometry;
mod editor_ui;
mod editor_worker;
mod exif_copy;
mod file_order;
mod folder_watch;
mod formats;
mod heic;
mod heif_color;
mod opening;
mod photo_info;
mod photo_loader;
mod recycle;
mod reveal;
mod startup_metrics;
mod thumbnail_cache;
mod window_state;
mod zoom;
use photo_loader::{PhotoLoader, Selection, ThumbnailJob, ThumbnailWorker};
use thumbnail_cache::ThumbnailCache;

#[cfg(feature = "self-test")]
mod self_test;

const THUMBNAIL_WIDTH: u32 = 144;
const THUMBNAIL_HEIGHT: u32 = 112;

/// Every frame of an animation, with how long each one shows.
type Frames = Arc<[(SharedPixelBuffer<Rgba8Pixel>, Duration)]>;

/// Bounds the frames of one animation; a larger one shows its first frame only.
const ANIMATION_BUDGET: usize = 256 * 1024 * 1024;

/// Display-ready pixels, built on worker threads so the UI thread never copies them.
#[derive(Clone)]
struct Pixels {
    buffer: SharedPixelBuffer<Rgba8Pixel>,
    backdrop: Option<Box<Pixels>>,
}
impl Pixels {
    fn new(image: DynamicImage) -> Self {
        let (width, height) = (image.width(), image.height());
        let buffer = match image {
            DynamicImage::ImageRgb8(rgb) => {
                let mut buffer = SharedPixelBuffer::new(width, height);
                for (rgba, rgb) in buffer
                    .make_mut_bytes()
                    .chunks_exact_mut(4)
                    .zip(rgb.as_raw().chunks_exact(3))
                {
                    rgba[..3].copy_from_slice(rgb);
                    rgba[3] = 255;
                }
                buffer
            }
            other => {
                SharedPixelBuffer::clone_from_slice(other.into_rgba8().as_raw(), width, height)
            }
        };
        Self {
            buffer,
            backdrop: None,
        }
    }

    fn width(&self) -> u32 {
        self.buffer.width()
    }

    fn height(&self) -> u32 {
        self.buffer.height()
    }

    fn into_image(self) -> slint::Image {
        slint::Image::from_rgba8(self.buffer)
    }
}

/// Pixels as stored in the file, with the profile that says what they mean.
fn read_stored(path: &Path) -> Result<(DynamicImage, Option<moxcms::ColorProfile>), String> {
    if formats::is_heif(path) {
        return heic::read(path);
    }
    let mut reader = ImageReader::open(path).map_err(|e| e.to_string())?;
    reader.limits(decode_limits());
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    validate_rgba_dimensions(decoder.dimensions())?;
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let profile = decoder
        .icc_profile()
        .ok()
        .flatten()
        .and_then(|icc| color::parse(&icc));
    let mut img = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    img.apply_orientation(orientation);
    Ok((img, profile))
}

/// Bounds decoding, so a damaged file cannot ask for more memory than a photo may use.
fn decode_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(384 * 1024 * 1024);
    limits.max_image_width = Some(24000);
    limits.max_image_height = Some(24000);
    limits
}

/// May hold an animation, which the viewer then plays after showing its first frame.
fn may_animate(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("gif") || extension.eq_ignore_ascii_case("webp")
        })
}

/// Playing needs at least two whole frames within the budget.
fn fits_two_frames((width, height): (u32, u32)) -> Option<()> {
    let frame = u64::from(width) * u64::from(height) * 4;
    (frame * 2 <= ANIMATION_BUDGET as u64).then_some(())
}

/// Every frame of a GIF or animated WebP, as the viewer shows it.
/// Stills, damaged or oversized animations and abandoned reads give nothing.
fn read_animation(
    path: &Path,
    wanted: &dyn Fn() -> bool,
) -> Option<Vec<(SharedPixelBuffer<Rgba8Pixel>, Duration)>> {
    use image::{
        AnimationDecoder, ImageDecoder,
        codecs::{gif::GifDecoder, webp::WebPDecoder},
    };
    if !may_animate(path) || !wanted() {
        return None;
    }
    let reader = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let gif = path.extension()?.eq_ignore_ascii_case("gif");
    let (frames, icc, orientation) = if gif {
        let mut decoder = GifDecoder::new(reader).ok()?;
        decoder.set_limits(decode_limits()).ok()?;
        validate_rgba_dimensions(decoder.dimensions()).ok()?;
        fits_two_frames(decoder.dimensions())?;
        let icc = decoder.icc_profile().ok().flatten();
        let orientation = decoder.orientation().ok()?;
        (decoder.into_frames(), icc, orientation)
    } else {
        let mut decoder = WebPDecoder::new(reader).ok()?;
        if !decoder.has_animation() {
            return None;
        }
        decoder.set_limits(decode_limits()).ok()?;
        validate_rgba_dimensions(decoder.dimensions()).ok()?;
        fits_two_frames(decoder.dimensions())?;
        let icc = decoder.icc_profile().ok().flatten();
        let orientation = decoder.orientation().ok()?;
        (decoder.into_frames(), icc, orientation)
    };
    let profile = icc.and_then(|icc| color::parse(&icc));
    let mut decoded = Vec::new();
    let mut bytes = 0;
    for frame in frames {
        if !wanted() {
            return None;
        }
        let frame = frame.ok()?;
        // Browsers show frames asking for 10 ms or less for 100 ms.
        let delay = Some(Duration::from(frame.delay()))
            .filter(|delay| *delay > Duration::from_millis(10))
            .unwrap_or(Duration::from_millis(100));
        let mut image = DynamicImage::ImageRgba8(frame.into_buffer());
        bytes += image.as_bytes().len();
        if bytes > ANIMATION_BUDGET {
            return None;
        }
        image.apply_orientation(orientation);
        let image = color::to_srgb(image, profile.as_ref()).into_rgba8();
        let (width, height) = image.dimensions();
        decoded.push((
            SharedPixelBuffer::clone_from_slice(image.as_raw(), width, height),
            delay,
        ));
    }
    (decoded.len() > 1).then_some(decoded)
}

fn read_image(path: &Path) -> Result<image::DynamicImage, String> {
    let (image, profile) = read_stored(path)?;
    Ok(color::to_srgb(image, profile.as_ref()))
}

fn validate_rgba_dimensions((width, height): (u32, u32)) -> Result<(), String> {
    // A grayscale/RGB decode may fit the decoder budget but expand beyond it in the UI.
    let bytes = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4));
    if bytes.is_none_or(|bytes| bytes > 384 * 1024 * 1024) {
        return Err("影像轉為 RGBA 後超過 384 MiB 上限".into());
    }
    Ok(())
}

fn decode(path: &Path, thumbnail: bool) -> Result<Pixels, String> {
    if thumbnail {
        if let Some(preview) = photo_info::embedded_thumbnail(path, THUMBNAIL_WIDTH) {
            return Ok(Pixels::new(
                preview.thumbnail(THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT),
            ));
        }
    }
    if thumbnail {
        // Shrink first: converting a tile costs almost nothing, unlike the whole photo.
        let (img, profile) = read_stored(path)?;
        let img = img.thumbnail(THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT);
        return Ok(Pixels::new(color::to_srgb(img, profile.as_ref())));
    }
    let img = read_image(path)?;
    // Blur only a small derivative, once per decoded photo, off the UI thread.
    let backdrop = Some(Box::new(Pixels::new(img.thumbnail(192, 128).blur(12.))));
    Ok(Pixels {
        backdrop,
        ..Pixels::new(img)
    })
}

fn scan(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if entry.file_type().map_err(|e| e.to_string())?.is_file() && opening::supported(&path) {
            files.push(path);
        }
    }
    files.sort_by_cached_key(|path| file_order::key(path));
    Ok(files)
}

fn thumbnail_range(index: usize, count: usize) -> std::ops::Range<usize> {
    let start = index.saturating_sub(4).min(count.saturating_sub(9));
    start..(start + 9).min(count)
}

enum Event {
    Folder(u64, Option<Result<opening::Album, String>>),
    Photo(u64, Result<Pixels, String>, photo_info::Basic),
    Info(u64, u64, photo_info::Details),
    Thumb(u64, usize, Result<Pixels, String>),
    Deleted(u64, PathBuf, Result<(), String>),
    Copied(u64, u64, Result<(), String>),
    FolderChanged(u64, Vec<PathBuf>),
    /// Asks again whether a held folder change can be taken on.
    FolderHeld(u64),
    Animation(u64, Frames),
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

/// Wakes the event loop for each result, so an idle viewer runs no polling timer.
#[derive(Clone)]
struct Events(mpsc::SyncSender<Event>);
impl Events {
    fn send(&self, event: Event) -> Result<(), mpsc::SendError<Event>> {
        self.0.send(event)?;
        // Before the backend exists this fails; `run` drains those events once it does.
        let _ = slint::invoke_from_event_loop(dispatch_events);
        Ok(())
    }
}

struct State {
    files: Arc<Vec<PathBuf>>,
    index: usize,
    generation: Arc<AtomicU64>,
    loader: PhotoLoader,
    thumbnail_worker: ThumbnailWorker,
    album: u64,
    thumbnails: Rc<VecModel<Thumbnail>>,
    thumbnail_cache: ThumbnailCache<slint::Image>,
    watch: Option<folder_watch::Watch>,
    /// The newest folder contents, waiting for the editor to close.
    held_files: Option<Vec<PathBuf>>,
    /// The open request whose album is shown. Later requests may fail or be cancelled.
    shown_request: u64,
    copying: Option<PathBuf>,
    copy_request: Arc<AtomicU64>,
    /// The only owner of the frames playing, so leaving the photo frees them at once.
    playing: Option<Frames>,
    info_worker: Option<photo_info::Worker>,
    info_request: u64,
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
        dimensions: (ui.get_image_width() > 0)
            .then_some((ui.get_image_width() as u32, ui.get_image_height() as u32)),
    };
    ui.set_info_loading(true);
    state
        .info_worker
        .get_or_insert_with(|| photo_info::Worker::new(tx.clone()))
        .request(job);
}

fn select(ui: &AppWindow, state: &Rc<RefCell<State>>, index: usize) {
    if ui.get_editing() {
        return;
    }
    let mut state = state.borrow_mut();
    if index >= state.files.len() {
        return;
    }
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
    ui.set_status("".into());
    ui.invoke_reset_view();
    state.loader.select(Selection {
        id,
        files: state.files.clone(),
        index,
        forward,
    });
    let mut indexes = prepare_thumbnails(&mut state, index);
    indexes.sort_by_key(|&i| std::cmp::Reverse(i.abs_diff(index)));
    state.thumbnail_worker.request(ThumbnailJob {
        album: state.album,
        files: state.files.clone(),
        indexes,
    });
}

/// Moves the current photo to the Recycle Bin, one at a time and off the UI thread.
fn delete_selected(ui: &AppWindow, state: &State, tx: &Events) {
    // While a photo loads the previous one is still on screen, so the target would be unseen.
    let busy = ui.get_deleting() || ui.get_editing() || ui.get_picking() || ui.get_loading();
    if busy || state.files.is_empty() {
        return;
    }
    let path = state.files[state.index].clone();
    let album = state.album;
    let tx = tx.clone();
    ui.set_deleting(true);
    std::thread::spawn(move || {
        #[cfg(feature = "self-test")]
        let result = if std::env::var_os("GLINT_SELF_TEST").is_some() {
            std::fs::remove_file(&path).map_err(|e| e.to_string())
        } else {
            recycle::send(&path)
        };
        #[cfg(not(feature = "self-test"))]
        let result = recycle::send(&path);
        let _ = tx.send(Event::Deleted(album, path, result));
    });
}

/// Copies the pixels on screen. A newer copy of another photo replaces one still in progress.
fn copy_selected(ui: &AppWindow, state: &mut State, tx: &Events) {
    let busy = ui.get_editing() || ui.get_picking() || ui.get_loading();
    if busy || state.files.is_empty() {
        return;
    }
    let path = state.files[state.index].clone();
    if state.copying.as_ref() == Some(&path) {
        return;
    }
    let Some(pixels) = ui.get_photo().to_rgba8() else {
        return;
    };
    let id = state.copy_request.fetch_add(1, Ordering::Relaxed) + 1;
    let latest = state.copy_request.clone();
    let generation = state.generation.load(Ordering::Relaxed);
    let tx = tx.clone();
    state.copying = Some(path);
    ui.set_copying(true);
    std::thread::spawn(move || {
        let wanted = || latest.load(Ordering::Relaxed) == id;
        let (width, height) = (pixels.width(), pixels.height());
        let result = image::RgbaImage::from_raw(width, height, pixels.as_bytes().to_vec())
            .ok_or_else(|| "影像資料不完整".to_string())
            .and_then(|image| {
                #[cfg(feature = "self-test")]
                if std::env::var_os("GLINT_SELF_TEST").is_some() {
                    clipboard::bitmap(&image);
                    return Ok(());
                }
                clipboard::copy(image, wanted)
            });
        let _ = tx.send(Event::Copied(id, generation, result));
    });
}

fn hold_folder(tx: &Events, id: u64) {
    let tx = tx.clone();
    slint::Timer::single_shot(Duration::from_secs(1), move || {
        let _ = tx.send(Event::FolderHeld(id));
    });
}

/// Takes on a changed folder. The photo on screen, and how it is viewed, stay if it still exists.
/// Returns whether that photo stayed.
pub(crate) fn apply_folder_change(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    files: Vec<PathBuf>,
) -> bool {
    let kept = {
        let mut state = state.borrow_mut();
        if *state.files == files {
            return true;
        }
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
        drop(places);
        let index = kept.unwrap_or(state.index.min(files.len().saturating_sub(1)));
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
        let mut indexes = prepare_thumbnails(&mut state, index);
        indexes.sort_by_key(|&i| std::cmp::Reverse(i.abs_diff(index)));
        let job = ThumbnailJob {
            album: state.album,
            files: state.files.clone(),
            indexes,
        };
        state.thumbnail_worker.request(job);
    } else {
        select(ui, state, index);
    }
    kept.is_some()
}

/// Reads the rest of an animation after its first frame is on screen.
fn read_animation_later(path: PathBuf, id: u64, generation: Arc<AtomicU64>, tx: Events) {
    std::thread::spawn(move || {
        photo_loader::lower_thread_priority();
        let wanted = || generation.load(Ordering::Relaxed) == id;
        if let Some(frames) = read_animation(&path, &wanted) {
            let _ = tx.send(Event::Animation(id, frames.into()));
        }
    });
}

/// Shows the next frame in turn while the same photo stays selected outside the editor.
fn animate(ui: &AppWindow, frames: &Frames, shown: usize, selection: (Arc<AtomicU64>, u64)) {
    let weak = ui.as_weak();
    let playing = Arc::downgrade(frames);
    slint::Timer::single_shot(frames[shown].1, move || {
        let (Some(ui), Some(frames)) = (weak.upgrade(), playing.upgrade()) else {
            return;
        };
        // The editor shows its own preview, and leaving it loads the photo again.
        // An emptied album keeps the frames until the next selection, but must not show them.
        if ui.get_editing() || selection.0.load(Ordering::Relaxed) != selection.1 {
            return;
        }
        let next = (shown + 1) % frames.len();
        ui.set_photo(slint::Image::from_rgba8(frames[next].0.clone()));
        animate(&ui, &frames, next, selection);
    });
}

/// Hides the message again, because it takes the place of the photo summary.
fn show_copied(ui: &AppWindow) {
    const COPIED: &str = "已複製圖片";
    ui.set_status(COPIED.into());
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_secs(2), move || {
        if let Some(ui) = weak.upgrade() {
            if ui.get_status() == COPIED {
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

fn show_empty_album(ui: &AppWindow) {
    ui.set_info_open(false);
    ui.set_info_path("".into());
    ui.set_info_fields(ModelRc::default());
    ui.set_info_notice("".into());
    ui.set_info_loading(false);
    ui.set_photo_summary("".into());
    ui.set_current(-1);
    ui.set_photo(slint::Image::default());
    ui.set_backdrop(slint::Image::default());
    ui.set_image_width(0);
    ui.set_image_height(0);
    ui.set_loading(false);
    ui.set_filename("Glint".into());
    ui.set_status("這個資料夾沒有支援的圖片（不含子資料夾）".into());
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let launch_trace = startup_metrics::begin();
    let (sender, rx) = mpsc::sync_channel(24);
    let tx = Events(sender);
    let loader = PhotoLoader::new(tx.clone());
    let open_request = Rc::new(std::cell::Cell::new(0_u64));
    let startup_target = std::env::args_os().nth(1);
    #[cfg(feature = "self-test")]
    let startup_target = if std::env::var_os("GLINT_SELF_TEST").is_some() {
        Some(self_test::fixtures().into_os_string())
    } else {
        startup_target
    };
    // Scanning and decoding overlap window and renderer initialization.
    let opening_at_launch = startup_target.is_some();
    if let Some(target) = startup_target {
        let id = opening::next_request(&open_request);
        opening::open_in_background(PathBuf::from(target), id, tx.clone(), loader.clone());
    }
    let ui = AppWindow::new()?;
    ui.on_next_zoom(zoom::step);
    ui.on_zoom_slider_position(zoom::slider_position);
    ui.on_zoom_slider_scale(zoom::slider_scale);
    ui.on_parse_zoom(|text| zoom::parse_percentage(text.as_str()).unwrap_or(0.));
    startup_metrics::install(&ui, launch_trace)?;
    let window_tracker = Rc::new(window_state::restore(&ui));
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
        thumbnail_worker: ThumbnailWorker::new(tx.clone()),
        album: 0,
        thumbnails,
        thumbnail_cache: ThumbnailCache::new(64),
        watch: None,
        held_files: None,
        shown_request: 0,
        copying: None,
        copy_request: Arc::new(AtomicU64::new(0)),
        playing: None,
        info_worker: None,
        info_request: 0,
    }));
    {
        let weak = ui.as_weak();
        let tx = tx.clone();
        let request = open_request.clone();
        ui.on_open_folder(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if ui.get_picking() || ui.get_editing() {
                return;
            }
            ui.set_picking(true);
            let id = opening::next_request(&request);
            let tx = tx.clone();
            std::thread::spawn(move || {
                let result = rfd::FileDialog::new()
                    .set_title("選擇相片資料夾")
                    .pick_folder()
                    .map(|folder| opening::read_target(&folder));
                let _ = tx.send(Event::Folder(id, result));
            });
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_navigate(move |delta| {
            if let Some(ui) = weak.upgrade() {
                let next = state.borrow().index as i64 + delta as i64;
                if next >= 0 {
                    select(&ui, &state, next as usize);
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_select_photo(move |index| {
            if let Some(ui) = weak.upgrade() {
                if index >= 0 {
                    select(&ui, &state, index as usize);
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        let tx = tx.clone();
        ui.on_toggle_info(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if !ui.get_info_open()
                && (ui.get_editing() || ui.get_loading() || ui.get_picking() || ui.get_total() == 0)
            {
                return;
            }
            ui.set_info_open(!ui.get_info_open());
            request_info(&ui, &mut state.borrow_mut(), &tx);
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        let tx = tx.clone();
        ui.on_reveal_photo({
            let weak = weak.clone();
            let state = state.clone();
            move || {
                let Some(ui) = weak.upgrade() else {
                    return;
                };
                let state = state.borrow();
                if let Some(path) = state.files.get(state.index) {
                    if let Err(error) = reveal::show(path) {
                        ui.set_status(format!("無法開啟所在位置：{error}").into());
                    }
                }
            }
        });
        ui.on_copy_photo({
            let weak = weak.clone();
            let state = state.clone();
            let tx = tx.clone();
            move || {
                if let Some(ui) = weak.upgrade() {
                    copy_selected(&ui, &mut state.borrow_mut(), &tx);
                }
            }
        });
        ui.on_delete_photo(move || {
            if let Some(ui) = weak.upgrade() {
                delete_selected(&ui, &state.borrow(), &tx);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_toggle_fullscreen(move || {
            if let Some(ui) = weak.upgrade() {
                let fullscreen = !ui.window().is_fullscreen();
                ui.window().set_fullscreen(fullscreen);
                ui.set_fullscreen_mode(fullscreen);
            }
        });
    }
    let _editor = editor_ui::install(&ui, state.clone());
    let metadata_tx = tx.clone();
    let weak = ui.as_weak();
    let request = open_request.clone();
    let handler = Box::new(move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        for event in rx.try_iter() {
            match event {
                Event::Folder(id, result) if id == request.get() => {
                    ui.set_picking(false);
                    match result {
                        None => {}
                        Some(Err(error)) => ui.set_status(format!("無法開啟：{error}").into()),
                        Some(Ok(opening::Album {
                            folder,
                            files,
                            selected,
                        })) => {
                            state.borrow().generation.fetch_add(1, Ordering::Relaxed);
                            state.borrow_mut().playing = None;
                            ui.set_folder_label(folder.to_string_lossy().as_ref().into());
                            ui.set_total(files.len() as i32);
                            {
                                let mut state = state.borrow_mut();
                                state.files = Arc::new(files);
                                state.album += 1;
                                state.thumbnail_cache.clear();
                                state.thumbnails.set_vec(Vec::new());
                                state.held_files = None;
                                state.shown_request = id;
                            }
                            if state.borrow().files.is_empty() {
                                show_empty_album(&ui);
                            } else {
                                select(&ui, &state, selected);
                            }
                            let tx = metadata_tx.clone();
                            let scanned = folder.clone();
                            state.borrow_mut().watch =
                                folder_watch::Watch::start(folder, move || {
                                    let Ok(files) = scan(&scanned) else {
                                        return true;
                                    };
                                    tx.send(Event::FolderChanged(id, files)).is_ok()
                                });
                        }
                    }
                }
                Event::FolderChanged(id, files) if id == state.borrow().shown_request => {
                    // The editor works on the photo it opened, and a newer album may be on its way.
                    if ui.get_editing() || ui.get_picking() {
                        if state.borrow_mut().held_files.replace(files).is_none() {
                            hold_folder(&metadata_tx, id);
                        }
                    } else {
                        state.borrow_mut().held_files = None;
                        apply_folder_change(&ui, &state, files);
                    }
                }
                Event::FolderHeld(id) if id == state.borrow().shown_request => {
                    if ui.get_editing() || ui.get_picking() {
                        hold_folder(&metadata_tx, id);
                    } else {
                        let held = state.borrow_mut().held_files.take();
                        if let Some(files) = held {
                            apply_folder_change(&ui, &state, files);
                        }
                    }
                }
                Event::Photo(id, result, basic)
                    if id == state.borrow().generation.load(Ordering::Relaxed) =>
                {
                    ui.set_loading(false);
                    // The previous photo stayed interactive; its zoom must not carry over.
                    ui.invoke_reset_view();
                    match result {
                        Ok(mut pixels) => {
                            let state = state.borrow();
                            if let Some(path) = state
                                .files
                                .get(state.index)
                                .filter(|path| may_animate(path))
                            {
                                let tx = metadata_tx.clone();
                                read_animation_later(
                                    path.clone(),
                                    id,
                                    state.generation.clone(),
                                    tx,
                                );
                            }
                            drop(state);
                            if let Some(backdrop) = pixels.backdrop.take() {
                                ui.set_backdrop(backdrop.into_image());
                            }
                            ui.set_image_width(pixels.width() as i32);
                            ui.set_image_height(pixels.height() as i32);
                            ui.set_photo_summary(
                                basic.summary(pixels.width(), pixels.height()).into(),
                            );
                            ui.set_status("".into());
                            ui.set_photo(pixels.into_image());
                        }
                        Err(error) => {
                            ui.set_photo(slint::Image::default());
                            ui.set_image_width(0);
                            ui.set_image_height(0);
                            ui.set_photo_summary("".into());
                            ui.set_status(format!("無法讀取圖片：{error}").into());
                        }
                    }
                    if ui.get_info_open() {
                        request_info(&ui, &mut state.borrow_mut(), &metadata_tx);
                    }
                }
                Event::Info(id, selection, details)
                    if ui.get_info_open()
                        && id == state.borrow().info_request
                        && selection == state.borrow().generation.load(Ordering::Relaxed) =>
                {
                    ui.set_info_loading(false);
                    ui.set_info_fields(ModelRc::new(VecModel::from(
                        details
                            .rows
                            .into_iter()
                            .map(|(label, value)| InfoField {
                                label: label.into(),
                                value: value.into(),
                            })
                            .collect::<Vec<_>>(),
                    )));
                    ui.set_info_notice(details.notice.into());
                }
                Event::Animation(id, frames)
                    if id == state.borrow().generation.load(Ordering::Relaxed)
                        && !ui.get_editing() =>
                {
                    let generation = state.borrow().generation.clone();
                    animate(&ui, &frames, 0, (generation, id));
                    state.borrow_mut().playing = Some(frames);
                }
                Event::Thumb(album, index, result) => {
                    let mut state = state.borrow_mut();
                    if album != state.album {
                        continue;
                    }
                    let image = result.map(Pixels::into_image).unwrap_or_default();
                    accept_thumbnail(&mut state, album, index, image);
                }
                Event::Copied(id, generation, result) => {
                    let (latest, current) = {
                        let mut state = state.borrow_mut();
                        let latest = id == state.copy_request.load(Ordering::Relaxed);
                        if latest {
                            state.copying = None;
                        }
                        let selection = state.generation.load(Ordering::Relaxed);
                        (latest, generation == selection)
                    };
                    if !latest {
                        continue;
                    }
                    ui.set_copying(false);
                    // A message about another photo must not replace what this one shows.
                    if current && !ui.get_editing() && !ui.get_picking() {
                        match result {
                            Ok(()) => show_copied(&ui),
                            Err(error) => ui.set_status(format!("無法複製圖片：{error}").into()),
                        }
                    }
                }
                Event::Deleted(album, path, result) => {
                    ui.set_deleting(false);
                    if let Err(error) = result {
                        ui.set_status(format!("無法移到資源回收筒：{error}").into());
                        continue;
                    }
                    let remaining = {
                        let state = state.borrow();
                        (album == state.album)
                            .then(|| without_photo(&state.files, state.index, &path))
                            .flatten()
                    };
                    let Some((files, removed, index)) = remaining else {
                        continue;
                    };
                    ui.set_total(files.len() as i32);
                    replace_album_after_delete(&mut state.borrow_mut(), files, removed, index);
                    if state.borrow().files.is_empty() {
                        state.borrow_mut().playing = None;
                        show_empty_album(&ui);
                    } else {
                        select(&ui, &state, index);
                    }
                }
                _ => {}
            }
        }
    });
    EVENT_HANDLER.with(|slot| *slot.borrow_mut() = Some(handler));
    // Results sent before the backend started have no wake-up of their own.
    slint::Timer::single_shot(Duration::ZERO, dispatch_events);
    if opening_at_launch {
        ui.set_picking(true);
        ui.set_status("正在開啟…".into());
    }
    #[cfg(feature = "self-test")]
    let _self_test =
        std::env::var_os("GLINT_SELF_TEST").map(|_| self_test::start(&ui, _drop_handler));
    let result = ui.run();
    window_tracker.save();
    // Release the channel and state here, not in thread-local teardown during process exit.
    EVENT_HANDLER.with(|slot| slot.borrow_mut().take());
    result?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn animations_keep_every_frame_and_stills_have_none() {
        use image::{Delay, Frame, codecs::gif::GifEncoder};
        let folder = std::env::current_dir().unwrap().join("test-output");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("animation-{}.gif", std::process::id()));
        let mut encoder = GifEncoder::new(std::fs::File::create(&path).unwrap());
        for (color, ms) in [([255, 0, 0, 255], 200), ([0, 0, 255, 255], 0)] {
            let image = image::RgbaImage::from_pixel(8, 6, image::Rgba(color));
            let delay = Delay::from_numer_denom_ms(ms, 1);
            encoder
                .encode_frame(Frame::from_parts(image, 0, 0, delay))
                .unwrap();
        }
        drop(encoder);
        let frames = read_animation(&path, &|| true).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].1, Duration::from_millis(200));
        assert_eq!(frames[1].1, Duration::from_millis(100));
        assert!(frames[1].0.as_bytes()[2] > 200);
        let first = decode(&path, false).unwrap();
        assert_eq!(frames[0].0.as_bytes(), first.buffer.as_bytes());
        assert!(read_animation(&path, &|| false).is_none());
        let still = folder.join(format!("still-{}.gif", std::process::id()));
        image::RgbaImage::from_pixel(8, 6, image::Rgba([0, 255, 0, 255]))
            .save(&still)
            .unwrap();
        assert!(read_animation(&still, &|| true).is_none());
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(still);
    }

    fn thumbnail_state() -> State {
        let (sender, _) = mpsc::sync_channel(1);
        let events = Events(sender);
        State {
            files: Arc::new((0..12).map(|i| PathBuf::from(format!("{i}.png"))).collect()),
            index: 0,
            generation: Arc::new(AtomicU64::new(0)),
            loader: PhotoLoader::new(events.clone()),
            thumbnail_worker: ThumbnailWorker::new(events),
            album: 1,
            thumbnails: Rc::new(VecModel::default()),
            thumbnail_cache: ThumbnailCache::new(64),
            watch: None,
            held_files: None,
            shown_request: 0,
            copying: None,
            copy_request: Arc::new(AtomicU64::new(0)),
            playing: None,
            info_worker: None,
            info_request: 0,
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
        assert!(backdrop.width() <= 192 && backdrop.height() <= 128);
        assert!(decode(&files[0], false).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }
}
