//! Photos marked to keep, and copying all of them to a folder at once.
use crate::{
    AppWindow, Event, Events, State, file_actions,
    filing::{self, Filed, Writing},
    mark_store,
    photo_info::display_path,
    report,
};
use slint::{ComponentHandle, Model};
use std::{
    cell::RefCell,
    collections::HashSet,
    ffi::OsString,
    path::{Path, PathBuf},
    rc::Rc,
};

/// The marks of the open folder, by file name. Every change is stored for the next launch.
#[derive(Default)]
pub(crate) struct Marks {
    folder: PathBuf,
    here: HashSet<OsString>,
}

impl Marks {
    pub(crate) fn contains(&self, file: &Path) -> bool {
        file.file_name()
            .is_some_and(|name| self.here.contains(name))
    }

    fn toggle(&mut self, file: &Path) {
        if let Some(name) = file.file_name() {
            let marked = !self.here.remove(name);
            if marked {
                self.here.insert(name.to_owned());
            }
            mark_store::change(&self.folder, vec![(name.to_owned(), marked)]);
        }
    }

    pub(crate) fn rename(&mut self, old: &Path, new: &Path) {
        if let (Some(old), Some(new)) = (old.file_name(), new.file_name()) {
            if self.here.remove(old) {
                self.here.insert(new.to_owned());
                let changes = vec![(old.to_owned(), false), (new.to_owned(), true)];
                mark_store::change(&self.folder, changes);
            }
        }
    }

    fn clear(&mut self) {
        let changes = self.here.drain().map(|name| (name, false)).collect();
        mark_store::change(&self.folder, changes);
    }

    /// Drops the marks of photos that are gone. A folder without any may be on a drive that was
    /// unplugged, and its marks are still wanted when it returns.
    pub(crate) fn keep_only(&mut self, files: &[PathBuf]) {
        if !self.here.is_empty() && !files.is_empty() {
            let names: HashSet<_> = files.iter().filter_map(|file| file.file_name()).collect();
            let gone = self
                .here
                .extract_if(|name| !names.contains(name.as_os_str()));
            let changes = gone.map(|name| (name, false)).collect();
            mark_store::change(&self.folder, changes);
        }
    }

    pub(crate) fn open_folder(&mut self, folder: PathBuf, stored: HashSet<OsString>) {
        self.folder = folder;
        self.here = stored;
    }

    /// Takes the marks along when the open folder gets another name.
    pub(crate) fn folder_renamed(&mut self, folder: PathBuf) {
        let all = |marked| {
            self.here
                .iter()
                .map(|name| (name.clone(), marked))
                .collect()
        };
        mark_store::change(&folder, all(true));
        mark_store::change(&self.folder, all(false));
        self.folder = folder;
    }

    pub(crate) fn among(&self, files: &[PathBuf]) -> Vec<PathBuf> {
        if self.here.is_empty() {
            return Vec::new();
        }
        let marked = files.iter().filter(|file| self.contains(file));
        marked.cloned().collect()
    }
}

/// Brings the window in line with the marks and the photo selected.
pub(crate) fn refresh(ui: &AppWindow, state: &State) {
    let current = state.files.get(state.index);
    ui.set_marked(current.is_some_and(|file| state.marks.contains(file)));
    ui.set_marked_count(state.marks.among(&state.files).len() as i32);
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

fn toggle(ui: &AppWindow, state: &mut State, _: &Events) {
    if let Some(file) = state.files.get(state.index) {
        state.marks.toggle(file);
        refresh(ui, state);
    }
}

fn clear(ui: &AppWindow, state: &mut State, _: &Events) {
    state.marks.clear();
    refresh(ui, state);
}

pub(crate) struct Summary {
    folder: PathBuf,
    copied: usize,
    /// Copied there before and unchanged since.
    present: usize,
    failed: usize,
    first_error: String,
}

impl Summary {
    fn message(&self) -> String {
        let mut parts = Vec::new();
        if self.copied > 0 || self.present + self.failed == 0 {
            parts.push(crate::say!("已複製 {} 張", "Copied {}", self.copied));
        }
        if self.present > 0 {
            parts.push(crate::say!(
                "{} 張已經在那裡",
                "{} already there",
                self.present
            ));
        }
        if self.failed > 0 {
            parts.push(crate::say!(
                "{} 張無法複製（{}）",
                "{} could not be copied ({})",
                self.failed,
                self.first_error
            ));
        }
        crate::say!(
            "{}：{}",
            "{}: {}",
            parts.join(crate::lang::tr("，", ", ")),
            display_path(&self.folder)
        )
    }
}

fn copy_all(
    files: &[PathBuf],
    folder: &Path,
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
        copied: 0,
        present: 0,
        failed: 0,
        first_error: String::new(),
    };
    for (done, file) in files.iter().enumerate() {
        progress(done);
        if file_actions::is_copied(file, folder) {
            summary.present += 1;
            continue;
        }
        match file_actions::copy_to(file, folder) {
            Ok(_) => summary.copied += 1,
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

fn copy_marked(ui: &AppWindow, state: &mut State, tx: &Events) {
    let files = state.marks.among(&state.files);
    if files.is_empty() {
        return;
    }
    let tx = tx.clone();
    ui.set_filing(true);
    std::thread::spawn(move || {
        let result = filing::choose_folder(crate::lang::tr(
            "複製標記的照片到資料夾",
            "Copy marked photos to folder",
        ))
        .map(|folder| {
            let _writing = Writing::begin();
            copy_all(&files, &folder, |done| {
                tx.offer(Event::CopyingMarked(done + 1, files.len()));
            })
        });
        let _ = tx.send(Event::Filed(Filed::CopiedMarked(result)));
    });
}

pub(crate) fn copied(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    result: Option<Result<Summary, String>>,
) {
    match result {
        Some(Ok(summary)) => report(ui, state, summary.message()),
        Some(Err(error)) => report(
            ui,
            state,
            crate::say!("無法複製：{error}", "Unable to copy: {error}"),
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
    ui.on_toggle_mark(connect(toggle));
    ui.on_clear_marks(connect(clear));
    ui.on_copy_marked(connect(copy_marked));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_follow_renames_and_outlast_an_unplugged_drive() {
        let files: Vec<_> = ["x/a.jpg", "x/b.jpg", "x/c.jpg"].map(PathBuf::from).into();
        let mut marks = Marks::default();
        marks.toggle(&files[0]);
        marks.toggle(&files[1]);
        marks.toggle(&files[1]);
        marks.toggle(&files[2]);
        assert_eq!(marks.among(&files), [files[0].clone(), files[2].clone()]);
        marks.rename(&files[0], Path::new("x/b.jpg"));
        marks.rename(Path::new("x/unmarked.jpg"), Path::new("x/a.jpg"));
        assert_eq!(marks.among(&files), files[1..]);
        marks.keep_only(&[]);
        assert_eq!(marks.among(&files), files[1..]);
        marks.keep_only(&files[..2]);
        assert_eq!(marks.among(&files), files[1..2]);
        marks.folder_renamed("y".into());
        assert_eq!(marks.among(&files), files[1..2]);
        marks.open_folder("z".into(), HashSet::from(["a.jpg".into()]));
        assert_eq!(marks.among(&files), files[..1]);
    }

    #[test]
    fn marked_photos_are_copied_once_and_failures_do_not_stop_the_rest() {
        let root = std::env::temp_dir().join(format!("glint 標記-{}", std::process::id()));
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
        let first = copy_all(&files, &target, |done| steps.push(done)).unwrap();
        assert_eq!((first.copied, first.present, first.failed), (2, 0, 1));
        assert_eq!(steps, [0, 1, 2]);
        assert_eq!(std::fs::read(target.join("b.jpg")).unwrap(), b"c");
        assert_eq!(std::fs::read(target.join("b (2).jpg")).unwrap(), b"b");
        let again = copy_all(&files, &target, |_| {}).unwrap();
        assert_eq!((again.copied, again.present, again.failed), (0, 2, 1));
        assert!(!target.join("b (3).jpg").exists());
        assert!(copy_all(&files, &source, |_| {}).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
