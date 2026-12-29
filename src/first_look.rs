//! Shows the photo Glint is started with before the graphics driver has loaded.
//!
//! Loading the driver takes most of a launch. Meanwhile, a plain window drawn by the processor
//! lies where Glint's window will be, and is taken away once that shows the photo as well, or
//! why it cannot be read.
use crate::{AppWindow, crew::Crew, decode::Pixels, window_state::Placement};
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

pub(crate) struct Look {
    pub(crate) pixels: Pixels,
    /// The photo's size, which a preview does not have.
    pub(crate) size: (u32, u32),
    pub(crate) preview: bool,
}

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

/// Where the photo lies in the window, in physical pixels. Follows `fit-for` and `canvas` in
/// `ui/main.slint`, which the GUI test compares this with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Layout {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl Layout {
    pub(crate) fn new(window: (u32, u32), scale: f32, photo: (u32, u32)) -> Self {
        let (width, height) = (window.0 as f32 / scale, window.1 as f32 / scale);
        let (photo_width, photo_height) = (photo.0.max(1) as f32, photo.1.max(1) as f32);
        let fit = ((width - 136.) / photo_width)
            .min((height - 140.) / photo_height)
            .clamp(0., 1.);
        let (photo_width, photo_height) = (photo_width * fit, photo_height * fit);
        let (canvas_top, canvas_height) = (104., height - 128.);
        Self {
            left: (width - photo_width) / 2. * scale,
            top: (canvas_top + (canvas_height - photo_height) / 2.) * scale,
            width: photo_width * scale,
            height: photo_height * scale,
        }
    }
}

type Color = [f32; 3];

fn mix(from: Color, to: Color, amount: f32) -> Color {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * amount)
}

/// The two neighboring pixels and the fraction of the way between them.
fn neighbors(at: f32, length: u32) -> (usize, usize, f32) {
    let at = (at - 0.5).max(0.);
    let last = length as usize - 1;
    let first = (at as usize).min(last);
    (first, (first + 1).min(last), at.fract())
}

/// The color between two pixels, with see-through parts showing `behind`.
fn smooth(
    pixels: &Pixels,
    (left, right, x): (usize, usize, f32),
    (top, bottom, y): (usize, usize, f32),
    behind: Color,
) -> Color {
    let width = pixels.width() as usize;
    let pixel = |x: usize, y: usize| blend(pixels, y * width + x, behind);
    mix(
        mix(pixel(left, top), pixel(right, top), x),
        mix(pixel(left, bottom), pixel(right, bottom), x),
        y,
    )
}

fn blend(pixels: &Pixels, index: usize, behind: Color) -> Color {
    let pixel = pixels.buffer.as_slice()[index];
    let color = [pixel.r.into(), pixel.g.into(), pixel.b.into()];
    if pixel.a == 255 {
        color
    } else {
        mix(behind, color, f32::from(pixel.a) / 255.)
    }
}

/// How far a point lies along a gradient at an angle in degrees, as in `@linear-gradient`.
fn along(angle: f32, (width, height): (f32, f32), (x, y): (f32, f32)) -> f32 {
    let (sin, cos) = angle.to_radians().sin_cos();
    let length = (width * sin).abs() + (height * cos).abs();
    (((x - width / 2.) * sin - (y - height / 2.) * cos) / length + 0.5).clamp(0., 1.)
}

/// Three stops with an opacity each. The colors in between are weighted by it.
fn gradient(stops: [(f32, Color, f32); 3], at: f32) -> (Color, f32) {
    let [first, middle, last] = stops;
    let (from, to) = if at < middle.0 {
        (first, middle)
    } else {
        (middle, last)
    };
    let amount = (at - from.0) / (to.0 - from.0);
    let opacity = from.2 + (to.2 - from.2) * amount;
    let color = std::array::from_fn(|i| {
        (from.1[i] * from.2 * (1. - amount) + to.1[i] * to.2 * amount) / opacity
    });
    (color, opacity)
}

/// The window behind the photo, as the first elements in `ui/main.slint` draw it.
fn background(backdrop: Option<&Pixels>, window: (f32, f32), at: (f32, f32)) -> Color {
    let base = [
        (0., [220., 236., 249.], 1.),
        (0.48, [239., 229., 244.], 1.),
        (1., [246., 231., 226.], 1.),
    ];
    let glass = [
        (0., [246., 250., 255.], 176. / 255.),
        (0.55, [248., 245., 255.], 145. / 255.),
        (1., [255., 244., 237.], 170. / 255.),
    ];
    let mut color = gradient(base, along(125., window, at)).0;
    if let Some(backdrop) = backdrop {
        let (width, height) = (backdrop.width() as f32, backdrop.height() as f32);
        let step = (width / window.0).min(height / window.1);
        let x = width / 2. + (at.0 - window.0 / 2.) * step;
        let y = height / 2. + (at.1 - window.1 / 2.) * step;
        let blurred = smooth(
            backdrop,
            neighbors(x, backdrop.width()),
            neighbors(y, backdrop.height()),
            color,
        );
        color = mix(color, blurred, 0.55);
    }
    let (glass, opacity) = gradient(glass, along(150., window, at));
    mix(color, glass, opacity)
}

/// How round the photo's corners are, in physical pixels. At its full size they are square.
fn radius(layout: Layout, scale: f32, photo: (u32, u32)) -> f32 {
    if layout.width >= photo.0 as f32 * scale {
        return 0.;
    }
    (14. * scale).min(layout.width / 2.).min(layout.height / 2.)
}

/// How much of a pixel the photo covers, whose corners may be round.
fn coverage(layout: Layout, radius: f32, x: f32, y: f32) -> f32 {
    let beyond = |at: f32, start: f32, length: f32| {
        (start + radius - at).max(at - (start + length - radius))
    };
    let across = beyond(x, layout.left, layout.width);
    let down = beyond(y, layout.top, layout.height);
    let distance = if across > 0. && down > 0. {
        across.hypot(down)
    } else {
        across.max(down)
    };
    (radius - distance + 0.5).clamp(0., 1.)
}

/// The distance between the points at which the background is worked out. It has no detail.
const GRID: usize = 16;

/// The threads that draw.
pub(crate) fn painters() -> Crew {
    Crew::new(std::thread::available_parallelism().map_or(1, |count| count.get().min(6)))
}

/// Draws the window's content as rows of 0RGB pixels.
pub(crate) fn draw(crew: &Crew, look: &Look, window: (u32, u32), scale: f32) -> Vec<u32> {
    let photo = &look.pixels;
    let layout = Layout::new(window, scale, look.size);
    let radius = radius(layout, scale, look.size);
    let step_x = photo.width() as f32 / layout.width.max(1.);
    let step_y = photo.height() as f32 / layout.height.max(1.);
    // Four samples across are enough to look like the graphics card's result.
    match step_x.max(step_y).ceil() as usize {
        0 | 1 => draw_sampled::<1>(crew, photo, window, layout, radius, step_x, step_y),
        2 => draw_sampled::<2>(crew, photo, window, layout, radius, step_x, step_y),
        3 => draw_sampled::<3>(crew, photo, window, layout, radius, step_x, step_y),
        _ => draw_sampled::<4>(crew, photo, window, layout, radius, step_x, step_y),
    }
}

/// Keep the choice of filter and the number of samples out of the inner pixel loop.
fn draw_sampled<const N: usize>(
    crew: &Crew,
    photo: &Pixels,
    window: (u32, u32),
    layout: Layout,
    radius: f32,
    step_x: f32,
    step_y: f32,
) -> Vec<u32> {
    let (width, height) = (window.0 as usize, window.1 as usize);
    let size = (window.0 as f32, window.1 as f32);
    let columns = width / GRID + 2;
    let grid: Vec<Color> = (0..(height / GRID + 2) * columns)
        .map(|i| {
            let at = ((i % columns * GRID) as f32, (i / columns * GRID) as f32);
            background(photo.backdrop.as_deref(), size, at)
        })
        .collect();

    // All rows use the same source columns. Only downscaling needs a grid of samples.
    let mut columns_at = Vec::new();
    let mut pairs = Vec::new();
    if N > 1 {
        columns_at = (0..width)
            .map(|x| sample_positions::<N>(x, layout.left, step_x, photo.width()))
            .collect();
    } else {
        pairs = (0..width)
            .map(|x| {
                neighbors(
                    (x as f32 - layout.left) * step_x + step_x / 2.,
                    photo.width(),
                )
            })
            .collect();
    }
    let draw_row = |y: usize, row: &mut [u32]| {
        let pair = neighbors(
            (y as f32 - layout.top) * step_y + step_y / 2.,
            photo.height(),
        );
        let rows_at = sample_positions::<N>(y, layout.top, step_y, photo.height());
        let above = &grid[y / GRID * columns..][..columns];
        let below = &grid[(y / GRID + 1) * columns..][..columns];
        let down = (y % GRID) as f32 / GRID as f32;
        let middle = y as f32 + 0.5;
        let in_photo = middle > layout.top - 1. && middle < layout.top + layout.height + 1.;
        for (x, out) in row.iter_mut().enumerate() {
            let covered = if in_photo {
                coverage(layout, radius, x as f32 + 0.5, middle)
            } else {
                0.
            };
            if N > 1 && covered == 1. {
                if let Some(rgb) = opaque_average(photo, &columns_at[x], &rows_at) {
                    *out = rgb;
                    continue;
                }
            }
            let (cell, across) = (x / GRID, (x % GRID) as f32 / GRID as f32);
            let mut color = mix(
                mix(above[cell], above[cell + 1], across),
                mix(below[cell], below[cell + 1], across),
                down,
            );
            if covered > 0. {
                let shown = if N == 1 {
                    smooth(photo, pairs[x], pair, color)
                } else {
                    average(photo, &columns_at[x], &rows_at, color)
                };
                color = mix(color, shown, covered);
            }
            let [red, green, blue] = color.map(|value| (value + 0.5) as u32);
            *out = red << 16 | green << 8 | blue;
        }
    };
    let mut content = vec![0; width * height];
    // Many small parts, as some threads may be held up.
    let rows = height.div_ceil(24).max(1);
    let parts: Vec<_> = content.chunks_mut(rows * width).map(Mutex::new).collect();
    crew.run(parts.len(), |part| {
        let mut chunk = parts[part].lock().unwrap();
        for (y, row) in chunk.chunks_mut(width).enumerate() {
            draw_row(part * rows + y, row);
        }
    });
    drop(parts);
    content
}

/// Source positions covering one output pixel along either axis.
fn sample_positions<const N: usize>(at: usize, origin: f32, step: f32, limit: u32) -> [usize; N] {
    let start = (at as f32 - origin) * step;
    std::array::from_fn(|i| {
        let source = start + (i as f32 + 0.5) / N as f32 * step;
        (source.max(0.) as usize).min(limit as usize - 1)
    })
}

/// An opaque interior pixel needs neither the glass behind it nor a floating-point blend.
fn opaque_average(pixels: &Pixels, xs: &[usize], ys: &[usize]) -> Option<u32> {
    // Four 16-bit sums fit in one word. At most 16 samples of 255 cannot carry between them.
    let mut sum = 0u64;
    for &y in ys {
        let row = y * pixels.width() as usize;
        for &x in xs {
            let p = pixels.buffer.as_slice()[row + x];
            sum += u64::from(p.r)
                | (u64::from(p.g) << 16)
                | (u64::from(p.b) << 32)
                | (u64::from(p.a) << 48);
        }
    }
    let count = (xs.len() * ys.len()) as u64;
    if sum >> 48 != 255 * count {
        return None;
    }
    let channel = |v: u64| (((v & 0xffff) + count / 2) / count) as u32;
    Some(channel(sum) << 16 | channel(sum >> 16) << 8 | channel(sum >> 32))
}

/// Transparent samples and partially covered edges still need the background.
fn average(pixels: &Pixels, xs: &[usize], ys: &[usize], behind: Color) -> Color {
    let width = pixels.width() as usize;
    let mut sum = [0.; 3];
    for &y in ys {
        for &x in xs {
            let color = blend(pixels, y * width + x, behind);
            for (sum, value) in sum.iter_mut().zip(color) {
                *sum += value;
            }
        }
    }
    sum.map(|value| value / (xs.len() * ys.len()) as f32)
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
    use image::{DynamicImage, Rgba, RgbaImage};

    fn look(size: (u32, u32), color: [u8; 4]) -> Look {
        let photo = RgbaImage::from_pixel(size.0, size.1, Rgba(color));
        let mut pixels = Pixels::new(DynamicImage::from(photo.clone()));
        pixels.backdrop = Some(Box::new(Pixels::new(photo.into())));
        Look {
            pixels,
            size,
            preview: false,
        }
    }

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

    #[test]
    fn opaque_samples_round_like_the_blended_path_and_never_ignore_alpha() {
        let mut photo = look((4, 4), [0, 0, 0, 255]).pixels;
        for (i, pixel) in photo.buffer.make_mut_slice().iter_mut().enumerate() {
            pixel.r = i as u8;
            pixel.g = 255;
            pixel.b = 240 - i as u8;
        }
        for points in [
            &sample_positions::<2>(0, 0., 4., 4)[..],
            &sample_positions::<3>(0, 0., 4., 4)[..],
            &sample_positions::<4>(0, 0., 4., 4)[..],
        ] {
            let [r, g, b] = average(&photo, points, points, [0.; 3]).map(|c| (c + 0.5) as u32);
            assert_eq!(
                opaque_average(&photo, points, points),
                Some(r << 16 | g << 8 | b)
            );
        }
        photo.buffer.make_mut_slice()[15].a = 254;
        assert_eq!(opaque_average(&photo, &[0, 3], &[0, 3]), None);
    }

    #[test]
    fn the_photo_fills_the_space_between_the_controls() {
        let layout = Layout::new((1000, 740), 1., (6000, 4000));
        let expected = [68., 122., 864., 576.];
        let found = [layout.left, layout.top, layout.width, layout.height];
        assert!(
            found
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 0.01),
            "{found:?}"
        );
        // Small photos are not enlarged, except by the display's own scale.
        let layout = Layout::new((1500, 1110), 1.5, (100, 50));
        assert_eq!((layout.width, layout.height), (150., 75.));
    }

    #[test]
    fn the_photo_is_drawn_where_the_layout_puts_it() {
        for photo in [(3000, 2000), (400, 300), (60, 1200)] {
            let window = (1000, 740);
            let content = draw(&painters(), &look(photo, [200, 40, 30, 255]), window, 1.);
            let at = |x: f32, y: f32| content[y as usize * window.0 as usize + x as usize];
            let layout = Layout::new(window, 1., photo);
            let (x, y) = (
                layout.left + layout.width / 2.,
                layout.top + layout.height / 2.,
            );
            assert_eq!(at(x, y), 0xc8281e);
            assert_eq!(at(layout.left + 2., y), 0xc8281e);
            assert_eq!(at(x, layout.top + layout.height - 3.), 0xc8281e);
            assert_ne!(at(layout.left - 3., y), 0xc8281e);
            // The corner is round, unless the photo is shown at its full size.
            let corner = at(layout.left + 1., layout.top + 1.);
            assert_eq!(corner == 0xc8281e, photo == (400, 300), "{photo:?}");
        }
    }

    #[test]
    fn see_through_photos_show_what_is_behind() {
        let window = (900, 700);
        let clear = draw(&painters(), &look((3000, 2000), [0, 0, 0, 0]), window, 1.);
        let [red, green, blue] = [16, 8, 0].map(|shift| clear[350 * 900 + 450] >> shift & 255);
        assert!(red > 150 && green > 150 && blue > 150);
    }

    #[test]
    fn odd_sizes_are_drawn_without_leaving_the_photo() {
        for window in [(1, 1), (17, 300), (640, 1)] {
            for photo in [(1, 1), (1, 5000), (5000, 1)] {
                let content = draw(&painters(), &look(photo, [9, 9, 9, 255]), window, 1.25);
                assert_eq!(content.len(), (window.0 * window.1) as usize);
            }
        }
    }
}
