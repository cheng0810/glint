//! Notices files appearing, disappearing or being renamed in the open folder, and the folder
//! itself being renamed, moved away or deleted. Lets go of the folder when its drive is ejected.
use crate::photo_loader::lower_thread_priority;
use std::{
    cell::{Cell, RefCell},
    ffi::{OsStr, OsString, c_void},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr,
    sync::Arc,
};

pub(crate) type Handle = *mut c_void;

const FILE_NOTIFY_CHANGE_FILE_NAME: u32 = 1;
const FILE_NOTIFY_CHANGE_DIR_NAME: u32 = 2;
const FILE_LIST_DIRECTORY: u32 = 1;
const FILE_SHARE_ALL: u32 = 7;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const INFINITE: u32 = u32::MAX;
const WAIT_OBJECT_0: u32 = 0;
const QS_ALLINPUT: u32 = 0x04FF;
pub(crate) const PM_REMOVE: u32 = 1;
const HWND_MESSAGE: isize = -3;
const WM_DEVICECHANGE: u32 = 0x0219;
const DBT_DEVICEQUERYREMOVE: usize = 0x8001;
const DBT_DEVICEQUERYREMOVEFAILED: usize = 0x8002;
const DBT_DEVICEREMOVEPENDING: usize = 0x8003;
const DBT_DEVICEREMOVECOMPLETE: usize = 0x8004;
const DBT_DEVTYP_HANDLE: u32 = 6;
const CLASS: &str = "GlintFolderWatch";
/// Lets a batch of files settle into one update.
const SETTLE_MILLISECONDS: u32 = 300;

#[repr(C)]
pub(crate) struct WindowClass {
    pub(crate) style: u32,
    pub(crate) procedure: unsafe extern "system" fn(Handle, u32, usize, isize) -> isize,
    pub(crate) class_extra: i32,
    pub(crate) window_extra: i32,
    pub(crate) instance: Handle,
    pub(crate) icon: Handle,
    pub(crate) cursor: Handle,
    pub(crate) background: Handle,
    pub(crate) menu: *const u16,
    pub(crate) name: *const u16,
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct Message {
    pub(crate) window: usize,
    pub(crate) message: u32,
    pub(crate) wparam: usize,
    pub(crate) lparam: isize,
    pub(crate) time: u32,
    pub(crate) x: i32,
    pub(crate) y: i32,
    /// Room for the padding at the end of `MSG`.
    pub(crate) padding: u32,
}

/// `DEV_BROADCAST_HANDLE`, which begins with the header every device event carries.
#[repr(C)]
struct DeviceHandle {
    size: u32,
    kind: u32,
    reserved: u32,
    handle: Handle,
    notification: Handle,
    event: [u32; 4],
    name_offset: i32,
    data: [u8; 1],
}

impl DeviceHandle {
    fn new(handle: Handle) -> Self {
        Self {
            size: size_of::<Self>() as u32,
            kind: DBT_DEVTYP_HANDLE,
            reserved: 0,
            handle,
            notification: ptr::null_mut(),
            event: [0; 4],
            name_offset: 0,
            data: [0],
        }
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(
        attributes: *const c_void,
        manual_reset: i32,
        initial: i32,
        name: *const u16,
    ) -> Handle;
    fn SetEvent(event: Handle) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
    fn CreateFileW(
        path: *const u16,
        access: u32,
        share: u32,
        security: *const c_void,
        disposition: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
    fn GetFinalPathNameByHandleW(handle: Handle, path: *mut u16, length: u32, flags: u32) -> u32;
    pub(crate) fn GetModuleHandleW(name: *const u16) -> Handle;
    fn FindFirstChangeNotificationW(path: *const u16, subtree: i32, filter: u32) -> Handle;
    fn FindNextChangeNotification(handle: Handle) -> i32;
    fn FindCloseChangeNotification(handle: Handle) -> i32;
    fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub(crate) fn RegisterClassW(class: *const WindowClass) -> u16;
    pub(crate) fn CreateWindowExW(
        extended: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        parameter: *const c_void,
    ) -> Handle;
    pub(crate) fn DestroyWindow(window: Handle) -> i32;
    pub(crate) fn DefWindowProcW(
        window: Handle,
        message: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize;
    pub(crate) fn PeekMessageW(
        message: *mut Message,
        window: Handle,
        first: u32,
        last: u32,
        remove: u32,
    ) -> i32;
    pub(crate) fn DispatchMessageW(message: *const Message) -> isize;
    fn MsgWaitForMultipleObjects(
        count: u32,
        handles: *const Handle,
        wait_all: i32,
        milliseconds: u32,
        wake: u32,
    ) -> u32;
    fn RegisterDeviceNotificationW(recipient: Handle, filter: *const c_void, flags: u32) -> Handle;
    fn UnregisterDeviceNotification(notification: Handle) -> i32;
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

fn valid(handle: Handle) -> Option<Handle> {
    (!handle.is_null() && handle as isize != -1).then_some(handle)
}

struct Stop(Handle);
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

/// Everything held open on the folder's drive.
struct Open {
    directory: Handle,
    files: Handle,
    parent: Option<Handle>,
}

impl Open {
    fn new(folder: &Path) -> Option<Self> {
        let path = wide(folder.as_os_str());
        // SAFETY: `path` ends with a null; a directory needs the backup flag to be opened.
        let directory = valid(unsafe {
            CreateFileW(
                path.as_ptr(),
                FILE_LIST_DIRECTORY,
                FILE_SHARE_ALL,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                ptr::null_mut(),
            )
        })?;
        // SAFETY: as above.
        let files =
            unsafe { FindFirstChangeNotificationW(path.as_ptr(), 0, FILE_NOTIFY_CHANGE_FILE_NAME) };
        let Some(files) = valid(files) else {
            // SAFETY: opened above.
            unsafe { CloseHandle(directory) };
            return None;
        };
        // Renaming, moving or deleting the folder changes the names in the folder around it.
        let parent = folder
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .and_then(|parent| {
                let parent = wide(parent.as_os_str());
                // SAFETY: as above.
                valid(unsafe {
                    FindFirstChangeNotificationW(parent.as_ptr(), 0, FILE_NOTIFY_CHANGE_DIR_NAME)
                })
            });
        Some(Self {
            directory,
            files,
            parent,
        })
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: each handle was opened by `Open::new` and is closed only here.
        unsafe {
            FindCloseChangeNotification(self.files);
            if let Some(parent) = self.parent {
                FindCloseChangeNotification(parent);
            }
            CloseHandle(self.directory);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Drive {
    Present,
    /// Windows asked to eject it, and everything on it was let go.
    Released,
    /// The drive stays after all.
    Restored,
    Removed,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static DRIVE: Cell<Drive> = const { Cell::new(Drive::Present) };
}

unsafe extern "system" fn window_procedure(
    window: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == WM_DEVICECHANGE && lparam != 0 {
        // SAFETY: these events carry a device header, and the kind is read from that header only.
        let kind = unsafe { (*(lparam as *const DeviceHandle)).kind };
        let drive = match wparam {
            DBT_DEVICEQUERYREMOVE | DBT_DEVICEREMOVEPENDING => Some(Drive::Released),
            DBT_DEVICEQUERYREMOVEFAILED => Some(Drive::Restored),
            DBT_DEVICEREMOVECOMPLETE => Some(Drive::Removed),
            _ => None,
        };
        if let (DBT_DEVTYP_HANDLE, Some(drive)) = (kind, drive) {
            // Windows ejects the drive only if every handle on it is closed when this returns.
            if drive != Drive::Restored {
                OPEN.take();
            }
            DRIVE.set(drive);
            return 1;
        }
    }
    // SAFETY: passes the message on unchanged.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Receives the drive's events on the watching thread.
struct Window(Handle);

impl Window {
    fn new(folder: &Path) -> Option<Self> {
        let class = wide(OsStr::new(CLASS));
        // Named after the folder, so tests can find it.
        let name = wide(folder.as_os_str());
        // SAFETY: the strings end with a null and outlive the calls. A second watch finds the
        // class already registered, which is fine.
        unsafe {
            let instance = GetModuleHandleW(ptr::null());
            RegisterClassW(&WindowClass {
                style: 0,
                procedure: window_procedure,
                class_extra: 0,
                window_extra: 0,
                instance,
                icon: ptr::null_mut(),
                cursor: ptr::null_mut(),
                background: ptr::null_mut(),
                menu: ptr::null(),
                name: class.as_ptr(),
            });
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE as Handle,
                ptr::null_mut(),
                instance,
                ptr::null(),
            );
            (!window.is_null()).then_some(Self(window))
        }
    }

    fn listen(&self, directory: Handle) -> Option<Listening> {
        let filter = DeviceHandle::new(directory);
        // SAFETY: `filter` is a complete DEV_BROADCAST_HANDLE; 0 names a window recipient.
        let notification =
            unsafe { RegisterDeviceNotificationW(self.0, (&raw const filter).cast(), 0) };
        (!notification.is_null()).then_some(Listening(notification))
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: created by this thread, which is the one dropping it.
        unsafe { DestroyWindow(self.0) };
    }
}

/// Removal events arrive for the drive until this is dropped, also after its handle closed.
struct Listening(Handle);

impl Drop for Listening {
    fn drop(&mut self) {
        // SAFETY: registered by `Window::listen`.
        unsafe { UnregisterDeviceNotification(self.0) };
    }
}

/// Closes what is still open when a session ends.
struct Release;

impl Drop for Release {
    fn drop(&mut self) {
        OPEN.take();
    }
}

fn pump() {
    let mut message = Message::default();
    // SAFETY: `message` is valid for each call; dispatching runs `window_procedure`.
    unsafe {
        while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            DispatchMessageW(&message);
        }
    }
}

/// Where the folder is now, as Windows spells it, which may differ from how it was opened.
fn final_path(directory: Handle) -> Option<PathBuf> {
    let mut path = vec![0u16; 512];
    loop {
        // SAFETY: `path` has the length passed.
        let length = unsafe {
            GetFinalPathNameByHandleW(directory, path.as_mut_ptr(), path.len() as u32, 0)
        } as usize;
        if length == 0 {
            return None;
        }
        if length < path.len() {
            return Some(OsString::from_wide(&path[..length]).into());
        }
        path.resize(length + 1, 0);
    }
}

enum Next {
    Stop,
    Watch(PathBuf),
}

/// Ends the watch with the folder gone.
fn gone(changed: &mut impl FnMut(Option<&Path>) -> bool) -> Next {
    changed(None);
    Next::Stop
}

/// Waits for the ejection to finish or be cancelled. Nothing is open meanwhile.
fn released(folder: &Path, stop: &Stop, changed: &mut impl FnMut(Option<&Path>) -> bool) -> Next {
    loop {
        match DRIVE.get() {
            Drive::Removed => return gone(changed),
            Drive::Restored => return Next::Watch(folder.to_path_buf()),
            Drive::Present | Drive::Released => {}
        }
        // SAFETY: the stop event stays open for the watch.
        let signaled = unsafe { MsgWaitForMultipleObjects(1, &stop.0, 0, INFINITE, QS_ALLINPUT) };
        if signaled != WAIT_OBJECT_0 + 1 {
            return Next::Stop;
        }
        pump();
    }
}

/// Watches `folder` until it moves, its drive leaves, or watching ends.
fn session(
    folder: &Path,
    stop: &Stop,
    window: Option<&Window>,
    changed: &mut impl FnMut(Option<&Path>) -> bool,
) -> Next {
    let _release = Release;
    // Some network folders cannot be watched, and then stay as they were opened.
    let Some(open) = Open::new(folder) else {
        return Next::Stop;
    };
    let directory = open.directory;
    let mut handles = vec![stop.0, open.files];
    handles.extend(open.parent);
    let start = final_path(directory);
    let _listening = window.and_then(|window| window.listen(directory));
    OPEN.set(Some(open));
    DRIVE.set(Drive::Present);
    // Files may have arrived between reading the folder and watching it.
    if !changed(Some(folder)) {
        return Next::Stop;
    }
    loop {
        // SAFETY: the handles stay open until a message is dispatched, and that is checked next.
        let signaled = unsafe {
            MsgWaitForMultipleObjects(
                handles.len() as u32,
                handles.as_ptr(),
                0,
                INFINITE,
                QS_ALLINPUT,
            )
        };
        pump();
        if DRIVE.get() != Drive::Present {
            return released(folder, stop, changed);
        }
        let index = signaled.wrapping_sub(WAIT_OBJECT_0) as usize;
        if index == handles.len() {
            continue;
        }
        if index == 0 || index > handles.len() {
            return Next::Stop;
        }
        // SAFETY: as above; nothing is dispatched until the next wait.
        unsafe {
            if WaitForSingleObject(stop.0, SETTLE_MILLISECONDS) == WAIT_OBJECT_0 {
                return Next::Stop;
            }
            // Asked before reading the folder, so that later changes are not missed.
            if FindNextChangeNotification(handles[index]) == 0 {
                // A drive pulled out without ejecting fails here before its removal arrives.
                pump();
                return if DRIVE.get() != Drive::Present {
                    released(folder, stop, changed)
                } else if !folder.is_dir() {
                    gone(changed)
                } else {
                    Next::Stop
                };
            }
        }
        if index == 1 {
            if !changed(Some(folder)) {
                return Next::Stop;
            }
            continue;
        }
        let now = final_path(directory);
        if now == start {
            if !folder.is_dir() {
                return gone(changed);
            }
            continue;
        }
        // Renamed where it was. Anywhere else, the Recycle Bin included, it left the album.
        let renamed = now
            .zip(start.as_ref())
            .filter(|(now, start)| now.parent() == start.parent())
            .and_then(|(now, _)| now.file_name().map(|name| folder.with_file_name(name)));
        return match renamed {
            Some(renamed) => Next::Watch(renamed),
            None => gone(changed),
        };
    }
}

fn watch(mut folder: PathBuf, stop: &Stop, mut changed: impl FnMut(Option<&Path>) -> bool) {
    // Without the window, the folder is still watched, but an ejected drive stays busy.
    let window = Window::new(&folder);
    while let Next::Watch(next) = session(&folder, stop, window.as_ref(), &mut changed) {
        folder = next;
    }
}

impl Watch {
    /// `changed` runs on the watching thread with where the folder is now, or with nothing
    /// once it is gone. It ends the watch by returning false.
    pub fn start(
        folder: PathBuf,
        changed: impl FnMut(Option<&Path>) -> bool + Send + 'static,
    ) -> Option<Self> {
        // SAFETY: an unnamed manual-reset event with default attributes.
        let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if event.is_null() {
            return None;
        }
        let stop = Arc::new(Stop(event));
        let thread_stop = stop.clone();
        std::thread::spawn(move || {
            lower_thread_priority();
            watch(folder, &thread_stop, changed);
        });
        Some(Self(stop))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowExW(
            parent: Handle,
            after: Handle,
            class: *const u16,
            name: *const u16,
        ) -> Handle;
        fn SendMessageW(window: Handle, message: u32, wparam: usize, lparam: isize) -> isize;
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::current_dir()
            .unwrap()
            .join("test-output")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    type Seen = mpsc::Receiver<Option<PathBuf>>;

    fn start(folder: &Path) -> (Watch, Seen) {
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

    /// Opening the folder exclusively succeeds only while nothing else has it open.
    fn nothing_open(folder: &Path) -> bool {
        let path = wide(folder.as_os_str());
        // Other programs, such as an antivirus, may look in briefly.
        (0..20).any(|_| {
            // SAFETY: `path` ends with a null.
            let handle = unsafe {
                CreateFileW(
                    path.as_ptr(),
                    FILE_LIST_DIRECTORY,
                    0,
                    ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS,
                    ptr::null_mut(),
                )
            };
            let Some(handle) = valid(handle) else {
                std::thread::sleep(Duration::from_millis(50));
                return false;
            };
            // SAFETY: opened above.
            unsafe { CloseHandle(handle) };
            true
        })
    }

    #[test]
    fn a_new_file_is_noticed_and_dropping_the_watch_ends_it() {
        let folder = folder("watch");
        let (watch, rx) = start(&folder);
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

    #[test]
    fn a_renamed_folder_is_followed_and_one_moved_away_is_gone() {
        let base = folder("move");
        let (first, second, elsewhere) = (base.join("a"), base.join("b"), base.join("elsewhere"));
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        let (_watch, rx) = start(&first);
        std::fs::rename(&first, &second).unwrap();
        assert_eq!(next(&rx), Some(second.clone()));
        std::fs::rename(&second, elsewhere.join("b")).unwrap();
        assert_eq!(next(&rx), None);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn an_ejected_drive_is_let_go() {
        let folder = folder("eject");
        let (_watch, rx) = start(&folder);
        let class = wide(OsStr::new(CLASS));
        let name = wide(folder.as_os_str());
        // SAFETY: the strings end with a null.
        let window = unsafe {
            FindWindowExW(
                HWND_MESSAGE as Handle,
                ptr::null_mut(),
                class.as_ptr(),
                name.as_ptr(),
            )
        };
        assert!(!window.is_null());
        let event = DeviceHandle::new(ptr::null_mut());
        // Windows sends the same messages while ejecting the drive.
        let send = |kind: usize| {
            // SAFETY: `event` outlives the call, which returns once the watch handled it.
            unsafe { SendMessageW(window, WM_DEVICECHANGE, kind, (&raw const event) as isize) }
        };
        assert!(!nothing_open(&folder));
        assert_eq!(send(DBT_DEVICEQUERYREMOVE), 1);
        assert!(nothing_open(&folder));
        // A cancelled ejection watches the folder again.
        send(DBT_DEVICEQUERYREMOVEFAILED);
        assert_eq!(next(&rx), Some(folder.clone()));
        assert!(!nothing_open(&folder));
        send(DBT_DEVICEREMOVECOMPLETE);
        assert_eq!(next(&rx), None);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
