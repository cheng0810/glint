//! Notices files appearing, disappearing or being renamed in the open folder, and the folder
//! itself being renamed, moved away or deleted. Nothing is held open, so a drive can be ejected.
use crate::photo_loader::lower_thread_priority;
use rustix::{
    event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll},
    fd::OwnedFd,
    fs::inotify::{self, CreateFlags, ReadFlags, Reader, WatchFlags},
    io::Errno,
};
use std::{
    ffi::{OsStr, OsString},
    mem::MaybeUninit,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Lets a batch of files settle into one update.
const SETTLE: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 300_000_000,
};

/// How often a folder is looked at that the system does not watch.
const PAUSE: Timespec = Timespec {
    tv_sec: 2,
    tv_nsec: 0,
};

/// Watching ends when this is dropped.
pub struct Watch(Arc<OwnedFd>);

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = rustix::io::write(&*self.0, &1u64.to_ne_bytes());
    }
}

/// Waits for `wanted`, and returns whether it is ready, or nothing once watching ends.
fn wait(stop: &OwnedFd, wanted: Option<&OwnedFd>, limit: Option<&Timespec>) -> Option<bool> {
    let mut ready = vec![PollFd::new(stop, PollFlags::IN)];
    ready.extend(wanted.map(|wanted| PollFd::new(wanted, PollFlags::IN)));
    loop {
        match poll(&mut ready, limit) {
            Err(Errno::INTR) => {}
            Err(_) => return None,
            Ok(_) if !ready[0].revents().is_empty() => return None,
            Ok(_) => return Some(ready.get(1).is_some_and(|fd| !fd.revents().is_empty())),
        }
    }
}

/// What a batch of events says about the folder.
#[derive(Default)]
struct Changes {
    files: bool,
    /// The folder was deleted or its drive ejected, by its own account.
    ended: bool,
    /// The name the folder has now, unless it is the old one.
    renamed: Option<OsString>,
    /// Something else has the name now, or the folder came back.
    replaced: bool,
    /// Set while the folder has left its place and not appeared under another name.
    left: Option<u32>,
    deleted: bool,
}

impl Changes {
    fn in_folder(&mut self, events: ReadFlags) {
        if events.intersects(ReadFlags::UNMOUNT | ReadFlags::DELETE_SELF | ReadFlags::IGNORED) {
            self.ended = true;
        } else if !events.intersects(ReadFlags::ISDIR | ReadFlags::MOVE_SELF) {
            self.files = true;
        }
    }

    /// Follows the folder by its name, as the folder around it reports it.
    fn around(&mut self, name: &OsStr, events: ReadFlags, cookie: u32, start: Option<&OsStr>) {
        let same = Some(name) == self.renamed.as_deref().or(start);
        if events.intersects(ReadFlags::MOVED_TO | ReadFlags::CREATE) {
            if self.left == Some(cookie) {
                self.left = None;
                self.renamed = Some(name.to_owned());
            } else if same {
                (self.left, self.deleted, self.replaced) = (None, false, true);
            }
        } else if same && self.left.is_none() {
            if events.contains(ReadFlags::MOVED_FROM) {
                self.left = Some(cookie);
            } else if events.contains(ReadFlags::DELETE) {
                self.deleted = true;
            }
        }
    }
}

/// Looks at `folder` now and then, until it is gone or watching ends. A renamed one is gone.
fn look(folder: &Path, stop: &OwnedFd, changed: &mut impl FnMut(Option<&Path>) -> bool) {
    let modified = || {
        let folder = std::fs::metadata(folder).ok().filter(|now| now.is_dir());
        folder.and_then(|folder| folder.modified().ok())
    };
    let mut seen = modified();
    while seen.is_some() && changed(Some(folder)) {
        while modified() == seen {
            if wait(stop, None, Some(&PAUSE)).is_none() {
                return;
            }
        }
        seen = modified();
    }
    if seen.is_none() {
        changed(None);
    }
}

/// Watches `folder` until it is renamed or replaced, and returns where it is then, or until it is gone or
/// watching ends.
fn session(
    events: &OwnedFd,
    folder: &Path,
    stop: &OwnedFd,
    changed: &mut impl FnMut(Option<&Path>) -> bool,
) -> Option<PathBuf> {
    let names = WatchFlags::CREATE | WatchFlags::DELETE | WatchFlags::MOVE | WatchFlags::ONLYDIR;
    let own = names | WatchFlags::DELETE_SELF | WatchFlags::MOVE_SELF;
    let inside = match inotify::add_watch(events, folder, own) {
        Ok(inside) => inside,
        // Renamed again, for example.
        Err(Errno::NOENT | Errno::NOTDIR) => {
            changed(None);
            return None;
        }
        Err(_) => {
            look(folder, stop, changed);
            return None;
        }
    };
    // Renaming, moving or deleting the folder changes the names in the folder around it.
    // They are the same folder if this one is a link to it.
    let around = folder
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .and_then(|parent| inotify::add_watch(events, parent, names | WatchFlags::MASK_ADD).ok());
    // Files may have arrived between reading the folder and watching it.
    if !changed(Some(folder)) {
        return None;
    }
    let mut buffer = [MaybeUninit::uninit(); 4096];
    loop {
        wait(stop, Some(events), None)?;
        wait(stop, None, Some(&SETTLE))?;
        let mut changes = Changes::default();
        let mut reader = Reader::new(events, &mut buffer);
        loop {
            let event = match reader.next() {
                Ok(event) => event,
                Err(Errno::INTR) => continue,
                Err(Errno::AGAIN) => break,
                Err(_) => return None,
            };
            if event.events().contains(ReadFlags::QUEUE_OVERFLOW) {
                changes.files = true;
            } else if event.wd() == inside {
                changes.in_folder(event.events());
            } else if let (true, Some(name)) = (Some(event.wd()) == around, event.file_name()) {
                let name = OsStr::from_bytes(name.to_bytes());
                changes.around(name, event.events(), event.cookie(), folder.file_name());
            }
        }
        // Moved anywhere else, the trash included, it left the album.
        if changes.left.is_some() || changes.deleted {
            changed(None);
            return None;
        }
        if changes.renamed.is_some() || changes.replaced {
            // What they still report is of no use to the next session.
            for watch in around.into_iter().chain([inside]) {
                let _ = inotify::remove_watch(events, watch);
            }
            let name = changes.renamed.as_deref().or(folder.file_name())?;
            return Some(folder.with_file_name(name));
        }
        // What a link leads to can go without a word from the folder around the link.
        if changes.ended || !folder.is_dir() {
            changed(None);
            return None;
        }
        if changes.files && !changed(Some(folder)) {
            return None;
        }
    }
}

impl Watch {
    /// `changed` runs on the watching thread with where the folder is now, or with nothing
    /// once it is gone. It ends the watch by returning false.
    pub fn start(
        mut folder: PathBuf,
        mut changed: impl FnMut(Option<&Path>) -> bool + Send + 'static,
    ) -> Option<Self> {
        let stop = Arc::new(eventfd(0, EventfdFlags::CLOEXEC).ok()?);
        let thread_stop = stop.clone();
        std::thread::spawn(move || {
            lower_thread_priority();
            // All programs of a user share a small number of these, 128 on Ubuntu.
            let Ok(events) = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC) else {
                return look(&folder, &thread_stop, &mut changed);
            };
            while let Some(now) = session(&events, &folder, &thread_stop, &mut changed) {
                folder = now;
            }
        });
        Some(Self(stop))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::mpsc, time::Duration};

    const QUIET: Duration = Duration::from_millis(700);

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::current_dir()
            .unwrap()
            .join("test-output")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    type Seen = mpsc::Receiver<Option<PathBuf>>;

    fn start(folder: &Path) -> (Watch, Seen) {
        let free = inotify::init(CreateFlags::CLOEXEC);
        assert!(free.is_ok(), "other programs use every inotify instance");
        let (tx, rx) = mpsc::channel();
        let watch = Watch::start(folder.to_path_buf(), move |now| {
            tx.send(now.map(Path::to_path_buf)).is_ok()
        })
        .unwrap();
        // The first call covers the time before watching began.
        assert_eq!(next(&rx), Some(folder.to_path_buf()));
        (watch, rx)
    }

    fn next(rx: &Seen) -> Option<PathBuf> {
        rx.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    #[test]
    fn files_are_noticed_together_and_dropping_the_watch_ends_it() {
        let folder = folder("watch");
        let (watch, rx) = start(&folder);
        for file in ["a", "b", "c"] {
            fs::write(folder.join(file), "x").unwrap();
        }
        assert_eq!(next(&rx), Some(folder.clone()));
        assert!(rx.recv_timeout(QUIET).is_err());
        fs::rename(folder.join("a"), folder.join("d")).unwrap();
        assert_eq!(next(&rx), Some(folder.clone()));
        fs::remove_file(folder.join("d")).unwrap();
        assert_eq!(next(&rx), Some(folder.clone()));
        // Neither a folder in it nor what is next to it changes the album.
        fs::create_dir(folder.join("inner")).unwrap();
        fs::write(folder.with_extension("next"), "x").unwrap();
        fs::remove_file(folder.with_extension("next")).unwrap();
        assert!(rx.recv_timeout(QUIET).is_err());
        drop(watch);
        fs::write(folder.join("after"), "x").unwrap();
        let after = rx.recv_timeout(QUIET);
        let _ = fs::remove_dir_all(&folder);
        assert!(after.is_err());
    }

    #[test]
    fn a_folder_the_system_does_not_watch_is_looked_at() {
        let folder = folder("look");
        let stop = Arc::new(eventfd(0, EventfdFlags::CLOEXEC).unwrap());
        let (tx, rx) = mpsc::channel();
        let looking = {
            let (folder, stop) = (folder.clone(), stop.clone());
            std::thread::spawn(move || {
                look(&folder, &stop, &mut |now| {
                    tx.send(now.map(Path::to_path_buf)).is_ok()
                });
            })
        };
        assert_eq!(next(&rx), Some(folder.clone()));
        fs::write(folder.join("new"), "x").unwrap();
        assert_eq!(next(&rx), Some(folder.clone()));
        fs::remove_dir_all(&folder).unwrap();
        // Deleting takes two steps, and the first may be seen by itself.
        let last = next(&rx).and_then(|_| next(&rx));
        assert_eq!(last, None);
        looking.join().unwrap();
    }

    #[test]
    fn a_renamed_folder_is_followed_and_one_moved_away_is_gone() {
        let base = folder("move");
        let (first, second, third) = (base.join("a"), base.join("b"), base.join("c"));
        let elsewhere = base.join("elsewhere");
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&elsewhere).unwrap();
        let (_watch, rx) = start(&first);
        fs::rename(&first, &second).unwrap();
        assert_eq!(next(&rx), Some(second.clone()));
        // Twice within one update.
        fs::rename(&second, &first).unwrap();
        fs::rename(&first, &third).unwrap();
        assert_eq!(next(&rx), Some(third.clone()));
        fs::write(third.join("new"), "x").unwrap();
        assert_eq!(next(&rx), Some(third.clone()));
        fs::rename(&third, elsewhere.join("c")).unwrap();
        assert_eq!(next(&rx), None);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_folder_that_comes_back_or_is_replaced_is_watched_again() {
        let base = folder("back");
        let (first, away, link) = (base.join("a"), base.join("away/a"), base.join("link"));
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(away.parent().unwrap()).unwrap();
        let (_watch, rx) = start(&first);
        fs::rename(&first, &away).unwrap();
        fs::rename(&away, &first).unwrap();
        assert_eq!(next(&rx), Some(first.clone()));
        fs::write(first.join("new"), "x").unwrap();
        assert_eq!(next(&rx), Some(first.clone()));
        // A link that leads elsewhere now.
        std::os::unix::fs::symlink(&first, &link).unwrap();
        let (_linked, rx) = start(&link);
        std::os::unix::fs::symlink(away.parent().unwrap(), base.join("other")).unwrap();
        fs::rename(base.join("other"), &link).unwrap();
        assert_eq!(next(&rx), Some(link.clone()));
        fs::write(base.join("away/new"), "x").unwrap();
        assert_eq!(next(&rx), Some(link.clone()));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_link_to_the_folder_around_it_is_watched() {
        let base = folder("self");
        let link = base.join("link");
        std::os::unix::fs::symlink(&base, &link).unwrap();
        let (_watch, rx) = start(&link);
        fs::write(base.join("new"), "x").unwrap();
        assert_eq!(next(&rx), Some(link));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_deleted_folder_is_gone_also_behind_a_link() {
        let base = folder("delete");
        let (real, link) = (base.join("real"), base.join("links/link"));
        fs::create_dir_all(&real).unwrap();
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let (_watch, rx) = start(&real);
        let (_linked, behind_link) = start(&link);
        fs::remove_dir(&real).unwrap();
        assert_eq!(next(&rx), None);
        assert_eq!(next(&behind_link), None);
        let _ = fs::remove_dir_all(&base);
    }
}
