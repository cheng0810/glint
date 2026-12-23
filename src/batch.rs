//! Smaller, full-size or adjusted JPEG copies of many photos at once.
use crate::{
    AppWindow, Event, Events, State, decode,
    editing::{self, Adjustment},
    exif_copy, file_actions,
    filing::{self, Filed, Writing},
    photo_info::display_path,
    photo_loader::lower_thread_priority,
    report, share,
};
use std::{
    cell::RefCell,
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

/// More would need too much memory for large photos, and slow down browsing meanwhile.
const MOST_WORKERS: usize = 2;

/// Ends the batch that is running. Only one runs at a time.
static STOP: AtomicBool = AtomicBool::new(false);

pub(crate) fn stop() {
    STOP.store(true, Ordering::Relaxed);
}

/// A photo, and the clockwise quarter turns it is shown with.
type Item = (PathBuf, i32);

#[derive(Clone, Copy)]
struct Options {
    longest: u32,
    without_location: bool,
    adjustment: Option<Adjustment>,
}

#[derive(Default)]
pub(crate) struct Summary {
    folder: PathBuf,
    saved: usize,
    without_exif: usize,
    failed: usize,
    first_error: String,
    stopped: bool,
}

impl Summary {
    fn message(&self) -> String {
        let mut parts = Vec::new();
        if self.stopped {
            parts.push(crate::lang::tr("已取消", "Canceled").to_string());
        }
        parts.push(crate::say!("已輸出 {} 張", "Saved {}", self.saved));
        if self.without_exif > 0 {
            parts.push(crate::say!(
                "{} 張無法保留 EXIF",
                "{} without their EXIF",
                self.without_exif
            ));
        }
        if self.failed > 0 {
            parts.push(crate::say!(
                "{} 張無法輸出（{}）",
                "{} could not be saved ({})",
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

/// Fails when the file exists, and leaves nothing behind when it cannot be completed.
fn write_new(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create_new(target)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if written.is_err() {
        let _ = fs::remove_file(target);
    }
    written
}

/// Returns whether the EXIF was kept, or nothing once `stop` is set.
fn save(
    (path, turns): &Item,
    folder: &Path,
    options: Options,
    stop: &AtomicBool,
    turn: &Mutex<()>,
) -> Option<Result<bool, String>> {
    let image = match decode::decode_whole(path, stop, turn)? {
        Ok(image) => image,
        Err(error) => return Some(Err(error)),
    };
    let upright = match &options.adjustment {
        Some(adjustment) => {
            let mut image = image.into_rgba8();
            editing::adjust(&mut image, adjustment);
            share::upright(&image, *turns)
        }
        None => share::flat(image, *turns),
    };
    let small = share::fit(upright, options.longest);
    // An adjusted copy is a photo to keep, like one saved from the editor.
    let quality = match options.adjustment {
        Some(_) => editing::JPEG_QUALITY,
        None => share::QUALITY,
    };
    let exif = if options.without_location {
        exif_copy::read_without_location(path)
    } else {
        exif_copy::read(path)
    };
    let block = exif.as_ref().ok().and_then(Option::as_deref);
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    Some(
        editing::jpeg(&small, quality, block).and_then(|(bytes, fits)| {
            file_actions::with_free_name(&path.with_extension("jpg"), folder, |_, target| {
                write_new(target, &bytes)
            })?;
            Ok(fits && exif.is_ok())
        }),
    )
}

fn save_all(
    items: &[Item],
    folder: &Path,
    options: Options,
    workers: usize,
    stop: &AtomicBool,
    progress: impl Fn(usize) + Sync,
) -> Result<Summary, String> {
    let resolve = |folder: &Path| folder.canonicalize().map_err(|e| e.to_string());
    if let Some(source) = items.first().and_then(|(path, _)| path.parent()) {
        // The copies would mix with the photos, and be exported again the next time.
        if resolve(source)? == resolve(folder)? {
            return Err(crate::lang::tr("請選擇另一個資料夾", "Choose a different folder").into());
        }
    }
    let summary = Mutex::new(Summary {
        folder: folder.to_path_buf(),
        ..Summary::default()
    });
    let (next, done, turn) = (AtomicUsize::new(0), AtomicUsize::new(0), Mutex::new(()));
    progress(0);
    std::thread::scope(|scope| {
        for _ in 0..workers.min(items.len()) {
            scope.spawn(|| {
                lower_thread_priority();
                while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let saved = if stop.load(Ordering::Relaxed) {
                        None
                    } else {
                        save(item, folder, options, stop, &turn)
                    };
                    let mut summary = summary.lock().unwrap();
                    match saved {
                        None => {
                            summary.stopped = true;
                            return;
                        }
                        Some(Ok(exif_kept)) => {
                            summary.saved += 1;
                            summary.without_exif += usize::from(!exif_kept);
                        }
                        Some(Err(error)) => {
                            if summary.failed == 0 {
                                summary.first_error = error;
                            }
                            summary.failed += 1;
                        }
                    }
                    // Reported under the lock, so the count never goes back.
                    progress(done.fetch_add(1, Ordering::Relaxed) + 1);
                }
            });
        }
    });
    Ok(summary.into_inner().unwrap())
}

/// Asks for a folder, then writes the copies off the UI thread.
pub(crate) fn start(
    ui: &AppWindow,
    state: &State,
    tx: &Events,
    files: Vec<PathBuf>,
    longest: u32,
    without_location: bool,
    adjustment: Option<Adjustment>,
) {
    let items: Vec<Item> = files
        .into_iter()
        .map(|file| {
            let turns = file.file_name().and_then(|name| state.turns.get(name));
            let turns = turns.copied().unwrap_or(0);
            (file, turns)
        })
        .collect();
    if items.is_empty() {
        return;
    }
    let options = Options {
        longest,
        without_location,
        adjustment,
    };
    let tx = tx.clone();
    STOP.store(false, Ordering::Relaxed);
    ui.set_batch_note("".into());
    ui.set_filing(true);
    std::thread::spawn(move || {
        let title = crate::lang::tr("輸出到資料夾", "Save copies to folder");
        let result = filing::choose_folder(title).map(|folder| {
            let _writing = Writing::begin();
            let threads = std::thread::available_parallelism().map_or(1, |count| count.get());
            let workers = (threads / 4).clamp(1, MOST_WORKERS);
            save_all(&items, &folder, options, workers, &STOP, |done| {
                tx.offer(Event::Exporting(done, items.len()));
            })
        });
        let _ = tx.send(Event::Filed(Filed::Exported(result)));
    });
}

pub(crate) fn finished(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    result: Option<Result<Summary, String>>,
) {
    ui.set_export_total(0);
    match result {
        Some(Ok(summary)) => report(ui, state, summary.message()),
        Some(Err(error)) => report(
            ui,
            state,
            crate::say!("無法輸出：{error}", "Unable to save: {error}"),
        ),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    struct Folders(PathBuf);

    impl Folders {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("glint 批次 {name}-{}", std::process::id()));
            fs::create_dir_all(root.join("來源")).unwrap();
            fs::create_dir_all(root.join("輸出")).unwrap();
            Self(root)
        }

        fn source(&self, name: &str) -> PathBuf {
            self.0.join("來源").join(name)
        }

        fn output(&self) -> PathBuf {
            self.0.join("輸出")
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(self.output())
                .unwrap()
                .map(|file| file.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Folders {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const SMALL: Options = Options {
        longest: 60,
        without_location: true,
        adjustment: None,
    };

    #[test]
    fn photos_are_shrunk_as_shown_and_nothing_is_replaced() {
        let folders = Folders::new("輸出");
        let names = ["a.jpg", "a.png", "b.png", "broken.jpg"];
        let items: Vec<Item> = names
            .iter()
            .map(|name| (folders.source(name), i32::from(*name == "b.png")))
            .collect();
        for (path, _) in &items[..3] {
            RgbImage::from_pixel(120, 80, Rgb([200, 30, 30]))
                .save(path)
                .unwrap();
        }
        fs::write(&items[3].0, b"not a photo").unwrap();
        fs::write(folders.output().join("b.jpg"), b"taken").unwrap();
        let steps = Mutex::new(Vec::new());
        let running = AtomicBool::new(false);
        let summary = save_all(&items, &folders.output(), SMALL, 2, &running, |done| {
            steps.lock().unwrap().push(done);
        })
        .unwrap();
        assert_eq!(
            (summary.saved, summary.failed, summary.stopped),
            (3, 1, false)
        );
        assert_eq!(steps.into_inner().unwrap(), [0, 1, 2, 3, 4]);
        assert_eq!(
            folders.names(),
            ["a (2).jpg", "a.jpg", "b (2).jpg", "b.jpg"]
        );
        assert_eq!(fs::read(folders.output().join("b.jpg")).unwrap(), b"taken");
        let size = |name: &str| image::image_dimensions(folders.output().join(name)).unwrap();
        assert_eq!((size("a.jpg"), size("b (2).jpg")), ((60, 40), (40, 60)));
        let source = folders.source("");
        assert!(save_all(&items, &source, SMALL, 2, &running, |_| {}).is_err());
        assert_eq!(fs::read_dir(source).unwrap().count(), 4);
    }

    #[test]
    fn adjustments_reach_every_copy_and_no_original() {
        let folders = Folders::new("調整");
        let items: Vec<Item> = ["a.png", "b.png"]
            .map(|name| (folders.source(name), 0))
            .into();
        for (path, _) in &items {
            RgbImage::from_pixel(60, 40, Rgb([100, 100, 100]))
                .save(path)
                .unwrap();
        }
        let options = Options {
            longest: 0,
            without_location: false,
            adjustment: Some(Adjustment {
                brightness: 20,
                ..Default::default()
            }),
        };
        let running = AtomicBool::new(false);
        save_all(&items, &folders.output(), options, 2, &running, |_| {}).unwrap();
        let shade = |path: PathBuf| image::open(path).unwrap().into_rgb8().get_pixel(30, 20)[0];
        for name in ["a", "b"] {
            let copy = shade(folders.output().join(format!("{name}.jpg")));
            assert!(copy.abs_diff(151) < 3, "{copy}");
            assert_eq!(shade(folders.source(&format!("{name}.png"))), 100);
        }
    }

    #[test]
    fn a_stopped_batch_keeps_what_is_complete() {
        let folders = Folders::new("取消");
        let items: Vec<Item> = (0..6)
            .map(|number| (folders.source(&format!("{number}.png")), 0))
            .collect();
        for (path, _) in &items {
            RgbImage::new(90, 60).save(path).unwrap();
        }
        let stop = AtomicBool::new(false);
        let summary = save_all(&items, &folders.output(), SMALL, 1, &stop, |done| {
            stop.store(done == 2, Ordering::Relaxed);
        })
        .unwrap();
        assert_eq!(
            (summary.saved, summary.failed, summary.stopped),
            (2, 0, true)
        );
        assert_eq!(folders.names(), ["0.jpg", "1.jpg"]);
    }

    #[test]
    fn a_failed_write_reports_a_taken_name() {
        let folders = Folders::new("同名");
        let target = folders.output().join("a.jpg");
        write_new(&target, b"first").unwrap();
        let error = write_new(&target, b"second").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(target).unwrap(), b"first");
    }
}
