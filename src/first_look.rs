//! Shows the photo Glint is started with before the graphics driver has loaded.
//!
//! Loading the driver takes most of a launch. Meanwhile, a plain window drawn by the processor
//! lies where Glint's window will be, and is taken away once that shows the photo as well, or
//! why it cannot be read.
pub(crate) use crate::early_photo::*;
use crate::{AppWindow, decode::Pixels, window_state::Placement};
use slint::{ComponentHandle, PhysicalSize, RenderingState, Timer};
use std::{
    cell::Cell,
    sync::{
        Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

/// Glint's window normally takes over long before. A busy computer may need many times as long,
/// and without the photo in between, Glint would seem to open twice.
const LONGEST: Duration = Duration::from_secs(120);
/// From then on other windows can be put in front.
const ON_TOP: Duration = Duration::from_secs(3);
/// How long Glint's window may take to draw itself maximized before it shows in any case.
const RESIZING: Duration = Duration::from_secs(3);
/// How long the photo may cover Glint's window while the folder is still being listed.
const LISTING: Duration = Duration::from_secs(1);

struct Stage {
    looks: Sender<Look>,
    /// The launch decode may arrive both before and after the album is selected.
    sent_photo: bool,
    showing: bool,
    /// The window and the one in use, once others can be put in front.
    lowered: Option<(usize, usize)>,
    /// Glint's window is about to appear, and must not cover this one yet.
    opening: bool,
}

/// Takes photos from preparing the window until Glint's own takes over.
static STAGE: Mutex<Option<Stage>> = Mutex::new(None);

/// Gets ready to show the first photo where Glint's window was when it was last closed.
pub(crate) fn prepare(placement: Placement) -> Preparation {
    let (sender, looks) = mpsc::channel();
    *STAGE.lock().unwrap() = Some(Stage {
        looks: sender,
        sent_photo: false,
        showing: false,
        lowered: None,
        opening: false,
    });
    std::thread::spawn(move || native::show(placement, &looks));
    Preparation
}

/// Takes the window away if the launch fails.
pub(crate) struct Preparation;
impl Drop for Preparation {
    fn drop(&mut self) {
        finish();
    }
}

pub(crate) fn active() -> bool {
    STAGE.lock().unwrap().is_some()
}

/// Called for every photo and preview before the user interface gets it.
pub(crate) fn offer(pixels: &Pixels, size: (u32, u32), preview: bool) {
    if let Some(stage) = &mut *STAGE.lock().unwrap() {
        stage.offer(pixels, size, preview);
    }
}

impl Stage {
    fn offer(&mut self, pixels: &Pixels, size: (u32, u32), preview: bool) {
        if self.sent_photo {
            return;
        }
        self.sent_photo = !preview;
        let _ = self.looks.send(Look {
            pixels: pixels.clone(),
            size,
            preview,
        });
    }
}

/// Dropping the sender is what ends the window.
pub(crate) fn finish() {
    STAGE.lock().unwrap().take();
}

/// Ends the window unless it is on the screen already.
fn finish_unless_showing() -> bool {
    let mut stage = STAGE.lock().unwrap();
    let showing = stage.as_ref().is_some_and(|stage| stage.showing);
    if !showing {
        stage.take();
    }
    !showing
}

/// Follows Glint's window until it can take over, and maximizes it if it was.
/// Maximizing while the window is created would show it before anything is drawn.
pub(crate) fn hand_over(ui: &AppWindow, placement: Placement) {
    let weak = ui.as_weak();
    let maximize = Cell::new(placement.maximized);
    let mut handed_over = false;
    let mut opening = true;
    let mut hidden = false;
    let _ = ui.window().set_rendering_notifier(move |state, _| {
        if handed_over || !matches!(state, RenderingState::AfterRendering) {
            return;
        }
        if std::mem::take(&mut opening) {
            // Glint's window opens right after this frame, in front of others and perhaps
            // before it has the photo.
            let lowered = STAGE.lock().unwrap().as_mut().and_then(|stage| {
                stage.opening = true;
                stage.lowered
            });
            if let Some((window, in_use)) = lowered {
                native::raise(window, in_use);
            }
            // A folder on a slow drive may take far longer, and Glint can be used meanwhile.
            // A maximized window has a limit of its own.
            if !placement.maximized {
                let weak = weak.clone();
                Timer::single_shot(Duration::ZERO, move || {
                    // Only from now on, as showing the window can take seconds.
                    Timer::single_shot(LISTING, move || {
                        if weak.upgrade().is_some_and(|ui| ui.get_picking()) {
                            finish();
                        }
                    });
                });
            }
        }
        let Some(ui) = weak.upgrade() else {
            return;
        };
        if maximize.take() {
            let weak = weak.clone();
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(ui) = weak.upgrade() {
                    ui.window().set_maximized(true);
                    // Only from now on, as showing the window can take seconds.
                    let weak = ui.as_weak();
                    Timer::single_shot(RESIZING, move || {
                        if let Some(ui) = weak.upgrade() {
                            hide(&ui, false);
                        }
                        finish();
                    });
                }
            });
            // The photo follows in a frame of the final size.
            if !finish_unless_showing() {
                return;
            }
            // Nothing covers Glint's window, so nobody may see it grow.
            hidden = true;
            hide(&ui, true);
        }
        if hidden {
            if fills(&ui) {
                handed_over = true;
                // This frame reaches the screen after the notifier returns.
                let weak = weak.clone();
                Timer::single_shot(Duration::ZERO, move || {
                    if let Some(ui) = weak.upgrade() {
                        hide(&ui, false);
                    }
                });
            }
            return;
        }
        // Either the photo, or why it cannot be shown.
        let ready = ui.get_image_width() > 0 || !(ui.get_loading() || ui.get_picking());
        if finish_unless_showing() {
            // The photo is late, and would now cover the controls.
            handed_over = true;
        } else if ready && (!placement.maximized || fills(&ui)) {
            // This frame reaches the screen after the notifier returns.
            Timer::single_shot(Duration::ZERO, finish);
            handed_over = true;
        }
    });
}

/// Keeps Glint's window off the screen while Windows treats it as open.
fn hide(ui: &AppWindow, hidden: bool) {
    use slint::winit_030::{
        WinitWindowAccessor,
        winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
    };
    ui.window().with_winit_window(|window| {
        if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) {
            native::cloak(handle.hwnd.get(), hidden);
        }
    });
}

/// Whether the frame just drawn had the size of the maximized window.
fn fills(ui: &AppWindow) -> bool {
    use slint::winit_030::WinitWindowAccessor;
    let drawn = ui.window().size();
    ui.window()
        .with_winit_window(|window| {
            let size = window.inner_size();
            window.is_maximized() && drawn == PhysicalSize::new(size.width, size.height)
        })
        .unwrap_or(true)
}

mod native {
    use super::*;
    use crate::folder_watch::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, Handle, Message,
        PM_REMOVE, PeekMessageW, RegisterClassW, WindowClass,
    };
    use std::ptr::{null, null_mut};

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct MonitorInfo {
        size: u32,
        monitor: Rect,
        work: Rect,
        flags: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct BitmapHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bits: u16,
        compression: u32,
        image_size: u32,
        resolution: [i32; 2],
        colors: [u32; 2],
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDpiForWindow(window: Handle) -> u32;
        fn MonitorFromRect(rect: *const Rect, flags: u32) -> Handle;
        fn GetMonitorInfoW(monitor: Handle, info: *mut MonitorInfo) -> i32;
        fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
        fn SetWindowPos(
            window: Handle,
            after: isize,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            flags: u32,
        ) -> i32;
        fn ShowWindow(window: Handle, command: i32) -> i32;
        fn GetForegroundWindow() -> Handle;
        fn GetDC(window: Handle) -> Handle;
        fn ReleaseDC(window: Handle, context: Handle) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn SetDIBitsToDevice(
            context: Handle,
            x: i32,
            y: i32,
            width: u32,
            height: u32,
            source_x: i32,
            source_y: i32,
            first_line: u32,
            lines: u32,
            bits: *const u32,
            header: *const BitmapHeader,
            colors: u32,
        ) -> i32;
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            window: Handle,
            attribute: u32,
            value: *const i32,
            size: u32,
        ) -> i32;
        fn DwmFlush() -> i32;
    }

    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const IDC_ARROW: *const u16 = 32512 as *const u16;
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_TOPMOST: u32 = 0x8;
    const WS_EX_TOOLWINDOW: u32 = 0x80;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    const DWMWA_TRANSITIONS_FORCEDISABLED: u32 = 3;
    const DWMWA_CLOAK: u32 = 13;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const HWND_TOPMOST: isize = -1;
    const HWND_NOTOPMOST: isize = -2;
    /// Without moving, resizing or activating the window.
    const ORDER_ONLY: u32 = 0x13;

    /// Where the content of Glint's window will be, as x, y, width and height.
    fn area(placement: Placement) -> (i32, i32, u32, u32) {
        let (x, y) = (placement.x, placement.y);
        let (width, height) = (placement.width, placement.height);
        if placement.maximized {
            let rect = Rect {
                left: x,
                top: y,
                right: x.saturating_add(width as i32),
                bottom: y.saturating_add(height as i32),
            };
            let mut info = MonitorInfo {
                size: size_of::<MonitorInfo>() as u32,
                monitor: Rect::default(),
                work: Rect::default(),
                flags: 0,
            };
            // SAFETY: both structures are valid for the calls.
            let found = unsafe {
                GetMonitorInfoW(MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST), &mut info)
            };
            let work = info.work;
            if found != 0 && work.right > work.left && work.bottom > work.top {
                let (width, height) = (work.right - work.left, work.bottom - work.top);
                return (work.left, work.top, width as u32, height as u32);
            }
        }
        // winit moves the content down a pixel to keep the window's shadow.
        (x, y.saturating_add(1), width, height)
    }

    pub(super) fn cloak(window: isize, cloaked: bool) {
        // SAFETY: the value is a BOOL. Windows refuses the call if the window is gone.
        unsafe { DwmSetWindowAttribute(window as Handle, DWMWA_CLOAK, &i32::from(cloaked), 4) };
    }

    /// Puts the window on top again, unless another one has come into use since. Waits for the
    /// window's thread, so the caller must not hold `STAGE`.
    pub(super) fn raise(window: usize, in_use: usize) {
        // SAFETY: Windows refuses the call if the window is gone.
        unsafe {
            if GetForegroundWindow() as usize == in_use {
                SetWindowPos(window as Handle, HWND_TOPMOST, 0, 0, 0, 0, ORDER_ONLY);
            }
        }
    }

    pub(super) fn show(placement: Placement, looks: &Receiver<Look>) {
        // Before the graphics driver is loaded, which keeps new threads from running.
        let crew = painters();
        let Ok(mut look) = looks.recv() else {
            return;
        };
        // SAFETY: the window belongs to this thread, which destroys it before it ends. The class
        // name and the pixels outlive the calls that read them.
        unsafe {
            let (x, y, width, height) = area(placement);
            let name: Vec<u16> = "GlintFirstLook\0".encode_utf16().collect();
            RegisterClassW(&WindowClass {
                style: 0,
                procedure: DefWindowProcW,
                class_extra: 0,
                window_extra: 0,
                instance: null_mut(),
                icon: null_mut(),
                cursor: LoadCursorW(null_mut(), IDC_ARROW),
                background: null_mut(),
                menu: null(),
                name: name.as_ptr(),
            });
            // Not on the taskbar, where the button would flash when Glint's window takes over.
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                name.as_ptr(),
                null(),
                WS_POPUP,
                x,
                y,
                width as i32,
                height as i32,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            if window.is_null() {
                return;
            }
            DwmSetWindowAttribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, &1, 4);
            let scale = GetDpiForWindow(window).max(96) as f32 / 96.;
            let started = Instant::now();
            let mut shown = false;
            loop {
                let content = draw(&crew, &look, (width, height), scale);
                if !shown {
                    // Not after Glint's window has decided to do without.
                    match &mut *STAGE.lock().unwrap() {
                        Some(stage) => stage.showing = true,
                        None => break,
                    }
                    // Only a visible window can be drawn on. Nobody sees it empty.
                    DwmSetWindowAttribute(window, DWMWA_CLOAK, &1, 4);
                    ShowWindow(window, SW_SHOWNOACTIVATE);
                } else if STAGE.lock().unwrap().is_none() {
                    // Glint's window took over during the drawing.
                    break;
                }
                let header = BitmapHeader {
                    size: size_of::<BitmapHeader>() as u32,
                    width: width as i32,
                    height: -(height as i32),
                    planes: 1,
                    bits: 32,
                    ..Default::default()
                };
                let context = GetDC(window);
                let bits = content.as_ptr();
                SetDIBitsToDevice(
                    context, 0, 0, width, height, 0, 0, 0, height, bits, &header, 0,
                );
                ReleaseDC(window, context);
                if !shown {
                    DwmSetWindowAttribute(window, DWMWA_CLOAK, &0, 4);
                    shown = true;
                }
                match next(looks, window, started, look.preview) {
                    Some(better) => look = better,
                    None => break,
                }
            }
            if shown {
                // Glint's frame is on the screen once Windows has composed it.
                DwmFlush();
                DwmFlush();
            }
            DestroyWindow(window);
        }
    }

    /// Waits for the photo in place of its preview, or for the end of the window.
    unsafe fn next(
        looks: &Receiver<Look>,
        window: Handle,
        started: Instant,
        preview: bool,
    ) -> Option<Look> {
        let mut on_top = true;
        while started.elapsed() < LONGEST {
            if on_top && started.elapsed() >= ON_TOP {
                on_top = false;
                // Locked, so that it cannot undo `raise`.
                let mut stage = STAGE.lock().unwrap();
                if let Some(stage) = stage.as_mut().filter(|stage| !stage.opening) {
                    // SAFETY: the window belongs to this thread.
                    unsafe {
                        SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0, 0, ORDER_ONLY);
                        let in_use = GetForegroundWindow() as usize;
                        // A preview may have been lowered already, before the full photo.
                        stage.lowered.get_or_insert((window as usize, in_use));
                    }
                }
            }
            match looks.recv_timeout(Duration::from_millis(4)) {
                // Drawing it after Glint's window has taken over would only cover that for longer.
                Ok(_) if STAGE.lock().unwrap().is_none() => return None,
                Ok(look) if preview && !look.preview => return Some(look),
                Ok(_) => {}
                Err(RecvTimeoutError::Disconnected) => return None,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let mut message = Message::default();
            // SAFETY: the message is valid for both calls.
            unsafe {
                while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&message);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::early_photo::tests::look;

    #[test]
    fn selecting_the_launch_file_does_not_send_its_pixels_twice() {
        let (looks, received) = mpsc::channel();
        let mut stage = Stage {
            looks,
            sent_photo: false,
            showing: false,
            lowered: None,
            opening: false,
        };
        let image = look((2, 2), [0, 1, 2, 255]);
        for preview in [true, false, false, true] {
            stage.offer(&image.pixels, image.size, preview);
        }
        assert_eq!(
            received
                .try_iter()
                .map(|look| look.preview)
                .collect::<Vec<_>>(),
            [true, false]
        );
    }
}
