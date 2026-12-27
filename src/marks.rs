//! Photos selected in the open folder, and what is done with all of them at once.
use crate::{
    AppWindow, Event, Events, State, Thumbnail, Work,
    decode::ThumbnailSize,
    delete_photos, file_actions,
    filing::{self, Filed, Writing},
    photo_info::display_path,
    photo_loader::{ThumbnailJob, ThumbnailWorkers},
    remove_photos, report,
};
use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{OsStr, OsString},
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
};

/// How many photos the pile in the corner shows.
const PILE: usize = 3;

struct Mark {
    /// Grows with every photo selected, because the newest lie on top.
    turn: u64,
    /// The picture of the thumbnail strip, once it is there.
    small: Image,
}

/// The selected photos of the open folder, by file name.
#[derive(Default)]
pub(crate) struct Marks {
    folder: PathBuf,
    /// One stays here when its file is replaced or briefly gone, as while another program saves it.
    here: HashMap<OsString, Mark>,
    /// Those in the Recycle Bin, from where they may return.
    deleted: HashMap<OsString, Mark>,
    turns: u64,
    /// What the view of all selected photos shows, and the larger pictures of those in sight.
    shown: Rc<VecModel<Thumbnail>>,
    large: HashMap<OsString, Image>,
    in_sight: Range<usize>,
    workers: Option<ThumbnailWorkers>,
}

impl Marks {
    fn mark(&self, file: &Path) -> Option<&Mark> {
        self.here.get(file.file_name()?)
    }

    pub(crate) fn contains(&self, file: &Path) -> bool {
        self.mark(file).is_some()
    }

    fn toggle(&mut self, file: &Path, small: Image) {
        let Some(name) = file.file_name() else {
            return;
        };
        if self.here.remove(name).is_none() {
            self.turns += 1;
            let turn = self.turns;
            self.here.insert(name.to_owned(), Mark { turn, small });
        }
    }

    pub(crate) fn rename(&mut self, old: &Path, new: &Path) {
        if old.parent() != Some(&self.folder) {
            return;
        }
        if let (Some(old), Some(new)) = (old.file_name(), new.file_name()) {
            let mark = self.here.remove(old);
            // Whatever had the new name before is another photo.
            self.here.remove(new);
            if let Some(mark) = mark {
                self.here.insert(new.to_owned(), mark);
            }
        }
    }

    /// The names of those in the open folder, as another one may have photos named alike.
    fn names<'a>(&self, files: &'a [PathBuf]) -> Vec<&'a OsStr> {
        let here = files
            .iter()
            .filter(|file| file.parent() == Some(&self.folder));
        here.filter_map(|file| file.file_name()).collect()
    }

    /// They are in another folder now, and will not come back by themselves.
    pub(crate) fn forget(&mut self, files: &[PathBuf]) {
        for name in self.names(files) {
            self.here.remove(name);
        }
    }

    /// Deleted photos are selected again once they are back, but not others with their names.
    pub(crate) fn put_away(&mut self, files: &[PathBuf]) {
        for name in self.names(files) {
            match self.here.remove(name) {
                Some(mark) => self.deleted.insert(name.to_owned(), mark),
                None => self.deleted.remove(name),
            };
        }
    }

    pub(crate) fn bring_back(&mut self, files: &[PathBuf]) {
        for name in self.names(files) {
            if let Some(mark) = self.deleted.remove(name) {
                self.here.insert(name.to_owned(), mark);
            }
        }
    }

    fn clear(&mut self) {
        self.here.clear();
        self.deleted.clear();
    }

    /// Another folder starts without a selection.
    pub(crate) fn open_folder(&mut self, folder: &Path) {
        if self.folder != folder {
            self.folder = folder.to_path_buf();
            self.clear();
        }
    }

    /// The open folder has another name now, and the same photos.
    pub(crate) fn folder_renamed(&mut self, folder: &Path) {
        if self.folder != folder {
            self.folder = folder.to_path_buf();
        }
    }

    fn places(&self, files: &[PathBuf]) -> Vec<usize> {
        if self.here.is_empty() {
            return Vec::new();
        }
        (0..files.len())
            .filter(|&place| self.contains(&files[place]))
            .collect()
    }

    pub(crate) fn among(&self, files: &[PathBuf]) -> Vec<PathBuf> {
        let places = self.places(files);
        places.iter().map(|&place| files[place].clone()).collect()
    }

    /// The pictures on the pile, the newest first.
    fn pile(&self, files: &[PathBuf], places: &[usize]) -> Vec<Image> {
        let marks = places.iter().filter_map(|&place| self.mark(&files[place]));
        let mut marks: Vec<&Mark> = marks.collect();
        marks.sort_unstable_by_key(|mark| std::cmp::Reverse(mark.turn));
        let top = marks.iter().take(PILE);
        top.map(|mark| mark.small.clone()).collect()
    }
}

/// Brings the window in line with the selection and the photo on screen.
pub(crate) fn refresh(ui: &AppWindow, state: &State) {
    let current = state.files.get(state.index);
    let places = state.marks.places(&state.files);
    ui.set_marked(current.is_some_and(|file| state.marks.contains(file)));
    if !places.is_empty() || ui.get_marked_count() > 0 {
        let pile = state.marks.pile(&state.files, &places);
        ui.set_marked_pile(ModelRc::new(VecModel::from(pile)));
    }
    ui.set_marked_count(places.len() as i32);
    if places.is_empty() {
        ui.set_marked_open(false);
    } else if ui.get_marked_open() {
        show_all(state, &places);
    }
    crate::compare::refresh(ui, state);
    for row in 0..state.thumbnails.row_count() {
        let Some(mut thumb) = state.thumbnails.row_data(row) else {
            continue;
        };
        let file = state.files.get(thumb.index as usize);
        let marked = file.is_some_and(|file| state.marks.contains(file));
        if thumb.marked != marked {
            thumb.marked = marked;
            state.thumbnails.set_row_data(row, thumb);
        }
    }
}

/// Fills the view of all selected photos, and asks for the larger pictures it lacks.
fn show_all(state: &State, places: &[usize]) {
    let marks = &state.marks;
    let photo = |&place: &usize| {
        let file = &state.files[place];
        let name = file.file_name().unwrap_or_default();
        let small = || marks.mark(file).map(|mark| mark.small.clone());
        // A photo that could not be decoded has an empty large picture.
        let large = marks.large.get(name).filter(|large| large.size().width > 0);
        Thumbnail {
            index: place as i32,
            label: name.to_string_lossy().as_ref().into(),
            image: large.cloned().or_else(small).unwrap_or_default(),
            marked: true,
        }
    };
    let photos: Vec<Thumbnail> = places.iter().map(photo).collect();
    if photos.len() == marks.shown.row_count() {
        // Only what changed, so that a photo under the pointer stays as it is.
        for (row, photo) in photos.into_iter().enumerate() {
            if marks.shown.row_data(row).as_ref() != Some(&photo) {
                marks.shown.set_row_data(row, photo);
            }
        }
    } else {
        marks.shown.set_vec(photos);
    }
    let end = marks.in_sight.end.min(places.len());
    let lacks = |place: &usize| {
        let name = state.files[*place].file_name().unwrap_or_default();
        !marks.large.contains_key(name)
    };
    let start = marks.in_sight.start.min(end);
    let missing = places[start..end].iter().copied().filter(lacks);
    if let Some(workers) = &marks.workers {
        workers.request(ThumbnailJob {
            album: state.album,
            files: state.files.clone(),
            indexes: missing.rev().collect(),
        });
    }
}

/// A picture of the strip has arrived.
pub(crate) fn small_loaded(ui: &AppWindow, state: &mut State, index: usize, image: &Image) {
    let name = state.files.get(index).and_then(|file| file.file_name());
    let mark = name.and_then(|name| state.marks.here.get_mut(name));
    if let Some(mark) = mark.filter(|mark| mark.small.size().width == 0) {
        mark.small = image.clone();
        refresh(ui, state);
    }
}

/// A larger picture has arrived. An empty one stands for a photo that cannot be read.
pub(crate) fn large_loaded(
    ui: &AppWindow,
    state: &mut State,
    album: u64,
    index: usize,
    image: Image,
) {
    if album != state.album || !ui.get_marked_open() {
        return;
    }
    if let Some(name) = state.files.get(index).and_then(|file| file.file_name()) {
        state.marks.large.insert(name.to_owned(), image);
        show_all(state, &state.marks.places(&state.files));
    }
}

/// Keeps larger pictures only for the photos in sight and as many before and after them.
fn seen(ui: &AppWindow, state: &mut State, first: usize, count: usize) {
    if !ui.get_marked_open() {
        return;
    }
    let places = state.marks.places(&state.files);
    let near = first.saturating_sub(count)..(first + 2 * count).min(places.len());
    let near = places.get(near).unwrap_or_default();
    let names: Vec<_> = near
        .iter()
        .filter_map(|&place| state.files[place].file_name())
        .collect();
    state
        .marks
        .large
        .retain(|name, _| names.contains(&name.as_os_str()));
    state.marks.in_sight = first..first + count;
    show_all(state, &places);
}

fn toggle(ui: &AppWindow, state: &mut State, index: usize) {
    if let Some(file) = state.files.get(index) {
        let small = state.thumbnail_cache.get(index).unwrap_or_default();
        state.marks.toggle(file, small);
        refresh(ui, state);
    }
}

fn clear(ui: &AppWindow, state: &mut State, _: &Events) {
    state.marks.clear();
    refresh(ui, state);
}

fn open(ui: &AppWindow, state: &mut State, tx: &Events) {
    let places = state.marks.places(&state.files);
    if places.is_empty() {
        return;
    }
    if state.marks.workers.is_none() {
        let workers = ThumbnailWorkers::new(tx.clone(), ThumbnailSize::Large);
        workers.set_photo_shown(true);
        state.marks.workers = Some(workers);
    }
    // The view says what is in sight once it is there.
    state.marks.in_sight = 0..0;
    show_all(state, &places);
    ui.set_marked_photos(ModelRc::from(state.marks.shown.clone()));
    ui.set_marked_open(true);
}

/// Frees what only the view of all selected photos needs.
fn closed(_: &AppWindow, state: &mut State, _: &Events) {
    state.marks.large.clear();
    state.marks.shown.set_vec(Vec::new());
    state.marks.in_sight = 0..0;
    if let Some(workers) = &state.marks.workers {
        workers.request(ThumbnailJob {
            album: state.album,
            files: state.files.clone(),
            indexes: Vec::new(),
        });
    }
}

pub(crate) struct Summary {
    folder: PathBuf,
    moving: bool,
    sent: usize,
    /// Copied there before and unchanged since.
    present: usize,
    failed: usize,
    first_error: String,
    /// The photos that left their folder.
    gone: Vec<PathBuf>,
}

impl Summary {
    fn message(&self) -> String {
        let mut parts = Vec::new();
        if self.sent > 0 || self.present + self.failed == 0 {
            parts.push(if self.moving {
                crate::say!("已移動 {} 張", "Moved {}", self.sent)
            } else {
                crate::say!("已複製 {} 張", "Copied {}", self.sent)
            });
        }
        if self.present > 0 {
            parts.push(crate::say!(
                "{} 張已經在那裡",
                "{} already there",
                self.present
            ));
        }
        if self.failed > 0 {
            let (failed, error) = (self.failed, &self.first_error);
            parts.push(if self.moving {
                crate::say!(
                    "{failed} 張無法移動（{error}）",
                    "{failed} could not be moved ({error})"
                )
            } else {
                crate::say!(
                    "{failed} 張無法複製（{error}）",
                    "{failed} could not be copied ({error})"
                )
            });
        }
        crate::say!(
            "{}：{}",
            "{}: {}",
            parts.join(crate::lang::tr("，", ", ")),
            display_path(&self.folder)
        )
    }
}

fn send_all(
    files: &[PathBuf],
    folder: &Path,
    moving: bool,
    mut progress: impl FnMut(usize),
) -> Result<Summary, String> {
    let resolve = |folder: &Path| folder.canonicalize().map_err(|e| e.to_string());
    if let Some(source) = files.first().and_then(|file| file.parent()) {
        if resolve(source)? == resolve(folder)? {
            return Err(crate::lang::tr(
                "照片已在這個資料夾",
                "The photo is already in this folder",
            )
            .into());
        }
    }
    let mut summary = Summary {
        folder: folder.to_path_buf(),
        moving,
        sent: 0,
        present: 0,
        failed: 0,
        first_error: String::new(),
        gone: Vec::new(),
    };
    for (done, file) in files.iter().enumerate() {
        progress(done);
        if !moving && file_actions::is_copied(file, folder) {
            summary.present += 1;
            continue;
        }
        let sent = if moving {
            file_actions::move_to(file, folder)
        } else {
            file_actions::copy_to(file, folder)
        };
        match sent {
            Ok(_) => {
                summary.sent += 1;
                if moving {
                    summary.gone.push(file.clone());
                }
            }
            Err(error) => {
                if summary.failed == 0 {
                    summary.first_error = error;
                }
                summary.failed += 1;
            }
        }
    }
    Ok(summary)
}

fn busy(ui: &AppWindow) -> bool {
    ui.get_filing() || ui.get_deleting() || ui.get_editing() || ui.get_picking()
}

fn send(ui: &AppWindow, state: &State, tx: &Events, moving: bool) {
    let files = state.marks.among(&state.files);
    if files.is_empty() || busy(ui) {
        return;
    }
    let tx = tx.clone();
    ui.set_filing(true);
    std::thread::spawn(move || {
        let title = if moving {
            crate::lang::tr("移動選取的照片到資料夾", "Move selected photos to folder")
        } else {
            crate::lang::tr("複製選取的照片到資料夾", "Copy selected photos to folder")
        };
        let work = if moving { Work::Moving } else { Work::Copying };
        let result = filing::choose_folder(title).map(|folder| {
            let _writing = Writing::begin();
            send_all(&files, &folder, moving, |done| {
                tx.offer(Event::Working(work, done + 1, files.len()));
            })
        });
        let _ = tx.send(Event::Filed(Filed::SentMarked(moving, result)));
    });
}

fn delete(ui: &AppWindow, state: &mut State, tx: &Events) {
    let files = state.marks.among(&state.files);
    if !files.is_empty() && !busy(ui) {
        delete_photos(ui, state, tx, files);
    }
}

pub(crate) fn sent(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    moving: bool,
    result: Option<Result<Summary, String>>,
) {
    match result {
        Some(Ok(summary)) => {
            state.borrow_mut().marks.forget(&summary.gone);
            remove_photos(ui, state, &summary.gone);
            report(ui, state, summary.message());
        }
        Some(Err(error)) => report(
            ui,
            state,
            if moving {
                crate::say!("無法移動：{error}", "Unable to move: {error}")
            } else {
                crate::say!("無法複製：{error}", "Unable to copy: {error}")
            },
        ),
        None => {}
    }
}

pub(crate) fn install(ui: &AppWindow, state: &Rc<RefCell<State>>, tx: &Events) {
    let connect = |action: fn(&AppWindow, &mut State, &Events)| {
        let (weak, state, tx) = (ui.as_weak(), state.clone(), tx.clone());
        move || {
            if let Some(ui) = weak.upgrade() {
                action(&ui, &mut state.borrow_mut(), &tx);
            }
        }
    };
    ui.on_toggle_mark(connect(|ui, state, _| toggle(ui, state, state.index)));
    ui.on_clear_marks(connect(clear));
    ui.on_open_marked(connect(open));
    ui.on_marked_closed(connect(closed));
    ui.on_copy_marked(connect(|ui, state, tx| send(ui, state, tx, false)));
    ui.on_move_marked(connect(|ui, state, tx| send(ui, state, tx, true)));
    ui.on_delete_marked(connect(delete));
    let (weak, shared) = (ui.as_weak(), state.clone());
    ui.on_mark_photo(move |index| {
        if let (Some(ui), Ok(index)) = (weak.upgrade(), usize::try_from(index)) {
            toggle(&ui, &mut shared.borrow_mut(), index);
        }
    });
    let (weak, shared) = (ui.as_weak(), state.clone());
    ui.on_marked_seen(move |first, count| {
        if let Some(ui) = weak.upgrade() {
            let (first, count) = (first.max(0) as usize, count.max(0) as usize);
            seen(&ui, &mut shared.borrow_mut(), first, count);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_follows_renames_and_ends_with_its_folder() {
        let files: Vec<_> = ["x/a.jpg", "x/b.jpg", "x/c.jpg"].map(PathBuf::from).into();
        let mut marks = Marks::default();
        marks.open_folder(Path::new("x"));
        for place in [0, 1, 1, 2] {
            marks.toggle(&files[place], Image::default());
        }
        assert_eq!(marks.among(&files), [files[0].clone(), files[2].clone()]);
        marks.rename(&files[0], Path::new("x/b.jpg"));
        marks.rename(Path::new("x/other.jpg"), Path::new("x/a.jpg"));
        assert_eq!(marks.among(&files), files[1..]);
        assert_eq!(marks.among(&files[..2]), files[1..2], "one is gone");
        assert_eq!(marks.among(&files), files[1..], "and back");
        marks.folder_renamed(Path::new("y"));
        marks.open_folder(Path::new("y"));
        assert_eq!(marks.among(&files), files[1..], "the same folder again");
        marks.open_folder(Path::new("z"));
        assert!(marks.among(&files).is_empty());
    }

    #[test]
    fn only_the_photos_that_were_picked_are_selected() {
        let files: Vec<_> = ["x/a.jpg", "x/b.jpg"].map(PathBuf::from).into();
        let mut marks = Marks::default();
        marks.open_folder(Path::new("x"));
        marks.toggle(&files[0], Image::default());
        marks.forget(&["y/a.jpg".into()]);
        assert_eq!(marks.among(&files), files[..1], "that was another folder");
        marks.put_away(&files[..1]);
        assert!(marks.among(&files).is_empty(), "another photo of that name");
        marks.bring_back(&files);
        assert_eq!(marks.among(&files), files[..1]);
        marks.rename(&files[1], &files[0]);
        assert!(marks.among(&files).is_empty(), "b.jpg was not selected");
    }

    #[test]
    fn the_newest_photos_lie_on_top_of_the_pile() {
        let files: Vec<_> = (0..5).map(|n| PathBuf::from(format!("{n}.jpg"))).collect();
        let mut marks = Marks::default();
        for place in [3, 0, 4, 1] {
            let size = 10 + place as u32;
            let picture = slint::SharedPixelBuffer::new(size, 1);
            marks.toggle(&files[place], Image::from_rgba8(picture));
        }
        let widths = |marks: &Marks| -> Vec<u32> {
            let pile = marks.pile(&files, &marks.places(&files));
            pile.iter().map(|image| image.size().width).collect()
        };
        assert_eq!(widths(&marks), [11, 14, 10]);
        marks.toggle(&files[4], Image::default());
        assert_eq!(widths(&marks), [11, 10, 13]);
    }

    #[test]
    fn selected_photos_are_sent_once_and_failures_do_not_stop_the_rest() {
        let root = std::env::temp_dir().join(format!("glint 選取-{}", std::process::id()));
        let (source, target) = (root.join("來源"), root.join("選出"));
        std::fs::create_dir_all(&source).unwrap();
        std::fs::create_dir_all(&target).unwrap();
        let files: Vec<_> = ["a.jpg", "gone.jpg", "b.jpg"]
            .iter()
            .map(|name| source.join(name))
            .collect();
        std::fs::write(&files[0], "a").unwrap();
        std::fs::write(&files[2], "b").unwrap();
        // Another photo with the same name, size and time must stay as it is and is no copy.
        std::fs::write(target.join("b.jpg"), "c").unwrap();
        let time = std::fs::metadata(&files[2]).unwrap().modified().unwrap();
        let other = std::fs::File::options()
            .write(true)
            .open(target.join("b.jpg"));
        other.unwrap().set_modified(time).unwrap();
        let mut steps = Vec::new();
        let first = send_all(&files, &target, false, |done| steps.push(done)).unwrap();
        assert_eq!((first.sent, first.present, first.failed), (2, 0, 1));
        assert!(first.gone.is_empty());
        assert_eq!(steps, [0, 1, 2]);
        assert_eq!(std::fs::read(target.join("b.jpg")).unwrap(), b"c");
        assert_eq!(std::fs::read(target.join("b (2).jpg")).unwrap(), b"b");
        let again = send_all(&files, &target, false, |_| {}).unwrap();
        assert_eq!((again.sent, again.present, again.failed), (0, 2, 1));
        assert!(!target.join("b (3).jpg").exists());
        assert!(send_all(&files, &source, true, |_| {}).is_err());
        let moved = send_all(&files, &target, true, |_| {}).unwrap();
        assert_eq!((moved.sent, moved.present, moved.failed), (2, 0, 1));
        assert_eq!(moved.gone, [files[0].clone(), files[2].clone()]);
        assert!(!files[0].exists() && !files[2].exists());
        assert_eq!(std::fs::read(target.join("b (3).jpg")).unwrap(), b"b");
        assert_eq!(std::fs::read(target.join("b.jpg")).unwrap(), b"c");
        std::fs::remove_dir_all(root).unwrap();
    }
}
