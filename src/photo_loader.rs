//! Selected-photo decoding, neighbor prefetch and a bounded decoded-photo cache.
use crate::{
    Event, Events, Pixels,
    decode::{ThumbnailSize, decode_photo, decode_preview, decode_thumbnail},
    first_look,
    photo_info::Basic,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

/// Holds a whole 24 MP photo and its three nearest neighbors. A larger selected photo is always
/// kept.
const CACHE_BUDGET: usize = 384 * 1024 * 1024;
/// Photos already passed may only fill this much, because going back decodes them soon enough.
const PASSED_BUDGET: usize = 128 * 1024 * 1024;

#[cfg(target_os = "linux")]
pub(crate) use crate::linux::photo_loader::{set_thread_priority, thread_priority};

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThread() -> *mut std::ffi::c_void;
    fn GetThreadPriority(thread: *mut std::ffi::c_void) -> i32;
    fn SetThreadPriority(thread: *mut std::ffi::c_void, priority: i32) -> i32;
}

#[cfg(windows)]
pub(crate) fn thread_priority() -> i32 {
    unsafe { GetThreadPriority(GetCurrentThread()) }
}

#[cfg(windows)]
pub(crate) fn set_thread_priority(priority: i32) {
    unsafe {
        SetThreadPriority(GetCurrentThread(), priority);
    }
}

/// Keeps background decoding from competing with the UI and the selected photo.
pub(crate) fn lower_thread_priority() {
    #[cfg(windows)]
    const THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;
    // Nicer to the others.
    #[cfg(target_os = "linux")]
    const THREAD_PRIORITY_BELOW_NORMAL: i32 = 5;
    set_thread_priority(THREAD_PRIORITY_BELOW_NORMAL);
}

pub(crate) struct Selection {
    pub id: u64,
    pub files: Arc<Vec<PathBuf>>,
    pub index: usize,
    /// Browsing direction, which decides the neighbor decoded first.
    pub forward: bool,
}
impl Selection {
    fn path(&self) -> &Path {
        &self.files[self.index]
    }

    /// Paths worth keeping decoded, most valuable first.
    fn wanted(&self) -> Vec<&Path> {
        let step = if self.forward { 1 } else { -1 };
        [0, step, -step, 2 * step]
            .into_iter()
            .filter_map(|offset| {
                let index = self.index.checked_add_signed(offset)?;
                self.files.get(index).map(PathBuf::as_path)
            })
            .collect()
    }
}

struct Entry<T> {
    path: PathBuf,
    basic: Basic,
    value: T,
    size: usize,
    /// Whether it has every pixel of the photo.
    whole: bool,
    /// A failure is reported once. The cause may be temporary, such as a locked file.
    once: bool,
}

/// A decode that is under way.
struct Job {
    path: PathBuf,
    /// Whether it runs on the worker that serves the selected photo.
    serving: bool,
    stop: Arc<AtomicBool>,
}

enum Task<T> {
    /// Whether every pixel is needed, and a flag set once the photo is no longer worth decoding.
    Decode(PathBuf, bool, Arc<AtomicBool>),
    Deliver {
        id: u64,
        path: PathBuf,
        basic: Basic,
        value: T,
        /// The photo is on the screen already, with fewer pixels.
        again: bool,
    },
}

/// Scheduling decisions, independent of threads, decoders and the UI.
struct Schedule<T> {
    selection: Option<Selection>,
    delivered: bool,
    /// Whether the view is so close that photos are needed with every pixel.
    whole: bool,
    /// Whether that is only for the selected photo, and those around it stay as they are.
    alone: bool,
    /// Whether the selection was delivered as it is needed, or cannot be.
    settled: bool,
    /// Whether that is because it could not be decoded whole.
    refused: bool,
    /// Whether the preview of the selection was asked for.
    previewed: bool,
    warm: Option<PathBuf>,
    /// Only an explicitly named file is known to be the right photo before selection.
    launch: Option<PathBuf>,
    entries: Vec<Entry<T>>,
    in_flight: Vec<Job>,
    /// Prefetches attempted for this selection, so an evicted result is not decoded again.
    attempted: Vec<PathBuf>,
    budget: usize,
    /// The least that is kept of everything, before photos outside the browsing window go.
    passed_budget: usize,
}
impl<T: Clone> Schedule<T> {
    fn new(budget: usize) -> Self {
        Self {
            selection: None,
            delivered: true,
            whole: false,
            alone: false,
            settled: true,
            refused: false,
            previewed: true,
            warm: None,
            launch: None,
            entries: Vec::new(),
            in_flight: Vec::new(),
            attempted: Vec::new(),
            budget,
            passed_budget: budget,
        }
    }

    fn select(&mut self, selection: Selection) {
        self.launch = None;
        self.stop_outdated(&selection);
        self.selection = Some(selection);
        if std::mem::take(&mut self.alone) {
            self.whole = false;
        }
        self.delivered = false;
        self.settled = false;
        self.refused = false;
        self.previewed = false;
        self.attempted.clear();
    }

    /// Whether the view needs every pixel from now on, perhaps of the selected photo `alone`. Says
    /// whether that is new.
    fn set_whole(&mut self, whole: bool, alone: bool) -> bool {
        let new = whole && (!self.whole || self.alone && !alone);
        self.whole = whole;
        self.alone = alone;
        if new {
            // The neighbors on hand may not do any more.
            self.attempted.clear();
            self.try_again();
        }
        new
    }

    /// The cause of a failure may be gone, such as a lock on the file.
    fn try_again(&mut self) {
        if std::mem::take(&mut self.refused) {
            self.settled = false;
        }
    }

    /// The same photo has another name or place now.
    fn moved(&mut self, files: Arc<Vec<PathBuf>>, index: usize) {
        let Some(selection) = &mut self.selection else {
            return;
        };
        let old = selection.path().to_path_buf();
        (selection.files, selection.index) = (files, index);
        let new = selection.path().to_path_buf();
        if old != new {
            self.entries.retain(|entry| entry.path != new);
            for entry in self.entries.iter_mut().filter(|entry| entry.path == old) {
                entry.path.clone_from(&new);
            }
            self.try_again();
        }
    }

    /// Frees the workers from photos already passed, which may take far longer than a key repeat.
    fn stop_outdated(&self, selection: &Selection) {
        let path = selection.path();
        let wanted = selection.wanted();
        for job in &self.in_flight {
            // Its worker also delivers photos that are already decoded.
            let blocks_selected = job.serving && job.path != path;
            if blocks_selected || !wanted.contains(&job.path.as_path()) {
                job.stop.store(true, Ordering::Relaxed);
            }
        }
    }

    fn cached(&self, path: &Path) -> Option<&Entry<T>> {
        self.entries.iter().find(|entry| entry.path == path)
    }

    fn busy(&self, path: &Path) -> bool {
        self.in_flight.iter().any(|job| job.path == path)
    }

    /// Whether the photo is on hand the way it is needed.
    fn ready(&self, path: &Path) -> bool {
        self.cached(path)
            .is_some_and(|entry| entry.whole || !self.whole || self.alone)
    }

    fn begin(&mut self, path: PathBuf, serving: bool) -> Task<T> {
        let stop = Arc::new(AtomicBool::new(false));
        self.in_flight.push(Job {
            path: path.clone(),
            serving,
            stop: stop.clone(),
        });
        Task::Decode(path, self.whole && (serving || !self.alone), stop)
    }

    /// The next job for the worker that serves the selected photo.
    fn next_selected(&mut self) -> Option<Task<T>> {
        let again = self.delivered;
        if !again || (self.whole && !self.settled) {
            let selection = self.selection.as_ref()?;
            let path = selection.path();
            // Fewer pixels than needed are better than none, but only once.
            let position = self
                .entries
                .iter()
                .position(|entry| entry.path == path && (entry.whole || !again));
            if let Some(position) = position {
                let entry = &self.entries[position];
                let once = entry.once;
                self.settled = entry.whole;
                self.refused = once && again;
                let task = Task::Deliver {
                    id: selection.id,
                    path: entry.path.clone(),
                    basic: entry.basic.clone(),
                    value: entry.value.clone(),
                    again,
                };
                self.delivered = true;
                if once {
                    self.entries.remove(position);
                }
                return Some(task);
            }
            if self.busy(path) {
                return None;
            }
            let path = path.to_path_buf();
            return Some(self.begin(path, true));
        }
        None
    }

    /// A selected photo that is not ready yet, to show its preview meanwhile.
    fn next_preview(&mut self) -> Option<(u64, PathBuf)> {
        if self.delivered || self.previewed {
            return None;
        }
        self.previewed = true;
        let selection = self.selection.as_ref()?;
        let path = selection.path();
        self.cached(path)
            .is_none()
            .then(|| (selection.id, path.to_path_buf()))
    }

    /// The photo requested during launch, before any album is known.
    fn next_warm(&mut self) -> Option<Task<T>> {
        let path = self.warm.take()?;
        if self.cached(&path).is_some() || self.busy(&path) {
            return None;
        }
        Some(self.begin(path, true))
    }

    fn next_prefetch(&mut self) -> Option<Task<T>> {
        let selection = self.selection.as_ref()?;
        let wanted = selection.wanted();
        let held: usize = wanted
            .iter()
            .filter_map(|path| self.cached(path))
            .map(|entry| entry.size)
            .sum();
        let largest = self.entries.iter().map(|entry| entry.size).max();
        if held + largest.unwrap_or(0) > self.budget {
            return None;
        }
        let path = wanted.into_iter().skip(1).find(|path| {
            !self.ready(path)
                && !self.busy(path)
                && !self.attempted.iter().any(|tried| tried == path)
        })?;
        let path = path.to_path_buf();
        self.attempted.push(path.clone());
        Some(self.begin(path, false))
    }

    /// A delivered entry was found to be out of date, so its file must be decoded again.
    fn invalidate(&mut self, path: &Path, id: u64) {
        self.entries.retain(|entry| entry.path != path);
        if self.selection.as_ref().is_some_and(|s| s.id == id) {
            self.delivered = false;
            self.settled = false;
        }
    }

    fn finish(&mut self, path: PathBuf, basic: Basic, value: T, size: usize, whole: bool) {
        self.store(path, basic, value, size, whole, false);
        self.evict();
    }

    fn finish_failed(&mut self, path: PathBuf, basic: Basic, value: T) {
        self.store(path, basic, value, 0, true, true);
    }

    /// Forgets a stopped decode or a failed prefetch, so selecting that photo tries it again.
    fn abandon(&mut self, path: &Path) {
        self.in_flight.retain(|job| job.path != path);
    }

    fn store(
        &mut self,
        path: PathBuf,
        basic: Basic,
        value: T,
        size: usize,
        whole: bool,
        once: bool,
    ) {
        self.in_flight.retain(|job| job.path != path);
        self.entries.retain(|entry| entry.path != path);
        self.entries.push(Entry {
            path,
            basic,
            value,
            size,
            whole,
            once,
        });
    }

    /// Drops photos outside the browsing window first, oldest first, then the farthest neighbor.
    fn evict(&mut self) {
        loop {
            let held = self.entries.iter().map(|e| e.size).sum::<usize>();
            // Before anything is selected, nothing is known to be outside.
            let known = self.selection.is_some();
            if held <= self.budget && !(known && held > self.passed_budget) {
                return;
            }
            let wanted = self.selection.as_ref().map(Selection::wanted);
            let rank = |path: &Path| {
                wanted
                    .as_ref()
                    .and_then(|wanted| wanted.iter().position(|item| *item == path))
            };
            let victim = self
                .entries
                .iter()
                .position(|entry| rank(&entry.path).is_none())
                .or_else(|| {
                    (0..self.entries.len())
                        .filter(|&index| rank(&self.entries[index].path) != Some(0))
                        .max_by_key(|&index| rank(&self.entries[index].path))
                });
            let Some(victim) = victim else {
                return;
            };
            // The neighbors may stay until the whole budget is used.
            if held <= self.budget && rank(&self.entries[victim].path).is_some() {
                return;
            }
            self.entries.remove(victim);
        }
    }
}

type Shared = Arc<(Mutex<Schedule<Result<Pixels, String>>>, Condvar)>;

#[derive(Clone)]
pub(crate) struct PhotoLoader {
    shared: Shared,
}
impl PhotoLoader {
    pub fn new(events: Events) -> Self {
        let schedule = Schedule {
            passed_budget: PASSED_BUDGET,
            ..Schedule::new(CACHE_BUDGET)
        };
        let shared: Shared = Arc::new((Mutex::new(schedule), Condvar::new()));
        let worker = shared.clone();
        let previews = events.clone();
        std::thread::spawn(move || serve_selection(worker, events));
        let worker = shared.clone();
        std::thread::spawn(move || serve_previews(worker, previews));
        let worker = shared.clone();
        std::thread::spawn(move || {
            lower_thread_priority();
            prefetch(worker);
        });
        Self { shared }
    }

    pub fn select(&self, selection: Selection) {
        self.shared.0.lock().unwrap().select(selection);
        self.shared.1.notify_all();
    }

    /// Asks for photos with every pixel, or as many as the monitor can show.
    pub fn set_whole(&self, whole: bool, alone: bool) {
        let new = self.shared.0.lock().unwrap().set_whole(whole, alone);
        if new {
            self.shared.1.notify_all();
        }
    }

    /// Tells where the selected photo is after its folder or the file was renamed.
    pub fn moved(&self, files: Arc<Vec<PathBuf>>, index: usize) {
        self.shared.0.lock().unwrap().moved(files, index);
        self.shared.1.notify_all();
    }

    /// Remember the file while its parent folder is still being listed.
    pub fn warm_named(&self, path: PathBuf) {
        let mut schedule = self.shared.0.lock().unwrap();
        if schedule.selection.is_none() && first_look::active() {
            schedule.launch = Some(path.clone());
        }
        schedule.warm = Some(path);
        drop(schedule);
        self.shared.1.notify_all();
    }

    /// Starts decoding a launch target while the window and renderer are still initializing.
    pub fn warm(&self, path: PathBuf) {
        self.shared.0.lock().unwrap().warm = Some(path);
        self.shared.1.notify_all();
    }
}

pub(crate) struct ThumbnailJob {
    pub album: u64,
    pub files: Arc<Vec<PathBuf>>,
    /// Consumed from the end, so the photos nearest the selection come last in this list.
    pub indexes: Vec<usize>,
}

struct ThumbnailInFlight {
    album: u64,
    index: usize,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
struct ThumbnailQueue {
    job: Option<ThumbnailJob>,
    in_flight: Vec<ThumbnailInFlight>,
    /// Until then a single decode runs, which leaves the processor to the photo and the window.
    photo_shown: bool,
}
impl ThumbnailQueue {
    /// Replaces unfinished work: each selection lists every thumbnail it still needs.
    fn request(&mut self, mut job: ThumbnailJob) {
        for active in &self.in_flight {
            if active.album != job.album || !job.indexes.contains(&active.index) {
                active.stop.store(true, Ordering::Relaxed);
            }
        }
        job.indexes.retain(|index| {
            !self.in_flight.iter().any(|active| {
                active.album == job.album
                    && active.index == *index
                    && !active.stop.load(Ordering::Relaxed)
            })
        });
        self.job = Some(job);
    }

    fn next(&mut self) -> Option<(u64, usize, PathBuf, Arc<AtomicBool>)> {
        if !self.photo_shown && !self.in_flight.is_empty() {
            return None;
        }
        let job = self.job.as_mut()?;
        let index = job.indexes.pop()?;
        let (album, path) = (job.album, job.files[index].clone());
        let stop = Arc::new(AtomicBool::new(false));
        self.in_flight.push(ThumbnailInFlight {
            album,
            index,
            stop: stop.clone(),
        });
        Some((album, index, path, stop))
    }

    fn finish(&mut self, stop: &Arc<AtomicBool>) {
        self.in_flight
            .retain(|active| !Arc::ptr_eq(&active.stop, stop));
    }
}

/// Runs apart from photo decoding, so a thumbnail never delays a selected photo.
#[derive(Clone)]
pub(crate) struct ThumbnailWorkers {
    pending: Arc<(Mutex<ThumbnailQueue>, Condvar)>,
}
impl ThumbnailWorkers {
    pub fn new(events: Events, size: ThumbnailSize) -> Self {
        // Each may hold a whole decoded photo, so more would cost memory for little.
        const MOST: usize = 3;
        let threads = std::thread::available_parallelism().map_or(1, |count| count.get() / 2);
        let pending = Arc::new((Mutex::new(ThumbnailQueue::default()), Condvar::new()));
        let turn = Arc::new(Mutex::new(()));
        for _ in 0..threads.clamp(1, MOST) {
            let (pending, turn, events) = (pending.clone(), turn.clone(), events.clone());
            std::thread::spawn(move || {
                lower_thread_priority();
                serve_thumbnails(&pending, size, &turn, &events);
            });
        }
        Self { pending }
    }

    pub fn request(&self, job: ThumbnailJob) {
        self.pending.0.lock().unwrap().request(job);
        self.pending.1.notify_all();
    }

    pub fn set_photo_shown(&self, shown: bool) {
        self.pending.0.lock().unwrap().photo_shown = shown;
        self.pending.1.notify_all();
    }
}

fn serve_thumbnails(
    pending: &(Mutex<ThumbnailQueue>, Condvar),
    size: ThumbnailSize,
    turn: &Mutex<()>,
    events: &Events,
) {
    loop {
        let (album, index, path, stop) = {
            let mut queue = pending.0.lock().unwrap();
            loop {
                if let Some(task) = queue.next() {
                    break task;
                }
                queue = pending.1.wait(queue).unwrap();
            }
        };
        let result = decode_thumbnail(&path, size, &stop, turn);
        // A completed thumbnail remains reusable after a photo selection changes.
        // Folder identity, not selection identity, determines whether it is valid.
        let sent = result.is_none_or(|result| {
            events
                .send(match size {
                    ThumbnailSize::Small => Event::Thumb(album, index, result),
                    ThumbnailSize::Large => Event::LargeThumb(album, index, result),
                })
                .is_ok()
        });
        pending.0.lock().unwrap().finish(&stop);
        if !sent {
            return;
        }
    }
}

fn size(pixels: &Pixels) -> usize {
    let backdrop = pixels
        .backdrop
        .as_ref()
        .map_or(0, |b| b.buffer.as_bytes().len());
    pixels.buffer.as_bytes().len() + backdrop
}

fn decode_into(
    shared: &Shared,
    path: PathBuf,
    whole: bool,
    stop: &AtomicBool,
    report_failure: bool,
) {
    // Read first: a file replaced during decoding then fails the later comparison.
    let basic = Basic::read(&path);
    let result = decode_photo(&path, whole, stop);
    let mut early = None;
    {
        let mut schedule = shared.0.lock().unwrap();
        match result {
            Some(Ok(pixels)) => {
                // The UI may be busy creating the graphics context when the album arrives.
                // Only the named launch file can be shown before the UI makes its selection.
                if schedule.launch.as_ref() == Some(&path) {
                    schedule.launch = None;
                    early = Some((path.clone(), basic.clone(), pixels.clone()));
                }
                let (bytes, whole) = (size(&pixels), pixels.whole());
                schedule.finish(path, basic, Ok(pixels), bytes, whole);
            }
            Some(result) if report_failure => schedule.finish_failed(path, basic, result),
            _ => schedule.abandon(&path),
        }
    }
    shared.1.notify_all();
    // Check the file outside the lock. Normal delivery will check the cached pixels again.
    if let Some((path, basic, pixels)) = early {
        if Basic::read(&path).unchanged_since(&basic) && !stop.load(Ordering::Relaxed) {
            first_look::offer(&pixels, pixels.size, false);
        }
    }
}

fn serve_selection(shared: Shared, events: Events) {
    loop {
        let task = {
            let mut schedule = shared.0.lock().unwrap();
            loop {
                if let Some(task) = schedule.next_selected().or_else(|| schedule.next_warm()) {
                    break task;
                }
                schedule = shared.1.wait(schedule).unwrap();
            }
        };
        match task {
            Task::Decode(path, whole, stop) => decode_into(&shared, path, whole, &stop, true),
            Task::Deliver {
                id,
                path,
                basic,
                value,
                again,
            } => {
                let current = Basic::read(&path);
                if !current.unchanged_since(&basic) {
                    shared.0.lock().unwrap().invalidate(&path, id);
                    continue;
                }
                if let Ok(pixels) = &value {
                    first_look::offer(pixels, pixels.size, false);
                }
                let event = match value {
                    Ok(pixels) if again => Event::Whole(id, pixels),
                    // The photo on the screen is better than an error.
                    Err(_) if again => continue,
                    value => Event::Photo(id, value, current),
                };
                if events.send(event).is_err() {
                    return;
                }
            }
        }
    }
}

/// Runs apart from decoding, so browsing past photos still being decoded shows each preview.
fn serve_previews(shared: Shared, events: Events) {
    loop {
        let (id, path) = {
            let mut schedule = shared.0.lock().unwrap();
            loop {
                if let Some(task) = schedule.next_preview() {
                    break task;
                }
                schedule = shared.1.wait(schedule).unwrap();
            }
        };
        if let Some((pixels, size)) = decode_preview(&path) {
            first_look::offer(&pixels, size, true);
            if events.send(Event::Preview(id, pixels, size)).is_err() {
                return;
            }
        }
    }
}

fn prefetch(shared: Shared) {
    loop {
        let task = {
            let mut schedule = shared.0.lock().unwrap();
            loop {
                if let Some(task) = schedule.next_prefetch() {
                    break task;
                }
                schedule = shared.1.wait(schedule).unwrap();
            }
        };
        if let Task::Decode(path, whole, stop) = task {
            decode_into(&shared, path, whole, &stop, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album(count: usize) -> Arc<Vec<PathBuf>> {
        Arc::new((0..count).map(|i| PathBuf::from(format!("{i}"))).collect())
    }

    fn selection(files: &Arc<Vec<PathBuf>>, id: u64, index: usize, forward: bool) -> Selection {
        Selection {
            id,
            files: files.clone(),
            index,
            forward,
        }
    }

    fn basic() -> Basic {
        Basic::read(Path::new("missing-test-file"))
    }

    fn decoding(task: Option<Task<u8>>) -> Option<PathBuf> {
        match task {
            Some(Task::Decode(path, ..)) => Some(path),
            _ => None,
        }
    }

    fn cached(schedule: &Schedule<u8>) -> Vec<String> {
        schedule
            .entries
            .iter()
            .map(|entry| entry.path.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn neighbors_follow_the_browsing_direction_and_stay_in_bounds() {
        let files = album(5);
        let names = |selection: Selection| {
            selection
                .wanted()
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(selection(&files, 1, 2, true)), ["2", "3", "1", "4"]);
        assert_eq!(names(selection(&files, 1, 2, false)), ["2", "1", "3", "0"]);
        assert_eq!(names(selection(&files, 1, 0, true)), ["0", "1", "2"]);
        assert_eq!(names(selection(&files, 1, 4, true)), ["4", "3"]);
    }

    #[test]
    fn selected_photo_is_decoded_once_and_a_cached_result_is_delivered() {
        let files = album(3);
        let mut schedule = Schedule::<u8>::new(100);
        schedule.select(selection(&files, 7, 0, true));
        assert_eq!(decoding(schedule.next_selected()), Some(files[0].clone()));
        assert!(
            schedule.next_selected().is_none(),
            "an in-flight photo must not be decoded twice"
        );
        schedule.finish(files[0].clone(), basic(), 9, 10, true);
        match schedule.next_selected() {
            Some(Task::Deliver { id, value, .. }) => assert_eq!((id, value), (7, 9)),
            _ => panic!("the finished photo must be delivered"),
        }
        assert!(schedule.next_selected().is_none());
    }

    #[test]
    fn a_preview_is_asked_for_once_and_only_while_the_photo_is_missing() {
        let files = album(3);
        let mut schedule = Schedule::<u8>::new(100);
        assert!(schedule.next_preview().is_none());
        schedule.select(selection(&files, 1, 0, true));
        assert_eq!(schedule.next_preview(), Some((1, files[0].clone())));
        assert!(schedule.next_preview().is_none());
        // A photo still being prefetched is missing too.
        assert_eq!(decoding(schedule.next_prefetch()), Some(files[1].clone()));
        schedule.select(selection(&files, 2, 1, true));
        assert_eq!(schedule.next_preview(), Some((2, files[1].clone())));
        schedule.finish(files[1].clone(), basic(), 1, 10, true);
        schedule.select(selection(&files, 3, 1, true));
        assert!(schedule.next_preview().is_none());
    }

    #[test]
    fn selection_waits_for_a_prefetch_of_the_same_photo() {
        let files = album(3);
        let mut schedule = Schedule::<u8>::new(100);
        schedule.select(selection(&files, 1, 0, true));
        assert_eq!(decoding(schedule.next_prefetch()), Some(files[1].clone()));
        schedule.select(selection(&files, 2, 1, true));
        assert!(schedule.next_selected().is_none());
        schedule.finish(files[1].clone(), basic(), 1, 10, true);
        assert!(matches!(
            schedule.next_selected(),
            Some(Task::Deliver { id: 2, .. })
        ));
    }

    #[test]
    fn changed_files_are_decoded_again_for_the_current_selection_only() {
        let files = album(2);
        let mut schedule = Schedule::<u8>::new(100);
        schedule.select(selection(&files, 1, 0, true));
        schedule.finish(files[0].clone(), basic(), 1, 10, true);
        assert!(schedule.next_selected().is_some());
        schedule.invalidate(&files[0], 1);
        assert_eq!(decoding(schedule.next_selected()), Some(files[0].clone()));

        schedule.finish(files[0].clone(), basic(), 2, 10, true);
        assert!(schedule.next_selected().is_some());
        schedule.select(selection(&files, 2, 1, true));
        schedule.finish(files[1].clone(), basic(), 3, 10, true);
        assert!(schedule.next_selected().is_some());
        schedule.invalidate(&files[0], 1);
        assert!(
            schedule.next_selected().is_none(),
            "a stale delivery must not reopen a newer, finished selection"
        );
    }

    #[test]
    fn failures_are_reported_once_and_tried_again_on_the_next_selection() {
        let files = album(1);
        let mut schedule = Schedule::<u8>::new(100);
        schedule.select(selection(&files, 1, 0, true));
        assert!(schedule.next_selected().is_some());
        schedule.finish_failed(files[0].clone(), basic(), 9);
        assert!(matches!(
            schedule.next_selected(),
            Some(Task::Deliver { value: 9, .. })
        ));
        schedule.select(selection(&files, 2, 0, true));
        assert_eq!(decoding(schedule.next_selected()), Some(files[0].clone()));
    }

    #[test]
    fn a_failed_prefetch_releases_a_waiting_selection_to_try_itself() {
        let files = album(2);
        let mut schedule = Schedule::<u8>::new(100);
        schedule.select(selection(&files, 1, 0, true));
        assert_eq!(decoding(schedule.next_prefetch()), Some(files[1].clone()));
        schedule.select(selection(&files, 2, 1, true));
        assert!(schedule.next_selected().is_none());
        schedule.abandon(&files[1]);
        assert_eq!(decoding(schedule.next_selected()), Some(files[1].clone()));
    }

    #[test]
    fn photos_already_passed_stop_decoding() {
        let files = album(9);
        let stop = |task: Option<Task<u8>>| match task {
            Some(Task::Decode(_, _, stop)) => stop,
            _ => panic!("a decode must start"),
        };
        let stopped = |stop: &AtomicBool| stop.load(Ordering::Relaxed);
        let mut schedule = Schedule::<u8>::new(100);
        schedule.select(selection(&files, 1, 0, true));
        let first = stop(schedule.next_selected());
        let second = stop(schedule.next_prefetch());
        schedule.select(selection(&files, 2, 1, true));
        assert!(stopped(&first), "it would keep the selection waiting");
        assert!(!stopped(&second), "it is the selection");
        schedule.select(selection(&files, 3, 2, true));
        assert!(!stopped(&second), "a neighbor is worth finishing");
        schedule.select(selection(&files, 4, 6, true));
        assert!(stopped(&second));

        schedule.select(selection(&files, 5, 0, true));
        assert!(schedule.next_selected().is_none(), "it is still stopping");
        schedule.abandon(&files[0]);
        assert!(!stopped(&stop(schedule.next_selected())));

        // Going back at once to a decoded photo must not wait for the one just left.
        schedule.finish(files[1].clone(), basic(), 1, 10, true);
        schedule.select(selection(&files, 6, 0, true));
        schedule.abandon(&files[0]);
        let left = stop(schedule.next_selected());
        schedule.select(selection(&files, 7, 1, true));
        assert!(stopped(&left));
        assert!(matches!(
            schedule.next_selected(),
            Some(Task::Deliver { value: 1, .. })
        ));
    }

    #[test]
    fn thumbnails_are_shared_out_once_and_stop_when_no_longer_needed() {
        let files = album(20);
        let job = |album, indexes: &[usize]| ThumbnailJob {
            album,
            files: files.clone(),
            indexes: indexes.to_vec(),
        };
        let stopped = |stop: &AtomicBool| stop.load(Ordering::Relaxed);
        let mut queue = ThumbnailQueue::default();
        queue.request(job(1, &[3, 2, 1, 0]));
        let (_, alone, _, stop) = queue.next().unwrap();
        assert!(
            alone == 0 && queue.next().is_none(),
            "the photo comes first"
        );
        queue.finish(&stop);
        queue.photo_shown = true;
        let (_, first, _, first_stop) = queue.next().unwrap();
        let (_, second, _, second_stop) = queue.next().unwrap();
        assert_eq!((first, second), (1, 2));

        queue.request(job(1, &[4, 3, 2]));
        assert!(stopped(&first_stop) && !stopped(&second_stop));
        assert_eq!(queue.next().unwrap().1, 3, "2 is under way already");
        assert_eq!(queue.next().unwrap().1, 4);
        assert!(queue.next().is_none());

        // Needed again while its stopped decode is still ending.
        queue.request(job(1, &[1]));
        let (_, again, _, again_stop) = queue.next().unwrap();
        queue.finish(&first_stop);
        assert!(again == 1 && !stopped(&again_stop));
        queue.request(job(2, &[1]));
        assert!(stopped(&again_stop), "another album has other photos");
        assert_eq!(queue.next().unwrap().0, 2);
    }

    #[test]
    fn prefetch_tries_each_neighbor_once_per_selection() {
        let files = album(4);
        let mut schedule = Schedule::<u8>::new(100);
        schedule.select(selection(&files, 1, 1, true));
        let order: Vec<_> = std::iter::from_fn(|| decoding(schedule.next_prefetch())).collect();
        assert_eq!(
            order,
            [files[2].clone(), files[0].clone(), files[3].clone()]
        );
        schedule.in_flight.clear();
        assert!(
            schedule.next_prefetch().is_none(),
            "an evicted neighbor must not be decoded repeatedly"
        );
    }

    #[test]
    fn eviction_removes_old_photos_first_and_keeps_the_selection() {
        let files = album(6);
        let mut schedule = Schedule::<u8>::new(30);
        schedule.select(selection(&files, 1, 0, true));
        schedule.finish(files[0].clone(), basic(), 0, 10, true);
        schedule.select(selection(&files, 2, 3, true));
        for index in [3, 4, 2] {
            schedule.finish(files[index].clone(), basic(), 0, 10, true);
        }
        assert_eq!(cached(&schedule), ["3", "4", "2"]);
        schedule.finish(files[5].clone(), basic(), 0, 10, true);
        assert_eq!(
            cached(&schedule),
            ["3", "4", "2"],
            "the farthest neighbor goes first"
        );
        schedule.finish(files[3].clone(), basic(), 0, 100, true);
        assert_eq!(
            cached(&schedule),
            ["3"],
            "an oversized selected photo stays displayable"
        );
    }

    #[test]
    fn prefetch_stops_when_another_photo_cannot_fit() {
        let files = album(4);
        let mut schedule = Schedule::<u8>::new(25);
        schedule.select(selection(&files, 1, 1, true));
        schedule.finish(files[1].clone(), basic(), 0, 10, true);
        assert_eq!(decoding(schedule.next_prefetch()), Some(files[2].clone()));
        schedule.finish(files[2].clone(), basic(), 0, 10, true);
        assert!(schedule.next_prefetch().is_none());
    }

    #[test]
    fn launch_target_is_reused_when_its_selection_arrives() {
        let files = album(2);
        let mut schedule = Schedule::<u8>::new(100);
        schedule.warm = Some(files[1].clone());
        schedule.launch = schedule.warm.clone();
        assert_eq!(decoding(schedule.next_warm()), Some(files[1].clone()));
        schedule.select(selection(&files, 1, 1, true));
        assert!(schedule.launch.is_none(), "normal delivery takes over");
        assert!(schedule.next_selected().is_none());
        schedule.finish(files[1].clone(), basic(), 1, 10, true);
        assert!(matches!(
            schedule.next_selected(),
            Some(Task::Deliver { .. })
        ));
    }

    #[test]
    fn a_closer_view_brings_the_whole_photo_after_the_reduced_one() {
        let files = album(2);
        let mut schedule = Schedule::<u8>::new(100);
        let whole = |task| match task {
            Some(Task::Decode(_, whole, _)) => whole,
            _ => panic!("a decode must start"),
        };
        let delivered = |task| match task {
            Some(Task::Deliver { value, again, .. }) => (value, again),
            _ => panic!("a photo must be delivered"),
        };
        schedule.select(selection(&files, 1, 0, true));
        assert!(!whole(schedule.next_selected()));
        schedule.finish(files[0].clone(), basic(), 1, 10, false);
        assert_eq!(delivered(schedule.next_selected()), (1, false));
        assert!(schedule.next_selected().is_none());
        assert!(!whole(schedule.next_prefetch()));
        schedule.finish(files[1].clone(), basic(), 2, 10, false);

        assert!(schedule.set_whole(true, false) && !schedule.set_whole(true, false));
        assert!(whole(schedule.next_selected()));
        schedule.finish(files[0].clone(), basic(), 3, 40, true);
        assert_eq!(delivered(schedule.next_selected()), (3, true));
        assert!(schedule.next_selected().is_none());

        // The next photo is shown at once with what there is of it.
        schedule.select(selection(&files, 2, 1, true));
        assert_eq!(delivered(schedule.next_selected()), (2, false));
        assert!(whole(schedule.next_selected()));
        schedule.finish_failed(files[1].clone(), basic(), 4);
        assert_eq!(delivered(schedule.next_selected()), (4, true));
        assert!(
            schedule.next_selected().is_none(),
            "it is not tried forever"
        );
        assert!(!schedule.set_whole(false, false) && schedule.set_whole(true, false));
        assert!(whole(schedule.next_selected()), "it may work now");
        schedule.finish_failed(files[1].clone(), basic(), 4);
        assert_eq!(delivered(schedule.next_selected()), (4, true));
        let renamed = Arc::new(vec![files[0].clone(), PathBuf::from("renamed")]);
        schedule.moved(renamed.clone(), 1);
        assert_eq!(decoding(schedule.next_selected()), Some(renamed[1].clone()));

        assert!(!schedule.set_whole(false, false));
        schedule.select(selection(&files, 3, 0, true));
        assert_eq!(delivered(schedule.next_selected()), (3, false));
        assert!(schedule.next_selected().is_none());
    }

    #[test]
    fn a_short_look_from_close_by_takes_only_that_photo_whole() {
        let files = album(3);
        let mut schedule = Schedule::<u8>::new(100);
        let decode = |task| match task {
            Some(Task::Decode(path, whole, _)) => (path, whole),
            _ => panic!("a decode must start"),
        };
        schedule.select(selection(&files, 1, 0, true));
        assert!(!decode(schedule.next_selected()).1);
        schedule.finish(files[0].clone(), basic(), 1, 10, false);
        assert!(schedule.next_selected().is_some(), "delivered");
        assert!(schedule.set_whole(true, true) && !schedule.set_whole(true, true));
        assert_eq!(decode(schedule.next_selected()), (files[0].clone(), true));
        assert_eq!(decode(schedule.next_prefetch()), (files[1].clone(), false));
        schedule.finish(files[1].clone(), basic(), 2, 10, false);
        // It ends with the photo.
        schedule.select(selection(&files, 2, 1, true));
        assert!(schedule.next_selected().is_some(), "delivered");
        assert!(schedule.next_selected().is_none());
        assert_eq!(decode(schedule.next_prefetch()), (files[2].clone(), false));
        // A view that stays close needs the others too.
        assert!(schedule.set_whole(true, true) && schedule.set_whole(true, false));
        assert_eq!(decode(schedule.next_selected()), (files[1].clone(), true));
    }

    #[test]
    fn photos_already_passed_go_before_the_budget_is_used_up() {
        let files = album(6);
        let mut schedule = Schedule::<u8> {
            passed_budget: 25,
            ..Schedule::new(100)
        };
        schedule.finish(files[5].clone(), basic(), 0, 60, true);
        assert_eq!(cached(&schedule), ["5"], "nothing is selected yet");
        schedule.select(selection(&files, 1, 1, true));
        for index in [1, 2, 0, 3] {
            schedule.finish(files[index].clone(), basic(), 0, 10, true);
        }
        assert_eq!(cached(&schedule), ["1", "2", "0", "3"]);
    }
}
