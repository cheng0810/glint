//! Notices files appearing, disappearing or being renamed in the open folder.
use crate::photo_loader::lower_thread_priority;
use std::{
    ffi::{OsStr, c_void},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr,
    sync::Arc,
};

const FILE_NOTIFY_CHANGE_FILE_NAME: u32 = 1;
const INFINITE: u32 = u32::MAX;
const WAIT_OBJECT_0: u32 = 0;
/// Lets a batch of files settle into one update.
const SETTLE_MILLISECONDS: u32 = 300;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(
        attributes: *const c_void,
        manual_reset: i32,
        initial: i32,
        name: *const u16,
    ) -> *mut c_void;
    fn SetEvent(event: *mut c_void) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn FindFirstChangeNotificationW(path: *const u16, subtree: i32, filter: u32) -> *mut c_void;
    fn FindNextChangeNotification(handle: *mut c_void) -> i32;
    fn FindCloseChangeNotification(handle: *mut c_void) -> i32;
    fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
    fn WaitForMultipleObjects(
        count: u32,
        handles: *const *mut c_void,
        wait_all: i32,
        milliseconds: u32,
    ) -> u32;
}

struct Stop(*mut c_void);
// SAFETY: Windows event handles may be used from any thread.
unsafe impl Send for Stop {}
unsafe impl Sync for Stop {}
impl Drop for Stop {
    fn drop(&mut self) {
        // SAFETY: only this owner closes the event.
        unsafe { CloseHandle(self.0) };
    }
}

/// Watching ends when this is dropped.
pub struct Watch(Arc<Stop>);

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the event outlives this call through the `Arc`.
        unsafe { SetEvent(self.0.0) };
    }
}

fn watch(folder: &Path, stop: &Stop, mut changed: impl FnMut() -> bool) {
    let path: Vec<u16> = OsStr::new(folder).encode_wide().chain([0]).collect();
    // SAFETY: `path` ends with a null.
    let change =
        unsafe { FindFirstChangeNotificationW(path.as_ptr(), 0, FILE_NOTIFY_CHANGE_FILE_NAME) };
    // Some network folders cannot be watched, and then stay as they were opened.
    if change.is_null() || change as isize == -1 {
        return;
    }
    let handles = [stop.0, change];
    // Files may have arrived between reading the folder and watching it.
    if !changed() {
        // SAFETY: opened above.
        unsafe { FindCloseChangeNotification(change) };
        return;
    }
    loop {
        // SAFETY: both handles stay open until after the loop.
        unsafe {
            if WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) != WAIT_OBJECT_0 + 1 {
                break;
            }
            if WaitForSingleObject(stop.0, SETTLE_MILLISECONDS) == WAIT_OBJECT_0 {
                break;
            }
            // Asked before reading the folder, so that later changes are not missed.
            if FindNextChangeNotification(change) == 0 {
                break;
            }
        }
        if !changed() {
            break;
        }
    }
    // SAFETY: opened above.
    unsafe { FindCloseChangeNotification(change) };
}

impl Watch {
    /// `changed` runs on the watching thread, and ends the watch by returning false.
    pub fn start(folder: PathBuf, changed: impl FnMut() -> bool + Send + 'static) -> Option<Self> {
        // SAFETY: an unnamed manual-reset event with default attributes.
        let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if event.is_null() {
            return None;
        }
        let stop = Arc::new(Stop(event));
        let thread_stop = stop.clone();
        std::thread::spawn(move || {
            lower_thread_priority();
            watch(&folder, &thread_stop, changed);
        });
        Some(Self(stop))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn a_new_file_is_noticed_and_dropping_the_watch_ends_it() {
        let folder = std::env::current_dir()
            .unwrap()
            .join("test-output")
            .join(format!("watch-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (tx, rx) = mpsc::channel();
        let watch = Watch::start(folder.clone(), move || tx.send(()).is_ok()).unwrap();
        // The first call covers the time before watching began.
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        // The thread needs a moment to begin watching.
        let mut noticed = false;
        for attempt in 0..20 {
            std::fs::write(folder.join(format!("{attempt}.txt")), "x").unwrap();
            if rx.recv_timeout(Duration::from_millis(500)).is_ok() {
                noticed = true;
                break;
            }
        }
        drop(watch);
        while rx.recv_timeout(Duration::from_millis(700)).is_ok() {}
        std::fs::write(folder.join("after.txt"), "x").unwrap();
        let after = rx.recv_timeout(Duration::from_millis(700));
        let _ = std::fs::remove_dir_all(&folder);
        assert!(noticed);
        assert!(after.is_err());
    }
}
