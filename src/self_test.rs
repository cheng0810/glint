//! Opt-in integration harness; calls component APIs, not operating-system input.
use super::*;
#[cfg(target_os = "linux")]
use crate::linux::self_test::{maximize_natively, press_native_f11, press_native_side_button};

pub fn fixtures() -> PathBuf {
    let folder = PathBuf::from("test-output/自動測試 相片");
    std::fs::create_dir_all(&folder).unwrap();
    let landscape = image::RgbImage::from_fn(1400, 900, |x, y| {
        if (x as i64 - 1000).pow(2) + (y as i64 - 230).pow(2) < 110_i64.pow(2) {
            image::Rgb([237, 197, 130])
        } else if y > 800_u32.saturating_sub(x / 2) {
            image::Rgb([52, 91, 104])
        } else if y > (x as i32 - 430).unsigned_abs() + 240 {
            image::Rgb([76, 119, 123])
        } else {
            image::Rgb([24, 46, 66])
        }
    });
    use image::ImageEncoder;
    let file = std::fs::File::create(folder.join("01-landscape.jpg")).unwrap();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new(file);
    encoder
        .set_exif_metadata(photo_info::fixture_exif())
        .unwrap();
    encoder
        .write_image(
            landscape.as_raw(),
            1400,
            900,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    image::RgbImage::from_pixel(600, 900, image::Rgb([189, 121, 94]))
        .save(folder.join("02-portrait.png"))
        .unwrap();
    std::fs::write(folder.join("03-corrupt.jpg"), "intentionally invalid image").unwrap();
    for i in 4..=15 {
        image::RgbImage::from_pixel(80, 60, image::Rgb([30 + i * 10, 80, 120]))
            .save(folder.join(format!("{i:02}-extra.png")))
            .unwrap();
    }
    folder
}

/// How wide the photos are in the view of all selected ones.
fn selected_tile(width: f32) -> f32 {
    let columns = ((width - 120. + 16.) / 216.).floor().min(6.);
    (width - 120. - (columns - 1.) * 16.) / columns
}

/// Entries of the photo menu.
const MENU_ENTRIES: f32 = 13.;

pub(crate) fn snapshot(ui: &AppWindow, name: &str) {
    let pixels = ui.window().take_snapshot().expect("window snapshot");
    image::save_buffer(
        format!("test-output/{name}.png"),
        pixels.as_bytes(),
        pixels.width(),
        pixels.height(),
        image::ColorType::Rgba8,
    )
    .unwrap();
}

/// The color on screen at a place given as fractions of the window.
fn shown_at(ui: &AppWindow, x: f32, y: f32) -> [u8; 3] {
    let pixels = ui.window().take_snapshot().expect("window snapshot");
    let column = (x * pixels.width() as f32) as usize;
    let row = (y * pixels.height() as f32) as usize;
    let place = (row * pixels.width() as usize + column) * 4;
    pixels.as_bytes()[place..place + 3].try_into().unwrap()
}

/// What the bar of the editor takes from the photo.
fn bar_height(ui: &AppWindow) -> f32 {
    match (ui.get_editing(), ui.get_edit_tab()) {
        (false, _) => 0.,
        (true, 1) => 92.,
        (true, _) => 146.,
    }
}

/// What the margins and a panel on the right take from the photo.
fn side_width(ui: &AppWindow) -> f32 {
    if ui.get_info_open() || (ui.get_editing() && ui.get_edit_tab() == 1) {
        300.
    } else {
        32.
    }
}

fn shade(value: u32) -> slint::Color {
    slint::Color::from_argb_encoded(0xff00_0000 | value)
}

fn check_crop_cursors(ui: &AppWindow) {
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    let width = ui.get_image_width() as f32 * ui.get_display_scale();
    let height = ui.get_image_height() as f32 * ui.get_display_scale();
    let origin = (
        16. + (size.width - side_width(ui) - width) / 2. + ui.get_pan_x(),
        (84. + top(&ui))
            + (size.height - (108. + top(&ui)) - bar_height(ui) - height) / 2.
            + ui.get_pan_y(),
    );
    for (x, y, expected) in [
        (ui.get_crop_x(), ui.get_crop_y(), "BuiltIn(NwseResize)"),
        (
            ui.get_crop_x() + ui.get_crop_w(),
            ui.get_crop_y(),
            "BuiltIn(NeswResize)",
        ),
        (
            ui.get_crop_x(),
            ui.get_crop_y() + ui.get_crop_h(),
            "BuiltIn(NeswResize)",
        ),
        (
            ui.get_crop_x() + ui.get_crop_w(),
            ui.get_crop_y() + ui.get_crop_h(),
            "BuiltIn(NwseResize)",
        ),
        (
            ui.get_crop_x() + ui.get_crop_w() / 2.,
            ui.get_crop_y() + ui.get_crop_h() / 2.,
            "BuiltIn(Move)",
        ),
        (0.02, 0.02, "BuiltIn(Crosshair)"),
    ] {
        ui.window()
            .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(origin.0 + x * width, origin.1 + y * height),
            });
        assert_eq!(
            format!("{:?}", ui.get_canvas_cursor()),
            expected,
            "crop cursor at {x}, {y}"
        );
    }
}

pub(crate) fn assert_photo_cursor(ui: &AppWindow, point: (f32, f32), expected: &str) {
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    let width = ui.get_image_width() as f32 * ui.get_display_scale();
    let height = ui.get_image_height() as f32 * ui.get_display_scale();
    let below = bar_height(ui);
    let canvas_width = size.width - side_width(ui);
    let position = slint::LogicalPosition::new(
        16. + (canvas_width - width) / 2. + ui.get_pan_x() + point.0 * width,
        (84. + top(&ui))
            + (size.height - (108. + top(&ui)) - below - height) / 2.
            + ui.get_pan_y()
            + point.1 * height,
    );
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerMoved { position });
    assert_eq!(
        format!("{:?}", ui.get_canvas_cursor()),
        expected,
        "cursor at {point:?}"
    );
}

pub(crate) fn photo_position(ui: &AppWindow, point: (f32, f32)) -> slint::LogicalPosition {
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    let width = ui.get_image_width() as f32 * ui.get_display_scale();
    let height = ui.get_image_height() as f32 * ui.get_display_scale();
    let canvas_width = size.width - side_width(ui);
    slint::LogicalPosition::new(
        16. + canvas_width / 2. + ui.get_pan_x() + (point.0 - 0.5) * width,
        (84. + top(&ui))
            + (size.height - (108. + top(&ui)) - bar_height(ui)) / 2.
            + ui.get_pan_y()
            + (point.1 - 0.5) * height,
    )
}

/// The middle of each quarter on screen: top left, top right, bottom left and bottom right.
fn check_quarters(ui: &AppWindow, expected: [[u8; 3]; 4]) {
    let shown = ui.window().take_snapshot().unwrap();
    let scale = ui.window().scale_factor();
    let points = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
    for (point, expected) in points.into_iter().zip(expected) {
        let position = photo_position(ui, point).to_physical(scale);
        let (x, y) = (position.x as usize, position.y as usize);
        let at = (y * shown.width() as usize + x) * 4;
        assert_eq!(shown.as_bytes()[at..at + 3], expected, "quarter {point:?}");
    }
}

fn check_wheel_anchor(ui: &AppWindow, point: (f32, f32), delta: f32) {
    let before = photo_position(ui, point);
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerMoved { position: before });
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position: before,
            delta_x: 0.,
            delta_y: delta,
        });
    let after = photo_position(ui, point);
    assert!(
        (before.x - after.x).abs() < 0.1 && (before.y - after.y).abs() < 0.1,
        "wheel must anchor the source detail: {before:?} -> {after:?}"
    );
}

/// How far the title bar moved the controls below it down.
fn top(ui: &AppWindow) -> f32 {
    if ui.window().is_fullscreen() { 0. } else { 20. }
}

/// Maximizes as the title bar does, which winit learns of only from Windows.
#[cfg(windows)]
fn maximize_natively(ui: &AppWindow) {
    use slint::winit_030::{
        WinitWindowAccessor,
        winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
    };
    #[link(name = "user32")]
    unsafe extern "system" {
        fn PostMessageW(window: isize, message: u32, wparam: usize, lparam: isize) -> i32;
    }
    const WM_SYSCOMMAND: u32 = 0x112;
    const SC_MAXIMIZE: usize = 0xF030;
    let window = ui
        .window()
        .with_winit_window(|window| match window.window_handle().unwrap().as_raw() {
            RawWindowHandle::Win32(handle) => handle.hwnd.get(),
            _ => unreachable!(),
        })
        .unwrap();
    unsafe { PostMessageW(window, WM_SYSCOMMAND, SC_MAXIMIZE, 0) };
}

/// Goes through Windows and winit, unlike `press_key`, because F11 is handled before Slint.
#[cfg(windows)]
fn press_native_f11(ui: &AppWindow, repeat: bool) {
    use slint::winit_030::{
        WinitWindowAccessor,
        winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
    };
    #[link(name = "user32")]
    unsafe extern "system" {
        fn PostMessageW(window: isize, message: u32, wparam: usize, lparam: isize) -> i32;
    }
    const WM_KEYDOWN: u32 = 0x100;
    const WM_KEYUP: u32 = 0x101;
    const VK_F11: usize = 0x7A;
    const SCAN_CODE: isize = 0x57 << 16;
    const WAS_DOWN: isize = 0x4000_0000;
    let window = ui
        .window()
        .with_winit_window(|window| match window.window_handle().unwrap().as_raw() {
            RawWindowHandle::Win32(handle) => handle.hwnd.get(),
            _ => unreachable!(),
        })
        .unwrap();
    unsafe {
        let held = if repeat { WAS_DOWN } else { 0 };
        PostMessageW(window, WM_KEYDOWN, VK_F11, 1 | SCAN_CODE | held);
        PostMessageW(window, WM_KEYUP, VK_F11, 1 | SCAN_CODE | 0xC000_0000);
    }
}

/// Goes through Windows and winit, because these buttons are handled before Slint.
#[cfg(windows)]
fn press_native_side_button(ui: &AppWindow, back: bool) {
    use slint::winit_030::{
        WinitWindowAccessor,
        winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
    };
    #[link(name = "user32")]
    unsafe extern "system" {
        fn PostMessageW(window: isize, message: u32, wparam: usize, lparam: isize) -> i32;
    }
    const WM_XBUTTONDOWN: u32 = 0x20B;
    const WM_XBUTTONUP: u32 = 0x20C;
    let window = ui
        .window()
        .with_winit_window(|window| match window.window_handle().unwrap().as_raw() {
            RawWindowHandle::Win32(handle) => handle.hwnd.get(),
            _ => unreachable!(),
        })
        .unwrap();
    let button = if back { 1 << 16 } else { 2 << 16 };
    unsafe {
        PostMessageW(window, WM_XBUTTONDOWN, button, 0);
        PostMessageW(window, WM_XBUTTONUP, button, 0);
    }
}

/// The picture shown while the graphics driver loads must not jump when the window takes over.
fn check_first_look(ui: &AppWindow) {
    let path = fixtures().join(ui.get_filename().as_str());
    let pixels =
        crate::decode::decode_photo(&path, false, &std::sync::atomic::AtomicBool::new(false));
    let pixels = pixels.unwrap().unwrap();
    let size = pixels.size;
    let shown = ui.window().take_snapshot().unwrap();
    let window = (shown.width(), shown.height());
    let scale = ui.window().scale_factor();
    let layout = first_look::Layout::new(window, scale, size);
    let expected = size.0 as f32 * ui.get_display_fit_scale() * scale;
    assert!(
        (layout.width - expected).abs() < 0.5,
        "{layout:?} {expected}"
    );
    let look = first_look::Look {
        pixels,
        size,
        preview: false,
    };
    let drawn = first_look::draw(&first_look::painters(), &look, window, scale);
    let rows = (104. * scale) as usize..(window.1 as f32 - 24. * scale) as usize;
    let width = window.0 as usize;
    // The buttons at the sides come later.
    let columns = (60. * scale) as usize..width - (60. * scale) as usize;
    let differing = rows
        .clone()
        .flat_map(|y| columns.clone().map(move |x| y * width + x))
        .filter(|&i| {
            let shown = shown.as_slice()[i];
            let drawn = [16, 8, 0].map(|shift| (drawn[i] >> shift) as u8);
            let differs = |(a, b): (u8, u8)| a.abs_diff(b) > 16;
            [shown.r, shown.g, shown.b]
                .into_iter()
                .zip(drawn)
                .any(differs)
        })
        .count();
    let share = differing as f32 / (rows.len() * columns.len()) as f32;
    assert!(
        share < 0.01,
        "{share} of the first look differs for {size:?}"
    );
}

pub(crate) fn press_key(ui: &AppWindow, text: slint::SharedString) {
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::KeyPressed { text: text.clone() });
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::KeyReleased { text });
}

/// How many previews were shown, because none stays long enough for a stage to see.
pub(crate) static PREVIEWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn photo_with_preview(size: (u32, u32), photo: [u8; 3], preview: [u8; 3]) -> Vec<u8> {
    use image::{ImageEncoder, codecs::jpeg::JpegEncoder};
    let encode = |(width, height), color, exif: Option<Vec<u8>>| {
        let mut bytes = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut bytes, 90);
        if let Some(exif) = exif {
            encoder.set_exif_metadata(exif).unwrap();
        }
        encoder
            .encode_image(&image::RgbImage::from_pixel(
                width,
                height,
                image::Rgb(color),
            ))
            .unwrap();
        bytes
    };
    let small = encode((160, 160 * size.1 / size.0), preview, None);
    let orientation = exif::Field {
        tag: exif::Tag::Orientation,
        ifd_num: exif::In::PRIMARY,
        value: exif::Value::Short(vec![1]),
    };
    let mut writer = exif::experimental::Writer::new();
    writer.push_field(&orientation);
    writer.set_jpeg(&small, exif::In::THUMBNAIL);
    let mut block = std::io::Cursor::new(Vec::new());
    writer.write(&mut block, true).unwrap();
    encode(size, photo, Some(block.into_inner()))
}

fn press_control(ui: &AppWindow, key: &str) {
    let control: slint::SharedString = slint::platform::Key::Control.into();
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::KeyPressed {
            text: control.clone(),
        });
    press_key(ui, key.into());
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::KeyReleased { text: control });
}

fn press_undo(ui: &AppWindow) {
    let control: slint::SharedString = slint::platform::Key::Control.into();
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::KeyPressed {
            text: control.clone(),
        });
    press_key(ui, "z".into());
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::KeyReleased { text: control });
}

fn replace_focused_text(ui: &AppWindow, text: &str) {
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::KeyPressed {
            text: slint::platform::Key::Control.into(),
        });
    press_key(ui, "a".into());
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::KeyReleased {
            text: slint::platform::Key::Control.into(),
        });
    press_key(ui, text.into());
}

fn drag_canvas_by(ui: &AppWindow, dx: f32, dy: f32) {
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    let width = size.width - side_width(ui);
    let start = slint::LogicalPosition::new(
        16. + width / 2.,
        (84. + top(&ui)) + (size.height - (108. + top(&ui)) - bar_height(ui)) / 2.,
    );
    let end = slint::LogicalPosition::new(start.x + dx, start.y + dy);
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerMoved { position: start });
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerPressed {
            position: start,
            button: slint::platform::PointerEventButton::Left,
        });
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerMoved { position: end });
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerReleased {
            position: end,
            button: slint::platform::PointerEventButton::Left,
        });
}

fn check_thumbnail_stability(ui: &AppWindow, action: impl FnOnce()) {
    let model = ui.get_thumbnails();
    let images: Vec<_> = model.iter().map(|thumb| thumb.image).collect();
    action();
    let after = ui.get_thumbnails();
    assert!(
        model == after,
        "switching photos must retain the thumbnail model"
    );
    assert_eq!(images.len(), after.row_count());
    for (row, image) in images.into_iter().enumerate() {
        let actual = after.row_data(row).unwrap().image;
        assert_eq!(
            actual.size(),
            image.size(),
            "thumbnail {row} changed dimensions during selection"
        );
        // Slint intentionally reports Image::default() != Image::default().
        if image.size().width > 0 {
            assert_eq!(
                actual, image,
                "thumbnail {row} was cleared/replaced during selection"
            );
        }
    }
}

/// Writes why a check failed into the result, which says that it runs until then.
pub(crate) fn report_failures() {
    std::fs::write("test-output/self-test.txt", "RUNNING\n").unwrap();
    let default_panic_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::fs::write("test-output/self-test.txt", format!("FAIL: {info}"));
        default_panic_hook(info);
        std::process::exit(1);
    }));
}

pub fn start(ui: &AppWindow, drop_event: opening::DropHandler) -> slint::Timer {
    report_failures();
    let timer = slint::Timer::default();
    let weak = ui.as_weak();
    let mut stage = 0;
    let mut scale_before_dock = 0.;
    let mut source_bytes = Vec::new();
    let mut undo_step = 0;
    let hold = slint::Timer::default();
    let waited = std::rc::Rc::new(std::cell::Cell::new(0));
    let started = std::time::Instant::now();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(300), move || {
        // Linux draws without a graphics card here.
        let limit = Duration::from_secs(if cfg!(windows) { 150 } else { 300 });
        assert!(started.elapsed() < limit, "self-test timed out at stage {stage}");
        let ui = weak.upgrade().unwrap();
        if ui.get_loading() || ui.get_picking() || ui.get_edit_busy() || ui.get_deleting() || ui.get_copying() || ui.get_filing() || (stage < 42 && ui.get_total() == 0) { return; }
        let size = ui.window().size().to_logical(ui.window().scale_factor());
        let move_pointer = |x, y| ui.window().dispatch_event(slint::platform::WindowEvent::PointerMoved { position: slint::LogicalPosition::new(x, y) });
        let click=|x,y| {
            let position=slint::LogicalPosition::new(x,y);
            move_pointer(x,y);
            ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position,button:slint::platform::PointerEventButton::Left});
            ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position,button:slint::platform::PointerEventButton::Left});
        };
        let right_click=|x,y| {
            let position=slint::LogicalPosition::new(x,y);
            move_pointer(x,y);
            ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position,button:slint::platform::PointerEventButton::Right});
            ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position,button:slint::platform::PointerEventButton::Right});
        };
        let open_tab=|tab:i32| {
            let left=((size.width-222.)/2.).max(259.).min(size.width-605.);
            click(left+41.+70.*tab as f32,44.+top(&ui));
            assert_eq!(ui.get_edit_tab(),tab);
        };
        // A tool this far from the middle of the bar.
        let click_tool=|along:f32| click(size.width/2.+along,size.height-72.);
        // The number of an adjustment, counted from the top.
        let entry=|row:f32| (size.width-95.,108.+top(&ui)+row*57.);
        let click_entry=|row:f32| {let place=entry(row);click(place.0,place.1);};
        // The number beside the straightening slider.
        let click_degrees=|| click((size.width-456.)/2.+16.+378.-29.,size.height-141.);
        let palette=((size.width/2.-18.).min(size.width-618.),size.height-436.);
        let drag_photo=|from:(f32,f32),to:(f32,f32)| {
            let width=ui.get_image_width() as f32*ui.get_display_scale();
            let height=ui.get_image_height() as f32*ui.get_display_scale();
            let origin=(16.+(size.width-side_width(&ui)-width)/2.+ui.get_pan_x(),
                        (84.+top(&ui))+(size.height-(108.+top(&ui))-bar_height(&ui)-height)/2.+ui.get_pan_y());
            let start=slint::LogicalPosition::new(origin.0+from.0*width,origin.1+from.1*height);
            let end=slint::LogicalPosition::new(origin.0+to.0*width,origin.1+to.1*height);
            move_pointer(start.x,start.y);
            let cursor=ui.get_canvas_cursor();
            ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position:start,button:slint::platform::PointerEventButton::Left});
            move_pointer(end.x,end.y);
            assert_eq!(ui.get_canvas_cursor(),cursor,"drag cursor must remain stable while the preview renders");
            ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position:end,button:slint::platform::PointerEventButton::Left});
        };
        match stage {
            0 => {
                // Wait for the first two thumbnails so this catches the original clear-and-reload bug.
                if (0..2).any(|row| ui.get_thumbnails().row_data(row).is_none_or(|t| t.image.size().width == 0)) { return; }
                assert_eq!(ui.get_image_width(), 1400);
                assert_eq!(ui.get_total(), 15);
                assert!(ui.get_backdrop().size().width > 0);
                snapshot(&ui, "viewer"); check_first_look(&ui);
                check_thumbnail_stability(&ui, || ui.invoke_navigate(1));
            }
            1 => {
                assert_eq!(ui.get_current(), 1);
                assert_eq!((ui.get_image_width(), ui.get_image_height()), (600, 900)); check_first_look(&ui);
                ui.set_fit(false); ui.set_zoom(1.5); ui.set_pan_x(40.); ui.set_pan_y(20.);
            }
            2 => { snapshot(&ui, "zoom"); ui.invoke_reset_view(); assert!(ui.get_fit()); assert_eq!(ui.get_pan_x(), 0.); ui.invoke_navigate(1); }
            3 => {
                assert!(ui.get_status().contains("無法讀取"));
                assert_eq!(ui.get_image_width(), 0);
                check_thumbnail_stability(&ui, || {
                    ui.invoke_select_photo(0); ui.invoke_select_photo(1); ui.invoke_select_photo(0);
                });
            }
            4 => {
                assert_eq!(ui.get_current(), 0);
                assert_eq!(ui.get_image_width(), 1400);
                ui.window().set_size(slint::LogicalSize::new(800., 520.));
            }
            5 => {
                assert_photo_cursor(&ui,(0.5,0.5),"BuiltIn(Default)");
                snapshot(&ui, "compact"); check_first_look(&ui); ui.invoke_navigate(-1); assert_eq!(ui.get_current(), 0);
            }
            6 => {
                assert!(!ui.get_dock_visible(), "dock must start hidden");
                scale_before_dock = ui.get_display_scale();
                // The lowest pixels resize the window.
                move_pointer(size.width / 2., size.height - 10.);
            }
            7 => {
                assert!(ui.get_dock_visible(), "bottom edge should reveal dock");
                assert_eq!(ui.get_display_scale(), scale_before_dock, "dock must not shrink photo");
                snapshot(&ui, "dock-open");
                move_pointer(size.width / 2. - 190., size.height - 64.);
            }
            8 | 9 => { assert!(ui.get_dock_visible(), "hovering thumbnails must keep dock open"); }
            10 => {
                assert!(ui.get_dock_visible(), "dock must stay open beyond the hide delay");
                let position = slint::LogicalPosition::new(size.width / 2. - 190., size.height - 64.);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed { position, button: slint::platform::PointerEventButton::Left });
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased { position, button: slint::platform::PointerEventButton::Left });
            }
            11 => {
                assert_eq!(ui.get_current(), 1, "pointer click must select second thumbnail");
                assert!(ui.get_dock_visible(), "selecting a photo must not dismiss dock");
                check_thumbnail_stability(&ui, || ui.invoke_select_photo(0));
            }
            12 => { move_pointer(size.width / 2., size.height / 2.); }
            13 => { assert!(ui.get_dock_visible(), "dock should allow time to re-enter"); }
            14 => {}
            15 => {
                assert!(!ui.get_dock_visible(), "dock must hide after leaving");
                assert_eq!(ui.get_display_scale(), scale_before_dock);
                snapshot(&ui, "dock-hidden");
                // The lowest pixels resize the window.
                move_pointer(size.width / 2., size.height - 10.);
            }
            16 => {
                assert!(ui.get_dock_visible());
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerExited);
            }
            17 | 18 => {}
            19 => { assert!(!ui.get_dock_visible(), "leaving the window must also hide dock"); }
            20 => {move_pointer(size.width/2.,size.height-10.);}
            21 => {click(size.width/2.+288.,size.height-64.);}
            22 => {
                assert_eq!(ui.get_current(),8,"rightmost thumbnail must select photo 9");
                assert!(ui.get_thumbnails().iter().any(|t|t.index==9),"edge selection must expose the next photo");
                snapshot(&ui,"dock-edge");
                click(size.width/2.+352.,size.height-64.);
            }
            23 => {
                assert_eq!(ui.get_current(),9,"dock next button must advance without leaving the dock");
                let last=ui.get_thumbnails().iter().last().unwrap().index;
                ui.invoke_select_photo(last);
            }
            24 => {
                let last=ui.get_thumbnails().iter().last().unwrap().index;
                ui.invoke_select_photo(last);
            }
            25 => {
                assert_eq!(ui.get_current(),14,"repeated edge selections must reach the final photo");
                click(size.width/2.+352.,size.height-64.);
                assert_eq!(ui.get_current(),14,"next button must stop at the actual final photo");
                let first=ui.get_thumbnails().row_data(0).unwrap().index;
                ui.invoke_select_photo(first);
                assert!(ui.get_thumbnails().row_data(0).unwrap().index<first,"left edge must expose earlier photos");
                ui.invoke_select_photo(0);
                move_pointer(size.width/2.,size.height/2.);
            }
            26 => {
                source_bytes=std::fs::read("test-output/自動測試 相片/01-landscape.jpg").unwrap();
                ui.window().set_size(slint::LogicalSize::new(1120.,760.));
                ui.invoke_enter_editor();
            }
            27 => {
                assert!(ui.get_editing());assert!(!ui.get_edit_dirty());assert!(!ui.get_dock_visible());
                assert_photo_cursor(&ui,(0.5,0.5),"BuiltIn(Default)");
                ui.set_space_pan(true);
                assert_photo_cursor(&ui,(0.5,0.5),"BuiltIn(Default)");
                ui.set_space_pan(false);
                snapshot(&ui,"editor-geometry");ui.invoke_edit_action(EditAction::Rotate);
                assert_photo_cursor(&ui,(0.5,0.5),"BuiltIn(Progress)");
            }
            28 => {assert_eq!((ui.get_image_width(),ui.get_image_height()),(900,1400));ui.invoke_edit_action(EditAction::Undo);}
            29 => {
                assert_eq!(ui.get_image_width(),1400);assert!(!ui.get_edit_dirty());
                ui.invoke_edit_action(EditAction::StartCrop);
                check_crop_cursors(&ui);
                ui.set_fit(false);ui.set_zoom(0.4);
                check_crop_cursors(&ui);
                ui.invoke_reset_view();
                let w=ui.get_image_width() as f32*ui.get_display_scale();
                let h=ui.get_image_height() as f32*ui.get_display_scale();
                let x=16.+(size.width-side_width(&ui)-w)/2.;
                let y=(84.+top(&ui))+(size.height-(108.+top(&ui))-bar_height(&ui)-h)/2.;
                let a=slint::LogicalPosition::new(x+0.05*w,y+0.05*h);
                let b=slint::LogicalPosition::new(x+0.85*w,y+0.85*h);
                move_pointer(a.x,a.y);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position:a,button:slint::platform::PointerEventButton::Left});
                move_pointer(b.x,b.y);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position:b,button:slint::platform::PointerEventButton::Left});
                assert_eq!((ui.get_image_width(),ui.get_image_height()),(1400,900),"dragging a crop must not apply it");
                let weak=ui.as_weak();
                slint::Timer::single_shot(Duration::from_millis(180),move || {
                    let ui=weak.upgrade().unwrap();
                    snapshot(&ui,"editor-crop-pending");
                    ui.invoke_edit_action(EditAction::ApplyCrop);
                });
            }
            30 => {assert_eq!((ui.get_image_width(),ui.get_image_height()),(1120,720));ui.invoke_edit_action(EditAction::Undo);}
            31 => {
                ui.set_edit_tab(1);
                for value in [5.,10.,20.] {ui.set_brightness(value);ui.invoke_adjust_preview();}
                assert!(ui.get_edit_busy());
            }
            32 => {
                assert!(ui.get_edit_dirty());
                let source=read_image(Path::new("test-output/自動測試 相片/01-landscape.jpg")).unwrap().into_rgba8();
                let expected=editing::render(&source,&[editing::Edit::Adjust(editing::Adjustment {brightness:20,..Default::default()})]).unwrap();
                assert_eq!(ui.get_photo().to_rgba8().unwrap().as_bytes(),expected.as_raw(),"latest slider value must render while previous work is busy");
                snapshot(&ui,"editor-adjust");ui.invoke_edit_action(EditAction::Undo);
            }
            33 => {assert!(!ui.get_edit_dirty());assert!(ui.get_can_redo());ui.invoke_edit_action(EditAction::Redo);}
            34 => {ui.window().set_size(slint::LogicalSize::new(880.,660.));}
            35 => {snapshot(&ui,"editor-compact");ui.invoke_save_edit();}
            36 => {
                assert!(!ui.get_edit_dirty(),"successful export must mark current history as saved");
                assert!(ui.get_status().starts_with("已儲存"),"{}",ui.get_status());
                let out=image::open(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                assert_eq!((out.width(),out.height()),(1400,900));
                assert_eq!(std::fs::read("test-output/自動測試 相片/01-landscape.jpg").unwrap(),source_bytes,"export must not modify the original");
                ui.invoke_edit_action(EditAction::Rotate);
            }
            37 => {ui.invoke_leave_editor();assert!(ui.get_confirm_discard());snapshot(&ui,"editor-discard");ui.set_restarting(true);ui.invoke_confirm_leave(false);assert!(ui.get_editing()&&!ui.get_restarting());ui.invoke_edit_action(EditAction::StartCrop);}
            // Saving from the question keeps the crop that was still open, and leaves.
            38 => {
                std::fs::remove_file(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                ui.invoke_leave_editor();assert!(ui.get_confirm_discard());ui.invoke_save_and_leave();assert!(ui.get_editing());
            }
            39 => {
                assert!(!ui.get_editing()&&!ui.get_confirm_discard());
                assert!(ui.get_toast_message().starts_with("已儲存："),"{}",ui.get_toast_message());
                let out=image::open(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                assert_eq!((out.width(),out.height()),(720,1120));
                assert_eq!((ui.get_image_width(),ui.get_image_height()),(1400,900));}
            40 => {ui.window().set_size(slint::LogicalSize::new(800.,520.));}
            41 => {
                ui.set_total(0); ui.set_current(-1); ui.set_photo(slint::Image::default()); ui.set_backdrop(slint::Image::default());
                ui.set_image_width(0); ui.set_image_height(0);
                ui.set_filename("Glint".into()); ui.set_folder_label("".into());
                // Said above the button, and the line below it stays.
                ui.set_status("無法開啟：測試".into());
                snapshot(&ui,"start-notice");
                ui.set_status("".into());
                // With the keys: the main button, then the settings, whose first control follows.
                shown_at(&ui,0.5,0.5);
                for _ in 0..2 {press_key(&ui,slint::platform::Key::Tab.into());}
                assert!(ui.global::<crate::Keyboard>().get_on());
                press_key(&ui,slint::platform::Key::Return.into());
                assert!(ui.get_settings_open(),"Enter presses the button that Tab reached");
                snapshot(&ui,"start-settings-keyboard");
                let language=ui.get_language();
                press_key(&ui,slint::platform::Key::Tab.into());
                press_key(&ui,slint::platform::Key::Tab.into());
                press_key(&ui,slint::platform::Key::Return.into());
                assert!(ui.get_language()==2&&ui.get_settings_open(),"the third language");
                // New words make the strip anew, and the keyboard stays where it was.
                snapshot(&ui,"start-settings-english");
                press_key(&ui,slint::platform::Key::Backtab.into());
                press_key(&ui,slint::platform::Key::Return.into());
                assert_eq!(ui.get_language(),1,"the one before it");
                snapshot(&ui,"start-settings-chinese");
                // After a click the keys belong to the viewer again.
                click(size.width-18.-20.-30.,18.+top(&ui)+14.+32.+20.+2.*40.);
                assert!(!ui.global::<crate::Keyboard>().get_on());
                ui.set_wheel_browses(false);
                ui.set_language(language);
                ui.invoke_settings_changed();
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_settings_open()&&!ui.global::<crate::Keyboard>().get_on());
            }
            42 => {
                snapshot(&ui, "empty");
                assert!(ui.get_start_shown());
                // The night at the top, and the sun clear of the card in the smallest window.
                let near=|(x,y):(f32,f32),color:[u8;3]| shown_at(&ui,x,y).iter().zip(color).all(|(&a,b)| a.abs_diff(b)<=6);
                assert!(near((0.5,0.01),[14,47,117]),"{:?}",shown_at(&ui,0.5,0.01));
                assert!(near((0.8,0.75),[255,229,154]),"{:?}",shown_at(&ui,0.8,0.75));
                // The card is above the space where a photo is dragged.
                click(size.width/2.+107.,size.height/2.-13.);
                assert!(ui.get_settings_open(),"the settings button of the card");
                ui.set_settings_open(false);
                move_pointer(size.width/2.,60.);
                // The folders opened last, of which this test opened one.
                let list=crate::window_state::settings_file("folders.txt").unwrap();
                let saved=|| std::fs::read_to_string(&list).unwrap_or_default();
                let opened=saved();
                assert!(opened.lines().count()==1&&opened.trim_end().ends_with("自動測試 相片"),"{opened}");
                std::fs::write(&list,format!("C:\\沒有這個資料夾\n{opened}D:\\\n")).unwrap();
                crate::recent::show(&ui);
                snapshot(&ui,"recent-folders");
                let row=|index:f32| size.height/2.-(32.+42.+30.+57.+3.*40.+14.)/2.+32.+42.+30.+57.+index*40.+20.;
                assert!(near((0.9,0.75),[255,229,154]),"the sun is beside the longer card: {:?}",shown_at(&ui,0.9,0.75));
                let all=saved();
                click(size.width/2.+125.,row(0.));
                assert_eq!(saved(),format!("{opened}D:\\\n"));
                assert_eq!(ui.get_recent_folders().row_count(),2);
                assert!(!ui.get_picking(),"the cross does not open the folder");
                snapshot(&ui,"recent-folder-removed");
                assert!(ui.get_toast_undoable());
                press_undo(&ui);
                assert!(saved()==all&&ui.get_recent_folders().row_count()==3&&!ui.get_toast_undoable());
                // The same with the keys: the two buttons, the folder and its cross.
                for _ in 0..4 {press_key(&ui,slint::platform::Key::Tab.into());}
                snapshot(&ui,"recent-folders-keyboard");
                press_key(&ui,slint::platform::Key::Return.into());
                assert_eq!(saved(),format!("{opened}D:\\\n"));
                press_undo(&ui);
                assert_eq!(saved(),all);
                // The whole list goes from the settings, which ask once more. A right-click leads there.
                right_click(60.,300.);
                snapshot(&ui,"start-menu");
                click(120.,300.+8.+75.+2.*9.);
                assert!(ui.get_settings_open(),"the last line of the menu");
                let clear=|| click(size.width-18.-20.-25.,18.+top(&ui)+14.+32.+5.*40.+20.);
                clear();
                snapshot(&ui,"folder-history");
                assert!(saved()==all&&ui.get_settings_open());
                // Even one that is no text.
                std::fs::write(&list,b"\xa4\xa4\n").unwrap();
                clear();
                assert!(!list.exists()&&ui.get_recent_folders().row_count()==0);
                assert!(ui.get_toast_message()=="資料夾紀錄已清除");
                assert!(ui.get_status().is_empty());
                ui.set_settings_open(false);
                // A click opens a folder.
                std::fs::write(&list,&opened).unwrap();
                crate::recent::show(&ui);
                click(size.width/2.,size.height/2.-(32.+42.+30.+57.+40.+14.)/2.+32.+42.+30.+57.+20.);
                assert!(ui.get_picking());
                move_pointer(size.width/2.,60.);
            },
            43 => {
                use slint::winit_030::winit::event::WindowEvent::*;
                assert!(ui.get_total()==15&&!ui.get_start_shown(),"the folder of the list");
                let path=PathBuf::from("test-output/自動測試 相片/02-portrait.png");
                drop_event(&HoveredFile(path.clone()));assert!(ui.get_dragging_file());
                snapshot(&ui,"drop-hover");
                drop_event(&HoveredFileCancelled);assert!(!ui.get_dragging_file());
                drop_event(&DroppedFile(path));assert!(!ui.get_dragging_file());
            }
            44 => {
                assert_eq!(ui.get_current(),1);assert_eq!(ui.get_total(),15);assert!(!ui.get_start_shown());
                assert_eq!((ui.get_image_width(),ui.get_image_height()),(600,900));
                assert!(ui.get_filename().ends_with("02-portrait.png"));
                assert_eq!(ui.get_thumbnails().row_count(),9);
                ui.invoke_navigate(-1);
            }
            45 => {
                assert_eq!(ui.get_image_width(),1400);
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("test-output/自動測試 相片/03-corrupt.jpg")));
            }
            46 => {
                assert_eq!(ui.get_image_width(),0);assert!(ui.get_status().contains("無法讀取"));
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("Cargo.toml")));
            }
            47 => {
                assert!(ui.get_status().contains("目前支援"));
                assert_eq!(ui.get_current(),2,"unsupported drops must retain the current album");
                for file in ["01-landscape.jpg","02-portrait.png"] {
                    drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("test-output/自動測試 相片").join(file)));
                }
            }
            48 => {assert_eq!(ui.get_current(),1,"latest rapid drop must win");assert_eq!(ui.get_image_width(),600);ui.invoke_enter_editor();}
            49 => {ui.invoke_edit_action(EditAction::Rotate);}
            50 => {
                assert!(ui.get_edit_dirty());
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("test-output/自動測試 相片/01-landscape.jpg")));
                assert!(ui.get_editing());assert!(ui.get_edit_dirty());assert_eq!(ui.get_current(),1);
                assert!(ui.get_toast_message().contains("請先退出編輯"));
                ui.invoke_leave_editor();ui.invoke_confirm_leave(true);
            }
            51 => {
                assert!(!ui.get_editing());assert_eq!(ui.get_image_width(),600);
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("test-output/自動測試 相片")));
            }
            52 => {assert_eq!(ui.get_current(),0);assert_eq!(ui.get_image_width(),1400);snapshot(&ui,"drop-opened");}
            53 => {ui.window().set_size(slint::LogicalSize::new(1120.,760.));ui.invoke_enter_editor();}
            54 => {
                ui.invoke_edit_action(EditAction::StartCrop);
                ui.set_crop_ratio(2);ui.invoke_crop_ratio_changed();
                assert!((ui.get_crop_w()*1400.-ui.get_crop_h()*900.).abs()<1.);
                let old=(ui.get_crop_x(),ui.get_crop_y());
                drag_photo((0.5,0.5),(0.55,0.55));
                assert!(ui.get_crop_x()>old.0 && ui.get_crop_y()>old.1,"crop interior drag must move its rectangle");
                snapshot(&ui,"crop-square");
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:"b".into()});
                assert!(ui.get_showing_original(),"a crop that is not applied yet can be compared too");
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:"b".into()});
                assert!(!ui.get_comparing()&&ui.get_crop_active());
                ui.invoke_edit_action(EditAction::CancelCrop);
                assert!(!ui.get_crop_active());assert!(!ui.get_edit_dirty());
                assert_eq!((ui.get_image_width(),ui.get_image_height()),(1400,900));
            }
            55 => {
                ui.invoke_edit_action(EditAction::StartCrop);let original=(ui.get_crop_x(),ui.get_crop_y(),ui.get_crop_w(),ui.get_crop_h());
                ui.invoke_edit_pointer(0,0.5,0.5);ui.invoke_edit_pointer(1,0.6,0.6);
                assert!(ui.get_gesture_active());ui.invoke_edit_pointer(3,0.,0.);
                assert!(!ui.get_gesture_active());assert_eq!((ui.get_crop_x(),ui.get_crop_y(),ui.get_crop_w(),ui.get_crop_h()),original);
                ui.invoke_edit_action(EditAction::CancelCrop);assert!(!ui.get_edit_dirty());ui.invoke_leave_editor();
            }
            56 => {ui.window().set_size(slint::LogicalSize::new(880.,660.));ui.invoke_enter_editor();}
            57 => {ui.invoke_edit_action(EditAction::StartCrop);}
            58 => {
                click(size.width/2.-154.,size.height-141.);
                assert_eq!(ui.get_crop_ratio(),2,"ratio button must select square");
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Return.into()});
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Return.into()});
            }
            59 => {assert!(!ui.get_crop_active());assert_eq!((ui.get_image_width(),ui.get_image_height()),(720,720));ui.invoke_edit_action(EditAction::Undo);}
            60 => {ui.invoke_edit_action(EditAction::StartCrop);}
            61 => {
                click(size.width/2.-154.,size.height-141.);
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Escape.into()});
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Escape.into()});
                assert!(!ui.get_crop_active());assert_eq!((ui.get_image_width(),ui.get_image_height()),(1400,900));
            }
            62 => {ui.invoke_leave_editor();}
            63 => {
                assert!(!ui.get_editing()); ui.window().set_size(slint::LogicalSize::new(800.,660.)); ui.invoke_reset_view();
                drag_canvas_by(&ui, 100., 80.);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.),"fit photo must stay centered");
            }
            64 => {
                ui.set_fit(false); ui.set_zoom(0.58);
                assert!(ui.get_pan_limit_x()>0.); assert_eq!(ui.get_pan_limit_y(),0.);
                assert_photo_cursor(&ui,(0.5,0.5),"BuiltIn(Grab)");
                drag_canvas_by(&ui,400.,200.);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(ui.get_pan_limit_x(),0.),"only overflowing horizontal axis may pan");
            }
            65 => {
                drag_canvas_by(&ui,-400.,-200.);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(-ui.get_pan_limit_x(),0.));
                ui.set_zoom(2.); drag_canvas_by(&ui,4000.,4000.);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(ui.get_pan_limit_x(),ui.get_pan_limit_y()),"pan must stop at image edges");
                ui.set_zoom(0.25);
            }
            66 => {
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.),"zooming out must recenter both axes");
                ui.set_zoom(1.); drag_canvas_by(&ui,4000.,4000.);
                ui.window().set_size(slint::LogicalSize::new(2000.,1600.));
            }
            67 => {
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.),"enlarging the viewport must recenter a fitting photo");
                ui.window().set_size(slint::LogicalSize::new(800.,660.)); ui.invoke_select_photo(1);
            }
            68 => {
                // GNOME moved the window into the corner, because it was larger than the screen.
                if cfg!(target_os="linux") {ui.window().set_position(slint::PhysicalPosition::new(130,90));}
                ui.set_fit(false); ui.set_zoom(0.8);
                assert_eq!(ui.get_pan_limit_x(),0.); assert!(ui.get_pan_limit_y()>0.);
                drag_canvas_by(&ui,200.,200.);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,ui.get_pan_limit_y()),"portrait must remain horizontally centered");
                ui.invoke_reset_view();
            }
            69 => {assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.)); ui.invoke_select_photo(3);}
            70 => {
                assert_eq!(ui.get_image_width(),80); drag_canvas_by(&ui,200.,200.);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.),"small images must stay centered");
                ui.invoke_select_photo(0);
            }
            71 => {ui.invoke_enter_editor();}
            72 => {
                ui.set_space_pan(true); drag_canvas_by(&ui,100.,80.); ui.set_space_pan(false);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.));
                assert!(!ui.get_edit_dirty(),"space-drag on a fitting image must not change the document");
                ui.invoke_leave_editor();
            }
            73 => {assert!(!ui.get_editing());}
            74 => {
                let expected=ui.invoke_next_zoom(ui.get_display_scale(),1);
                click(size.width-210.,44.+top(&ui));
                assert_eq!(ui.get_zoom(),expected); assert!(!ui.get_fit());
                click(size.width-350.,44.+top(&ui));
                assert_eq!(ui.get_zoom(),ui.invoke_next_zoom(expected,-1));
            }
            75 => {click(size.width-151.,44.+top(&ui));}
            76 => {snapshot(&ui,"zoom-menu-compact");click(size.width-200.,140.+top(&ui));}
            77 => {
                assert_eq!(ui.get_zoom(),1.,"100% preset must select actual size");
                press_key(&ui,"+".into()); assert_eq!(ui.get_zoom(),1.5,"preset selection must restore keyboard shortcuts");
                click(size.width-151.,44.+top(&ui));
            }
            78 => {replace_focused_text(&ui,"62.5");press_key(&ui,slint::platform::Key::Return.into());}
            79 => {
                assert_eq!(ui.get_zoom(),0.625,"custom fractional percentage must apply");
                click(size.width-151.,44.+top(&ui));
            }
            80 => {
                replace_focused_text(&ui,"0");press_key(&ui,slint::platform::Key::Return.into());
                assert_eq!(ui.get_zoom(),0.625,"invalid input must preserve the zoom");
                snapshot(&ui,"zoom-invalid");
                press_key(&ui,slint::platform::Key::Escape.into());press_key(&ui,"+".into());
            }
            81 => {
                assert_eq!(ui.get_zoom(),0.75,"Escape must close the popup and restore shortcuts");
                click(size.width-151.,44.+top(&ui));
            }
            82 => {click(300.,400.);press_key(&ui,"-".into());}
            83 => {
                assert_eq!(ui.get_zoom(),0.5,"outside dismissal must restore shortcuts");
                click(size.width-67.,44.+top(&ui));assert!(ui.get_fit());
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.));
                ui.set_fit(false);ui.set_zoom(16.);click(size.width-210.,44.+top(&ui));assert_eq!(ui.get_zoom(),16.);
                click(size.width-151.,44.+top(&ui));
            }
            84 => {click(size.width-200.,100.+top(&ui));}
            85 => {
                assert_eq!(ui.get_zoom(),0.25,"fractional preset must not use integer division");
                ui.set_zoom(0.02);click(size.width-350.,44.+top(&ui));assert_eq!(ui.get_zoom(),0.02);
                ui.invoke_reset_view();ui.window().set_size(slint::LogicalSize::new(1120.,760.));
            }
            86 => {snapshot(&ui,"zoom-toolbar");click(size.width-151.,44.+top(&ui));}
            87 => {snapshot(&ui,"zoom-menu");press_key(&ui,slint::platform::Key::Escape.into());ui.invoke_enter_editor();}
            88 => {click(size.width-151.,44.+top(&ui));}
            89 => {replace_focused_text(&ui,"125");press_key(&ui,slint::platform::Key::Return.into());}
            90 => {
                assert_eq!(ui.get_zoom(),1.25);assert!(!ui.get_edit_dirty());ui.invoke_leave_editor();
            }
            91 => {assert!(!ui.get_editing());}
            92 => {
                ui.set_fit(false);ui.set_zoom(2.);ui.set_pan_x(100.);ui.set_pan_y(-40.);
                check_wheel_anchor(&ui,(0.55,0.45),120.);
                check_wheel_anchor(&ui,(0.55,0.45),-120.);
                assert!((ui.get_zoom()-2.).abs()<0.001);
                ui.invoke_enter_editor();
            }
            93 => {
                ui.set_fit(false);ui.set_zoom(2.);ui.set_pan_x(-80.);ui.set_pan_y(50.);
                check_wheel_anchor(&ui,(0.55,0.45),120.);
                check_wheel_anchor(&ui,(0.55,0.45),-120.);
                ui.invoke_leave_editor();
            }
            94 => {ui.window().set_size(slint::LogicalSize::new(880.,660.));ui.invoke_select_photo(1);}
            95 => {
                ui.set_fit(false);ui.set_zoom(0.8);
                check_wheel_anchor(&ui,(0.5,0.6),120.);
                assert_eq!(ui.get_pan_x(),0.,"fitting axis must remain centered");
                ui.invoke_reset_view();ui.invoke_select_photo(0);
            }
            96 => {
                ui.set_fit(false);ui.set_zoom(0.02);check_wheel_anchor(&ui,(0.5,0.5),-120.);
                assert_eq!(ui.get_zoom(),0.02);assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.));
                ui.set_zoom(16.);check_wheel_anchor(&ui,(0.5,0.5),120.);assert_eq!(ui.get_zoom(),16.);
                ui.invoke_reset_view();
            }
            97 => {
                ui.set_fit(false);ui.set_zoom(2.);ui.set_pan_x(100.);ui.set_pan_y(-40.);
                let center=(0.5-ui.get_pan_x()/(ui.get_image_width() as f32*ui.get_display_scale()),
                    0.5-ui.get_pan_y()/(ui.get_image_height() as f32*ui.get_display_scale()));
                let before=photo_position(&ui,center);
                let start=slint::LogicalPosition::new(size.width-264.,44.+top(&ui));
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerMoved {position:start});
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position:start,button:slint::platform::PointerEventButton::Left});
                let end=slint::LogicalPosition::new(size.width-250.,44.+top(&ui));
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerMoved {position:end});
                let during=ui.get_zoom();assert!(during>2.,"dragging the slider must update the photo immediately");
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position:end,button:slint::platform::PointerEventButton::Left});
                assert_eq!(during,ui.get_zoom());assert!(!ui.get_fit());
                let after=photo_position(&ui,center);
                assert!((before.x-after.x).abs()<0.1 && (before.y-after.y).abs()<0.1,"slider must retain the viewed center");
                press_key(&ui,slint::platform::Key::Home.into());assert!((ui.get_zoom()-0.02).abs()<0.001);
                press_key(&ui,slint::platform::Key::End.into());assert!((ui.get_zoom()-16.).abs()<0.001);
                press_key(&ui,"0".into());assert!(ui.get_fit(),"viewer shortcuts must work after slider focus");
                snapshot(&ui,"zoom-slider");
            }
            98 => {
                assert!((ui.get_display_slider_position()-ui.invoke_zoom_slider_position(ui.get_display_scale())).abs()<0.001,"Fit must resynchronize the thumb");
                ui.set_fit(false);ui.set_zoom(0.5);
            }
            99 => {
                assert!((ui.get_display_slider_position()-ui.invoke_zoom_slider_position(0.5)).abs()<0.001,"external zoom changes must resynchronize the thumb");
                click(size.width-264.,44.+top(&ui));
                let expected=ui.invoke_next_zoom(ui.get_zoom(),1);
                press_key(&ui,"+".into());assert_eq!(ui.get_zoom(),expected,"plus must work after slider focus");
                ui.invoke_navigate(1);
            }
            100 => {
                assert!((ui.get_display_slider_position()-ui.invoke_zoom_slider_position(ui.get_display_scale())).abs()<0.001,"new photos must resynchronize the thumb");
                ui.invoke_navigate(-1);
            }
            101 => {
                click(size.width-350.,44.+top(&ui));
                // The five buttons of the toolbar, the one for smaller and the slider.
                for _ in 0..7 {press_key(&ui,slint::platform::Key::Tab.into());}
                press_key(&ui,slint::platform::Key::Home.into());
                assert!((ui.get_zoom()-0.02).abs()<0.001,"Tab must reach the slider without an invisible stop");
                let current=ui.get_current();
                press_key(&ui,slint::platform::Key::RightArrow.into());
                assert_eq!(ui.get_current(),current,"slider arrow keys must not navigate photos");
                assert!(ui.get_zoom()>0.02);ui.invoke_reset_view();
            }
            102 => {ui.invoke_enter_editor();}
            103 => {ui.set_edit_tab(1);ui.set_brightness(20.);ui.invoke_adjust_preview();}
            104 => {
                let frame=ui.window().take_snapshot().unwrap();
                let dpi=ui.window().scale_factor();
                let point=((size.width-245.)*dpi,(size.height-74.)*dpi);
                let offset=((point.1 as usize)*frame.width() as usize+point.0 as usize)*4;
                let reference=frame.as_bytes()[offset..offset+4].to_vec();
                let photo=ui.get_photo();
                ui.set_edit_busy(true);
                let weak=ui.as_weak();
                slint::Timer::single_shot(Duration::from_millis(180),move || {
                    let ui=weak.upgrade().unwrap();
                    let frame=ui.window().take_snapshot().unwrap();
                    assert_eq!(&frame.as_bytes()[offset..offset+4],reference.as_slice(),"preview work must not flash save controls");
                    assert_eq!(ui.get_photo(),photo,"preview work must retain the displayed image");
                    ui.set_edit_busy(false);
                });
            }
            105 => {
                std::fs::remove_file(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                ui.set_brightness(30.);ui.invoke_adjust_preview();ui.set_brightness(40.);ui.invoke_adjust_preview();
                assert!(ui.get_edit_busy());assert!(!ui.get_edit_locked());ui.invoke_save_edit();assert!(ui.get_edit_locked());
            }
            106 => {
                assert!(!ui.get_edit_dirty());assert!(!ui.get_edit_locked());
                let source=read_image(Path::new("test-output/自動測試 相片/01-landscape.jpg")).unwrap().into_rgba8();
                let expected=editing::render(&source,&[editing::Edit::Adjust(editing::Adjustment {brightness:40,..Default::default()})]).unwrap();
                assert_eq!(ui.get_photo().to_rgba8().unwrap().as_bytes(),expected.as_raw(),"final preview must precede save completion");
                let saved=image::open(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap().into_rgba8();
                assert_eq!(saved,expected,"save during preview must export the latest adjustment");
                let exif=photo_info::read_exif(Path::new(&format!("test-output/editor-integration-{}.png",std::process::id()))).unwrap();
                assert!(exif.get_field(exif::Tag::Model,exif::In::PRIMARY).is_some(),"a copy must keep the camera details");
                ui.invoke_leave_editor();
            }
            107 => {assert!(!ui.get_editing());}
            108 => {ui.invoke_enter_editor();}
            109 => {
                ui.invoke_edit_action(EditAction::FlipHorizontal);assert!(ui.get_edit_locked(),"same-size flips must lock geometry until rendered");
                ui.invoke_edit_pointer(0,0.2,0.2);assert!(!ui.get_gesture_active(),"pending geometry must reject canvas gestures");
            }
            110 => {assert!(!ui.get_edit_locked());ui.invoke_edit_action(EditAction::Undo);assert!(ui.get_edit_locked());}
            111 => {assert!(!ui.get_edit_dirty());ui.invoke_leave_editor();}
            112 => {assert!(!ui.get_editing());}
            113 => {
                assert_eq!(photo_info::EXIF_READS.load(Ordering::Relaxed),0,"EXIF details must remain lazy through normal browsing/editing");
                assert!(ui.get_photo_summary().starts_with("JPEG · 1400 × 900 · "));
                press_key(&ui,"i".into());assert!(ui.get_info_open());
            }
            114 => {
                if ui.get_info_loading() {return;}
                assert!(ui.get_info_fields().iter().any(|field|field.label=="相機型號" && field.value=="Test Camera"));
                assert!(ui.get_info_path().ends_with("01-landscape.jpg"));
                snapshot(&ui,"photo-info");ui.invoke_select_photo(1);
                assert_eq!(ui.get_info_fields().row_count(),0,"selection must clear stale details immediately");
            }
            115 => {
                if ui.get_info_loading(){return;}
                assert!(ui.get_photo_summary().starts_with("PNG · 600 × 900 · "));
                assert!(!ui.get_info_fields().iter().any(|field|field.label=="相機型號"));
                assert!(ui.get_info_notice().contains("未提供 EXIF"));
                ui.invoke_select_photo(0);ui.invoke_select_photo(1);
            }
            116 => {
                if ui.get_info_loading(){return;}
                assert!(ui.get_info_path().ends_with("02-portrait.png"));
                assert!(!ui.get_info_fields().iter().any(|field|field.label=="相機型號"),"stale EXIF must not attach to the latest selection");
                ui.window().set_size(slint::LogicalSize::new(800.,520.));
            }
            117 => {
                snapshot(&ui,"photo-info-compact");press_key(&ui,slint::platform::Key::Escape.into());assert!(!ui.get_info_open());
                ui.invoke_select_photo(2);
            }
            118 => {press_key(&ui,"i".into());assert!(ui.get_info_open());}
            119 => {
                if ui.get_info_loading(){return;}
                assert!(ui.get_info_notice().starts_with("無法讀取"));
                assert!(ui.get_info_fields().iter().any(|field|field.label=="檔案大小"));
                ui.invoke_select_photo(0);
            }
            120 => {if ui.get_info_loading(){return;}ui.invoke_enter_editor();}
            121 => {assert!(ui.get_editing());assert!(!ui.get_info_open());ui.invoke_toggle_info();assert!(!ui.get_info_open());ui.invoke_leave_editor();}
            122 => {assert!(!ui.get_editing());ui.invoke_toggle_info();ui.invoke_toggle_info();assert!(!ui.get_info_open());}
            123 => {assert_eq!(ui.get_info_fields().row_count(),0,"closed panels must reject pending responses");}
            124 => {
                ui.invoke_toggle_info();assert!(ui.get_info_open());ui.invoke_select_photo(1);
                assert!(ui.get_loading());press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_info_open(),"information must close while the next image is loading");
                ui.invoke_toggle_info();assert!(!ui.get_info_open(),"opening still waits for a selected decode");
                ui.set_fit(false);ui.set_zoom(3.);ui.set_pan_x(30.);
            }
            125 => {
                assert_eq!((ui.get_fit(),ui.get_zoom()),(false,3.),"a view chosen while loading reaches the next photo too");
                ui.invoke_reset_view();
                assert!(!ui.get_info_open());assert_eq!(ui.get_info_fields().row_count(),0);ui.invoke_select_photo(0);
            }
            126 => {}
            127 => {
                // A part of the program itself on Linux.
                #[cfg(windows)]
                assert!(!heic::is_loaded(),"HEIC runtime must stay unloaded during JPEG/PNG browsing and editing");
                let folder=PathBuf::from("test-output/更多格式");std::fs::create_dir_all(&folder).unwrap();
                let fixture=image::RgbaImage::from_pixel(72,48,image::Rgba([70,140,210,255]));
                for (name,format) in [("01-bmp.bmp",image::ImageFormat::Bmp),("02-gif.gif",image::ImageFormat::Gif),("03-webp.webp",image::ImageFormat::WebP),("04-tiff.tiff",image::ImageFormat::Tiff)] {
                    fixture.save_with_format(folder.join(name),format).unwrap();
                }
                std::fs::write(folder.join("05-測試 HEIC.HEIC"),include_bytes!("../tests/fixtures/sample.heic")).unwrap();
                std::fs::write(folder.join("06-alias.heif"),include_bytes!("../tests/fixtures/sample.heic")).unwrap();
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(folder.join("05-測試 HEIC.HEIC").canonicalize().unwrap()));
            }
            128 => {
                #[cfg(windows)]
                assert!(heic::is_loaded());
                assert_eq!(ui.get_current(),4);assert_eq!(ui.get_total(),6);
                assert_eq!((ui.get_image_width(),ui.get_image_height()),(96,64));assert!(ui.get_photo_summary().starts_with("HEIC ·"));
                if ui.get_thumbnails().iter().any(|thumb|thumb.image.size().width==0){return;}
                ui.invoke_select_photo(0);
            }
            129 => {assert!(ui.get_photo_summary().starts_with("BMP · 72 × 48"));ui.invoke_select_photo(1);}
            130 => {assert!(ui.get_photo_summary().starts_with("GIF · 72 × 48"));ui.invoke_select_photo(2);}
            131 => {assert!(ui.get_photo_summary().starts_with("WebP · 72 × 48"));ui.invoke_select_photo(3);}
            132 => {assert!(ui.get_photo_summary().starts_with("TIFF · 72 × 48"));ui.invoke_select_photo(4);}
            133 => {snapshot(&ui,"heic-viewer");ui.invoke_enter_editor();}
            134 => {assert!(ui.get_editing());assert_eq!(ui.get_image_width(),96);ui.set_brightness(10.);ui.invoke_adjust_preview();}
            135 => {
                std::fs::remove_file(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                ui.invoke_save_edit();
            }
            136 => {
                assert!(!ui.get_edit_dirty());
                let image=image::open(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                assert_eq!((image.width(),image.height()),(96,64));
                assert_eq!(std::fs::read("test-output/更多格式/05-測試 HEIC.HEIC").unwrap().as_slice(),include_bytes!("../tests/fixtures/sample.heic"));
                ui.invoke_leave_editor();
            }
            137 => {assert!(!ui.get_editing());ui.invoke_select_photo(5);}
            138 => {assert!(ui.get_photo_summary().starts_with("HEIF · 96 × 64"));ui.invoke_toggle_info();}
            139 => {
                if ui.get_info_loading(){return;}
                assert!(ui.get_info_fields().iter().any(|field|field.label=="格式" && field.value=="HEIF"));
                ui.invoke_toggle_info();
            }
            140 => {ui.invoke_enter_editor();}
            141 => {ui.set_edit_tab(1);ui.set_brightness(20.);ui.invoke_adjust_preview();ui.invoke_adjust_finished();}
            142 => {
                ui.invoke_select_edit_tab(0);
                assert_eq!(ui.get_brightness(),20.,"switching tools must retain adjustment values");
                ui.set_edit_tab(1);ui.set_brightness(40.);ui.invoke_adjust_preview();ui.invoke_adjust_finished();
            }
            143 => {ui.invoke_edit_action(EditAction::Undo);assert_eq!(ui.get_brightness(),20.,"undo restores previous gesture");}
            144 => {ui.invoke_edit_action(EditAction::Redo);assert_eq!(ui.get_brightness(),40.);snapshot(&ui,"persistent-adjustments");
                press_control(&ui,",");
                assert!(ui.get_settings_open(),"the settings open in the editor too");
                let order=ui.get_sort_order();
                click(size.width-75.,80.+top(&ui)+14.+32.+20.+40.);
                assert_eq!(ui.get_sort_order(),order,"but the order of the photos waits");
                snapshot(&ui,"editor-settings");
                press_control(&ui,",");
                assert!(!ui.get_settings_open()&&ui.get_editing()&&ui.get_brightness()==40.);
            }
            145 => {
                std::fs::remove_file(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                click_entry(0.);replace_focused_text(&ui,"35");
                assert_eq!(ui.get_brightness(),35.,"valid numeric typing must update before focus loss");
                click_tool(361.);
            }
            146 => {
                assert!(!ui.get_edit_dirty(),"direct Save must commit numeric input");
                let source=read_image(Path::new("test-output/更多格式/06-alias.heif")).unwrap().into_rgba8();
                let expected=editing::render(&source,&[editing::Edit::Adjust(editing::Adjustment {brightness:35,..Default::default()})]).unwrap();
                let output=image::open(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap().into_rgba8();
                assert_eq!(output,expected);
                click_entry(0.);replace_focused_text(&ui,"55");
                {let place=entry(0.);click(place.0+47.,place.1);}click_entry(1.);
                assert_eq!(ui.get_brightness(),0.,"reset must survive focus leaving a numeric field");
                replace_focused_text(&ui,"NaN");assert!(ui.get_contrast().is_finite());assert_eq!(ui.get_contrast(),0.);
                click_entry(0.);replace_focused_text(&ui,"55");click(80.,44.+top(&ui));
                assert!(ui.get_confirm_discard(),"direct Exit must see pending numeric changes");
                ui.invoke_confirm_leave(false);
                // Glint is asked to close, stays, and later only the editor is left.
                ui.window().dispatch_event(slint::platform::WindowEvent::CloseRequested);
                assert!(ui.get_confirm_discard());ui.invoke_confirm_leave(false);
                // Back to what was saved.
                while ui.get_edit_dirty()&&ui.get_can_undo() {ui.invoke_edit_action(EditAction::Undo);}
                assert!(!ui.get_edit_dirty());
                ui.invoke_leave_editor();assert!(!ui.get_editing());
            }
            147 => {ui.invoke_enter_editor();}
            148 => {ui.set_edit_tab(1);ui.set_brightness(20.);ui.invoke_adjust_preview();ui.invoke_adjust_finished();}
            149 => {
                click(80.,150.);
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:"b".into()});
                assert!(ui.get_comparing());
                assert_ne!(ui.get_comparison_photo().to_rgba8().unwrap().as_bytes(),ui.get_photo().to_rgba8().unwrap().as_bytes());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:"b".into()});assert!(!ui.get_comparing());
                ui.invoke_edit_action(EditAction::Rotate);
            }
            150 => {
                assert_eq!((ui.get_image_width(),ui.get_image_height()),(64,96));
                assert_eq!(ui.get_comparison_photo().size(),ui.get_photo().size());
                let position=slint::LogicalPosition::new(187.,44.+top(&ui));
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position,button:slint::platform::PointerEventButton::Left});
                assert!(ui.get_comparing());snapshot(&ui,"compare-original");
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position,button:slint::platform::PointerEventButton::Left});
                assert!(!ui.get_comparing());ui.invoke_confirm_leave(true);
            }
            151 => {
                // The pencil of the toolbar, which has no words of its own.
                click(18.+252.-9.-3.*48.-20.,44.+top(&ui));
                assert!(ui.get_editing());
            }
            152 => {
                // The sliders of the Adjust tab give their place back.
                let initial=ui.get_display_scale();
                open_tab(1);
                open_tab(2);assert_eq!(ui.get_display_scale(),initial);
                ui.invoke_confirm_leave(true);
            }
            153 => {drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("test-output/自動測試 相片/01-landscape.jpg").canonicalize().unwrap()));}
            154 => {ui.invoke_enter_editor();}
            155 => {
                assert_eq!(ui.get_edit_tab(),0);click(80.,150.);
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Control.into()});
                press_key(&ui,"d".into());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Control.into()});
                press_key(&ui,slint::platform::Key::Delete.into());assert!(!ui.get_edit_dirty());
                ui.set_fit(false);ui.set_zoom(1.);drag_canvas_by(&ui,80.,60.);
                assert!(ui.get_pan_x()>0. && ui.get_pan_y()>0.);assert!(!ui.get_edit_dirty());
                ui.invoke_reset_view();drag_canvas_by(&ui,80.,60.);assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.));
                open_tab(1);assert_eq!(ui.get_edit_tab(),1);snapshot(&ui,"editor-adjustments-only");
                open_tab(0);assert_eq!(ui.get_edit_tab(),0);snapshot(&ui,"editor-composition-only");
                click_tool(32.);assert!(ui.get_edit_dirty());
            }
            156 => {
                let source=read_image(Path::new("test-output/自動測試 相片/01-landscape.jpg")).unwrap().into_rgba8();
                let expected=editing::render(&source,&[editing::Edit::FlipH]).unwrap();
                assert_eq!(ui.get_photo().to_rgba8().unwrap().as_bytes(),expected.as_raw());
                click(80.,150.);ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Control.into()});
                press_key(&ui,"z".into());ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Control.into()});
                assert!(!ui.get_edit_dirty());
            }
            157 => {ui.invoke_leave_editor();assert!(!ui.get_editing());}
            158 => {press_key(&ui,slint::platform::Key::End.into());assert_eq!(ui.get_current(),ui.get_total()-1);}
            159 => {
                press_key(&ui,slint::platform::Key::Home.into());assert_eq!(ui.get_current(),0);
            }
            160 => {
                ui.set_fit(false);ui.set_zoom(2.);press_key(&ui,slint::platform::Key::Home.into());
                assert!(!ui.get_fit(),"Home on the first photo must keep the current view");
                ui.invoke_reset_view();
            }
            161 => {press_native_f11(&ui,false);}
            162 => {assert!(ui.window().is_fullscreen());snapshot(&ui,"fullscreen");ui.invoke_toggle_info();assert!(ui.get_info_open());press_key(&ui,slint::platform::Key::Escape.into());assert!(!ui.get_info_open());assert!(ui.window().is_fullscreen(),"Esc closes the panel first");}
            163 => {press_key(&ui,slint::platform::Key::Escape.into());assert!(!ui.window().is_fullscreen());}
            164 => {ui.invoke_enter_editor();}
            165 => {open_tab(1);ui.invoke_toggle_fullscreen();assert!(ui.get_editing());assert!(ui.window().is_fullscreen());}
            166 => {ui.invoke_toggle_fullscreen();assert!(!ui.window().is_fullscreen());ui.invoke_leave_editor();assert!(!ui.get_editing());}
            167 => {
                let folder=PathBuf::from("test-output/刪除測試");
                let _=std::fs::remove_dir_all(&folder);
                std::fs::create_dir_all(&folder).unwrap();
                for name in ["a.png","b.png","c.png"] {
                    image::RgbImage::new(16,16).save(folder.join(name)).unwrap();
                }
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(folder.join("a.png").canonicalize().unwrap()));
            }
            168 => {
                assert_eq!(ui.get_total(),3);
                ui.set_loading(true);press_key(&ui,slint::platform::Key::Delete.into());
                assert!(!ui.get_deleting(),"a photo that is not on screen yet must not be deleted");
                ui.set_loading(false);
                ui.set_deleting(true);ui.invoke_enter_editor();assert!(!ui.get_editing());ui.set_deleting(false);
                press_key(&ui,slint::platform::Key::Delete.into());
            }
            169 => {
                assert_eq!((ui.get_total(),ui.get_current()),(2,0));assert_eq!(ui.get_filename(),"b.png");
                assert!(!Path::new("test-output/刪除測試/a.png").exists());
                press_key(&ui,slint::platform::Key::End.into());
            }
            170 => {press_key(&ui,slint::platform::Key::Delete.into());}
            171 => {
                assert_eq!((ui.get_total(),ui.get_current()),(1,0));assert_eq!(ui.get_filename(),"b.png");
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Delete.into()});
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Delete.into()});
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Delete.into()});
            }
            172 => {
                assert_eq!((ui.get_total(),ui.get_current()),(0,-1));assert_eq!(ui.get_image_width(),0);
                press_key(&ui,slint::platform::Key::Delete.into());assert!(!ui.get_deleting());
                press_undo(&ui);
            }
            173 => {
                let shown=(ui.get_total(),ui.get_current(),ui.get_filename());
                match undo_step {
                    // Newest first, each in its place and on screen, and a taken name stays as it is.
                    0 => {assert_eq!(shown,(1,0,"b.png".into()));assert!(ui.get_image_width()>0);press_undo(&ui);}
                    1 => {
                        assert_eq!(shown,(2,1,"c.png".into()));
                        std::fs::write("test-output/刪除測試/a.png","taken").unwrap();press_undo(&ui);
                    }
                    2 => {
                        assert_eq!(std::fs::read("test-output/刪除測試/a.png").unwrap(),b"taken");
                        assert_eq!(ui.get_filename(),"c.png");
                        std::fs::remove_file("test-output/刪除測試/a.png").unwrap();
                        press_undo(&ui);
                    }
                    3 => {assert_eq!(shown,(3,0,"a.png".into()));press_undo(&ui);assert!(!ui.get_deleting(),"nothing is left to bring back");}
                    _ => {std::fs::remove_dir_all("test-output/刪除測試").unwrap();}
                }
                undo_step+=1;
                if undo_step<5 {return;}
            }
            174 => {drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("test-output/自動測試 相片/01-landscape.jpg").canonicalize().unwrap()));}
            175 => {ui.invoke_enter_editor();}
            176 => {open_tab(1);click_entry(1.);press_native_f11(&ui,false);}
            177 => {assert!(ui.window().is_fullscreen(),"F11 must work with focus away from the viewer");press_native_f11(&ui,true);}
            178 => {
                assert!(ui.window().is_fullscreen(),"a repeated F11 must not toggle");
                ui.set_confirm_discard(true);press_native_f11(&ui,false);
            }
            179 => {
                assert!(ui.window().is_fullscreen(),"F11 must wait for the discard confirmation");
                ui.set_confirm_discard(false);press_native_f11(&ui,false);
            }
            180 => {assert!(!ui.window().is_fullscreen());ui.invoke_leave_editor();assert!(!ui.get_editing());}
            181 => {ui.invoke_toggle_fullscreen();}
            182 => {
                assert!(ui.window().is_fullscreen());
                click(size.width/2.,size.height/2.);
                press_key(&ui,slint::platform::Key::Tab.into());
                press_key(&ui,slint::platform::Key::Escape.into());
            }
            183 => {assert!(!ui.window().is_fullscreen(),"Esc must leave full screen from a zoom button");ui.invoke_enter_editor();}
            184 => {
                open_tab(1);click_entry(0.);
                press_key(&ui,slint::platform::Key::Tab.into());
                press_key(&ui,slint::platform::Key::RightArrow.into());
                assert_eq!(ui.get_brightness(),1.,"Tab must reach the slider after its number field");
            }
            185 => {
                let right:slint::SharedString=slint::platform::Key::RightArrow.into();
                press_key(&ui,"x".into());
                press_key(&ui,right.clone());
                assert_eq!(ui.get_brightness(),2.,"an unused key must leave focus on the slider");
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:right.clone()});
                press_key(&ui," ".into());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:right.clone()});
                click_entry(0.);
                // Resetting it comes between the two, now that it is not zero.
                press_key(&ui,slint::platform::Key::Tab.into());
                press_key(&ui,slint::platform::Key::Tab.into());
                press_key(&ui,right);
                assert_eq!(ui.get_brightness(),4.);
                ui.invoke_edit_action(EditAction::Undo);
            }
            186 => {
                assert_eq!(ui.get_brightness(),3.,"a key taking focus during a held arrow must end that adjustment");
                click_entry(0.);
                press_key(&ui,slint::platform::Key::Tab.into());
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(ui.get_confirm_discard(),"Esc must reach the editor from an adjustment slider");
                ui.invoke_confirm_leave(true);
            }
            187 => {assert!(!ui.get_editing());ui.invoke_enter_editor();}
            188 => {
                click(size.width/2.,size.height/2.);
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:" ".into()});
                assert!(ui.get_space_pan());
                press_key(&ui,slint::platform::Key::Tab.into());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:" ".into()});
                assert!(!ui.get_space_pan(),"losing focus must end a held Space");
                ui.invoke_leave_editor();
            }
            189 => {assert!(!ui.get_editing());ui.invoke_enter_editor();}
            190 => {
                open_tab(1);click_entry(0.);replace_focused_text(&ui,"35");
                assert_eq!(ui.get_brightness(),35.);
            }
            191 => {click_tool(-382.);}
            192 => {
                assert_eq!(ui.get_brightness(),0.,"undo must survive the number field losing focus");
                assert!(ui.get_can_redo(),"undo must keep its redo step");
                ui.invoke_leave_editor();
            }
            193 => {
                assert!(!ui.get_editing());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Control.into()});
                press_key(&ui,"c".into());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Control.into()});
                assert!(ui.get_copying(),"Ctrl+C must copy the photo");
            }
            194 => {
                assert_eq!(ui.get_status(),"已複製圖片");
                ui.window().set_size(slint::PhysicalSize::new(1000,700));
            }
            195 => {
                assert_eq!(ui.window().size(),slint::PhysicalSize::new(1000,700));
                let folder=PathBuf::from("test-output/監看測試");
                let _=std::fs::remove_dir_all(&folder);
                let _=std::fs::remove_dir_all("test-output/監看測試 改名");
                std::fs::create_dir_all(&folder).unwrap();
                for name in ["a.png","b.png"] {
                    image::RgbImage::new(16,16).save(folder.join(name)).unwrap();
                }
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(folder.join("a.png").canonicalize().unwrap()));
            }
            196 => {
                assert_eq!(ui.get_total(),2);
                ui.set_fit(false);ui.set_zoom(2.);
                image::RgbImage::new(16,16).save("test-output/監看測試/c.png").unwrap();
            }
            197 => {
                if ui.get_total()!=3 {return;}
                assert_eq!((ui.get_current(),ui.get_filename().as_str()),(0,"a.png"));
                assert!(!ui.get_fit(),"a new file must not disturb the photo on screen");
                std::fs::remove_file("test-output/監看測試/a.png").unwrap();
            }
            198 => {
                if ui.get_total()!=2 {return;}
                assert_eq!((ui.get_current(),ui.get_filename().as_str()),(0,"b.png"));
                press_key(&ui," ".into());
                assert!(ui.get_marked());
                std::fs::rename("test-output/監看測試","test-output/監看測試 改名").unwrap();
            }
            199 => {
                // A renamed folder is followed, with the same photo on screen.
                if !ui.get_folder_label().ends_with("監看測試 改名") {return;}
                assert_eq!((ui.get_total(),ui.get_current(),ui.get_filename().as_str()),(2,0,"b.png"));
                assert!(!ui.get_loading(),"the photo on screen must stay"); assert!(ui.get_info_path().contains("監看測試 改名"),"the information path must follow");
                assert!(ui.get_marked()&&ui.get_marked_count()==1,"and so is what was selected in it");
                press_key(&ui," ".into());
                std::fs::remove_file("test-output/監看測試 改名/b.png").unwrap();
                std::fs::remove_file("test-output/監看測試 改名/c.png").unwrap();
            }
            200 => {
                if ui.get_total()!=0 {return;}
                assert_eq!(ui.get_current(),-1);
                // Closing maximized must keep the size to return to.
                maximize_natively(&ui);
            }
            201 => {
                if !ui.window().is_maximized() {return;}
                use image::{Delay,Frame,codecs::gif::GifEncoder};
                let folder=PathBuf::from("test-output/動態圖");
                let _=std::fs::remove_dir_all(&folder);
                std::fs::create_dir_all(&folder).unwrap();
                let mut encoder=GifEncoder::new(std::fs::File::create(folder.join("動畫.gif")).unwrap());
                for color in [[230,20,20,255],[20,20,230,255]] {
                    let frame=image::RgbaImage::from_pixel(40,30,image::Rgba(color));
                    encoder.encode_frame(Frame::from_parts(frame,0,0,Delay::from_numer_denom_ms(250,1))).unwrap();
                }
                drop(encoder);
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(folder.join("動畫.gif").canonicalize().unwrap()));
            }
            202|203 => {
                // Waits for red and then blue, which only playing can show.
                if ui.get_loading() || ui.get_filename()!="動畫.gif" {return;}
                let photo=ui.get_photo().to_rgba8().unwrap();
                let [red,_,blue,_]=photo.as_bytes()[..4] else {unreachable!()};
                let showing_red=red>blue;
                if showing_red!=(stage==202) {return;}
                if stage==202 {ui.set_fit(false);ui.set_zoom(2.);}
                else {assert!(!ui.get_fit(),"playing must not reset the view");}
            }
            204 => {
                // Drawn turned while it plays, and copied and edited the same way.
                press_key(&ui,"r".into());
                assert_eq!((ui.get_quarter_turns(),ui.get_image_width(),ui.get_image_height()),(1,30,40));
                assert_eq!(ui.get_display_scale(),2.,"turning keeps the zoom");
                press_key(&ui,"r".into());press_key(&ui,"r".into());press_key(&ui,"r".into());
                assert_eq!((ui.get_quarter_turns(),ui.get_image_width()),(0,40));
                let folder=PathBuf::from("test-output/旋轉測試");
                let _=std::fs::remove_dir_all(&folder);
                std::fs::create_dir_all(&folder).unwrap();
                // Red, green, blue and white quarters show which way it turned.
                let quarters=image::RgbaImage::from_fn(300,200,|x,y| image::Rgba(match (x<150,y<100) {
                    (true,true)=>[255,0,0,255],(false,true)=>[0,255,0,255],(true,false)=>[0,0,255,255],_=>[255,255,255,255],
                }));
                quarters.save(folder.join("a.png")).unwrap();quarters.save(folder.join("b.png")).unwrap();
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(folder.join("a.png").canonicalize().unwrap()));
            }
            205 => {
                assert_eq!(ui.get_filename(),"a.png");
                ui.invoke_toggle_info();
                press_key(&ui,"1".into());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Shift.into()});
                press_key(&ui,"R".into());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Shift.into()});
                assert_eq!(ui.get_quarter_turns(),3);
                press_key(&ui,"r".into());press_key(&ui,"r".into());
                assert_eq!((ui.get_quarter_turns(),ui.get_image_width(),ui.get_image_height()),(1,200,300));
                assert!(ui.get_photo_summary().starts_with("PNG · 300 × 200"));
                check_quarters(&ui,[[0,0,255],[255,0,0],[255,255,255],[0,255,0]]);
                snapshot(&ui,"rotated");
                ui.invoke_toggle_info();
                ui.invoke_copy_photo();ui.invoke_navigate(1);
            }
            206 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_quarter_turns(),ui.get_image_width()),("b.png",0,300));
                ui.invoke_navigate(-1);
            }
            207 => {
                assert_eq!((ui.get_quarter_turns(),ui.get_image_width()),(1,200),"a photo stays turned while its folder is open");
                ui.invoke_enter_editor();
            }
            208 => {
                assert!(ui.get_editing()&&!ui.get_edit_dirty()&&!ui.get_can_undo()&&!ui.get_edit_locked());
                assert_eq!((ui.get_quarter_turns(),ui.get_image_width(),ui.get_image_height()),(0,200,300));
                check_quarters(&ui,[[0,0,255],[255,0,0],[255,255,255],[0,255,0]]);
                ui.invoke_edit_action(EditAction::StartCrop);
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:"b".into()});
                assert!(ui.get_showing_original());
                check_quarters(&ui,[[0,0,255],[255,0,0],[255,255,255],[0,255,0]]);
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:"b".into()});
                ui.invoke_edit_action(EditAction::CancelCrop);
                assert!(!ui.get_showing_original());
                ui.invoke_leave_editor();
                assert!(!ui.get_editing(),"turns from the viewer are not unsaved edits");
            }
            209 => {
                assert_eq!((ui.get_quarter_turns(),ui.get_image_width()),(1,200));
                // The toolbar button turns it on to upside down.
                click(18.+252.-9.-40.-8.-20.,18.+26.+top(&ui));
                assert_eq!((ui.get_quarter_turns(),ui.get_image_width()),(2,300));
            }
            210 => {
                let folder=PathBuf::from("test-output/預覽測試");
                let _=std::fs::remove_dir_all(&folder);
                std::fs::create_dir_all(&folder).unwrap();
                // A red photo whose stored preview is blue tells one from the other.
                let photo=photo_with_preview((3000,2000),[230,20,20],[20,20,230]);
                for number in 1..=8 {std::fs::write(folder.join(format!("大圖 {number}.jpg")),&photo).unwrap();}
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(folder.join("大圖 1.jpg").canonicalize().unwrap()));
            }
            211 => {
                // The last one is too far away to have been decoded ahead.
                PREVIEWS.store(0,std::sync::atomic::Ordering::Relaxed);
                press_key(&ui,slint::platform::Key::End.into());
            }
            212 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_image_width(),ui.get_preview_shown()),("大圖 8.jpg",3000,false));
                assert_eq!(PREVIEWS.load(std::sync::atomic::Ordering::Relaxed),1,"the preview comes first");
                let photo=ui.get_photo().to_rgba8().unwrap();
                assert!(photo.width()==3000&&photo.as_bytes()[0]>200,"the photo replaces its preview");
                let folder=PathBuf::from("test-output/按住測試");
                let _=std::fs::remove_dir_all(&folder);
                std::fs::create_dir_all(&folder).unwrap();
                // Fine detail takes several key repeats to decode, unlike a plain color.
                let detail=image::RgbImage::from_fn(6000,4000,|x,y| {
                    let value=x.wrapping_mul(0x9E37_79B1)^y.wrapping_mul(0x85EB_CA77);
                    let value=(value^(value>>15)).wrapping_mul(0x2C1B_3C6D);
                    image::Rgb([(value>>8) as u8,(value>>16) as u8,(value>>24) as u8])
                });
                detail.save(folder.join("1.jpg")).unwrap();
                for number in 2..=8 {std::fs::hard_link(folder.join("1.jpg"),folder.join(format!("{number}.jpg"))).unwrap();}
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(folder.join("1.jpg").canonicalize().unwrap()));
            }
            213 => {
                // Holds the key at the usual repeat rate over photos that have no preview.
                assert_eq!((ui.get_total(),ui.get_current()),(8,0));
                let weak=ui.as_weak(); let waited=waited.clone();
                hold.start(slint::TimerMode::Repeated,Duration::from_millis(33),move || {
                    let Some(ui)=weak.upgrade() else {return;};
                    let (before,unseen)=(ui.get_current(),ui.get_loading());
                    ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressRepeated {text:slint::platform::Key::RightArrow.into()});
                    if unseen {
                        assert_eq!(ui.get_current(),before,"a held key must not pass a photo that was never on screen");
                        waited.set(waited.get()+1);
                    }
                });
            }
            214 => {
                if ui.get_current()!=ui.get_total()-1 {return;}
                hold.stop();
                assert!(waited.get()>0,"the photos must take longer than the key repeats");
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::RightArrow.into()});
            }
            215 => {
                right_click(300.,200.);
                snapshot(&ui,"photo-menu");
                // The second entry exports a copy.
                click(360.,200.+8.+30.+15.);
                assert!(ui.get_share_open(),"the menu opens the share dialog");
                ui.set_share_without_location(false);
                press_key(&ui,slint::platform::Key::Escape.into());
                ui.invoke_act(PhotoAction::Share);
                assert!(ui.get_share_without_location(),"the location is left out unless asked for each time");
            }
            216 => {
                snapshot(&ui,"share-dialog");
                press_key(&ui,slint::platform::Key::RightArrow.into());
                assert_eq!(ui.get_filename(),"8.jpg","the dialog keeps the keyboard");
                press_key(&ui,slint::platform::Key::Return.into());
                assert!(ui.get_filing()&&!ui.get_share_open());
            }
            217 => {
                let folder=Path::new("test-output/按住測試");
                assert_eq!(image::image_dimensions(folder.join("8-1600.jpg")).unwrap(),(1600,1067));
                assert!(std::fs::metadata(folder.join("8-1600.jpg")).unwrap().len()<std::fs::metadata(folder.join("8.jpg")).unwrap().len());
                assert!(ui.get_status().starts_with("已儲存："),"{}",ui.get_status());
            }
            218 => {
                std::fs::create_dir_all("test-output/整理").unwrap();
                press_key(&ui,"r".into());
                press_key(&ui,slint::platform::Key::F2.into());
                assert!(ui.get_rename_open());
                assert_eq!((ui.get_rename_text().as_str(),ui.get_rename_extension().as_str()),("8",".jpg"));
            }
            219 => {
                snapshot(&ui,"rename-dialog");
                replace_focused_text(&ui,"7");
                press_key(&ui,slint::platform::Key::Return.into());
            }
            220 => {
                assert!(ui.get_rename_open()&&!ui.get_rename_error().is_empty(),"a taken name keeps the dialog open");
                replace_focused_text(&ui,"0 封面");
                press_key(&ui,slint::platform::Key::Return.into());
            }
            221 => {
                assert!(!ui.get_rename_open());
                assert_eq!((ui.get_filename().as_str(),ui.get_current(),ui.get_quarter_turns()),("0 封面.jpg",0,1));
                assert!(Path::new("test-output/按住測試/0 封面.jpg").exists()&&!Path::new("test-output/按住測試/8.jpg").exists());
                ui.invoke_act(PhotoAction::CopyTo);
            }
            222 => {
                assert!(ui.get_status().starts_with("已複製到："),"{}",ui.get_status());
                assert!(Path::new("test-output/整理/0 封面.jpg").exists());
                ui.invoke_act(PhotoAction::MoveTo);
            }
            223 => {
                assert!(Path::new("test-output/整理/0 封面 (2).jpg").exists()&&!Path::new("test-output/按住測試/0 封面.jpg").exists());
                assert_eq!((ui.get_filename().as_str(),ui.get_current()),("1.jpg",0),"the next photo takes its place");
            }
            224 => {
                ui.set_slideshow_ticks(2);
                press_key(&ui,slint::platform::Key::F5.into());
                assert!(ui.get_slideshow()&&ui.window().is_fullscreen()&&ui.get_fullscreen_mode());
                assert_eq!(format!("{:?}",ui.get_canvas_cursor()),"BuiltIn(None)");
            }
            225 => {
                if ui.get_current()<2 {return;}
                snapshot(&ui,"slideshow");
                ui.invoke_select_photo(ui.get_total()-1);
            }
            226 => {
                // The last photo is followed by the first.
                if ui.get_current()>1 {return;}
                assert!(ui.get_slideshow());
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_slideshow()&&!ui.get_fullscreen_mode());
            }
            227 => {
                if ui.window().is_fullscreen()||!ui.get_window_maximized() {return;}
            }
            228 => {
                let folder=PathBuf::from("test-output/排序測試");
                let _=std::fs::remove_dir_all(&folder);
                std::fs::create_dir_all(&folder).unwrap();
                // Newest first is a, c, b. Largest first is b, c, a.
                for (name,side,age) in [("a.bmp",20,1),("b.bmp",60,3),("c.bmp",40,2)] {
                    let path=folder.join(name);
                    image::RgbImage::new(side,side).save(&path).unwrap();
                    let time=std::time::SystemTime::now()-Duration::from_secs(age*3600);
                    std::fs::File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
                }
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(folder.join("a.bmp").canonicalize().unwrap()));
            }
            229 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_current(),ui.get_sort_order()),("a.bmp",0,0));
                // The three dots open the menu below them.
                click(18.+252.-9.-20.,44.+top(&ui));
                snapshot(&ui,"photo-menu");
                press_key(&ui,slint::platform::Key::Escape.into());
                ui.invoke_act(PhotoAction::Settings);
                // The last of the three, then twice more, which turns it round and back.
                for order in [2,5,2] {
                    click(size.width-75.,80.+top(&ui)+14.+32.+20.+40.);
                    assert_eq!(ui.get_sort_order(),order);
                    if order==5 {snapshot(&ui,"settings-sort");}
                }
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_settings_open());
            }
            230 => {
                if ui.get_current()!=2 {return;}
                assert_eq!(ui.get_filename(),"a.bmp","the photo on screen stays");
                press_key(&ui,slint::platform::Key::LeftArrow.into());
            }
            231 => {
                assert_eq!(ui.get_filename(),"c.bmp");
                ui.invoke_sort_photos(1);
                press_key(&ui,slint::platform::Key::Home.into());
            }
            232 => {
                if ui.get_filename()!="a.bmp" {press_key(&ui,slint::platform::Key::Home.into()); return;}
                press_key(&ui,slint::platform::Key::RightArrow.into());
                assert_eq!(ui.get_filename(),"c.bmp");
                let saved=crate::window_state::settings_file("sort.txt").unwrap();
                assert_eq!(std::fs::read_to_string(saved).unwrap(),"newest");
                ui.invoke_sort_photos(0);
            }
            233 => {
                press_key(&ui,"r".into());
                ui.invoke_act(PhotoAction::Wallpaper);
            }
            234 => {
                assert_eq!(ui.get_status(),"已設為桌布");
                let folder=crate::window_state::settings_file("").unwrap();
                assert_eq!(image::image_dimensions(folder.join("wallpaper.jpg")).unwrap(),(40,40));
                // Turned, so it is printed from a file of Glint's own.
                ui.invoke_act(PhotoAction::Print);
                // Linux shows a dialog of the desktop, which keeps nothing waiting.
                assert_eq!(ui.get_filing(),cfg!(windows));
            }
            235 => {
                let folder=crate::window_state::settings_file("").unwrap();
                let written=std::fs::read_dir(folder).unwrap().flatten().filter(|file|file.file_name().to_string_lossy().starts_with("print-")).count();
                if cfg!(target_os="linux")&&written==0 {return;}
                assert_eq!(written,1);
            }
            236 => {
                press_key(&ui,slint::platform::Key::F5.into());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressRepeated {text:slint::platform::Key::F5.into()});
                assert!(ui.get_slideshow(),"holding the key must not stop what it started");
            }
            237 => {
                press_native_f11(&ui,false);
            }
            238 => {
                assert!(!ui.get_slideshow(),"F11 stops the slideshow");
                if ui.window().is_fullscreen()||!ui.get_window_maximized() {return;}
            }
            239 => {
                let folder=PathBuf::from("test-output/縮放測試");
                let _=std::fs::remove_dir_all(&folder);
                std::fs::create_dir_all(&folder).unwrap();
                for (name,width,height) in [("a.png",2400,1600),("b.png",2400,1600),("c.png",1600,2400)] {
                    image::RgbImage::from_pixel(width,height,image::Rgb([90,120,150])).save(folder.join(name)).unwrap();
                }
                ui.set_fit(false);ui.set_zoom(3.);
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(folder.join("a.png").canonicalize().unwrap()));
            }
            240 => {
                assert_eq!(ui.get_filename(),"a.png");
                assert!(ui.get_fit(),"another folder starts with the whole photo");
                ui.set_fit(false);ui.set_zoom(2.);ui.set_pan_x(-600.);ui.set_pan_y(400.);
                press_key(&ui,slint::platform::Key::RightArrow.into());
            }
            241 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_fit(),ui.get_zoom()),("b.png",false,2.));
                assert!((ui.get_pan_x()+600.).abs()<0.5&&(ui.get_pan_y()-400.).abs()<0.5,"the viewed place stays");
                press_key(&ui,slint::platform::Key::RightArrow.into());
            }
            242 => {
                // Another shape keeps the same place in proportion.
                assert_eq!((ui.get_filename().as_str(),ui.get_image_width(),ui.get_zoom()),("c.png",1600,2.));
                assert!((ui.get_pan_x()+400.).abs()<0.5&&(ui.get_pan_y()-600.).abs()<0.5,"{} {}",ui.get_pan_x(),ui.get_pan_y());
                press_key(&ui,"0".into());
                press_key(&ui,slint::platform::Key::LeftArrow.into());
            }
            243 => {
                assert!(ui.get_fit(),"a fitted photo is followed by a fitted one");
                // Wider than any texture a graphics card takes.
                ui.set_fit(false);ui.set_zoom(16.);
                assert_eq!(shown_at(&ui,0.5,0.5),[90,120,150]);
                ui.invoke_reset_view();
            }
            244 => {
                assert!(!ui.get_marked()&&ui.get_marked_count()==0);
                press_key(&ui," ".into());
                assert!(ui.get_marked(),"Space selects the photo");
                press_key(&ui,slint::platform::Key::RightArrow.into());
            }
            245 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_marked(),ui.get_marked_count()),("c.png",false,1));
                press_key(&ui," ".into());
                assert!(ui.get_marked()&&ui.get_marked_count()==2);
                assert!(ui.get_thumbnails().iter().map(|thumb|thumb.marked).eq([false,true,true]));
                // Another photo opened from the same folder ends nothing.
                let photo=PathBuf::from(ui.get_folder_label().as_str()).join("c.png");
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(photo));
            }
            246 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_marked(),ui.get_marked_count()),("c.png",true,2));
                move_pointer(size.width/2.,size.height-10.);
            }
            247 => {
                // The last photo is compared with the one before it.
                press_key(&ui,"c".into());
                assert!(ui.get_pair_open()&&ui.get_current()==1&&ui.get_pinned_marked());
                assert_eq!(ui.get_pinned_name(),"c.png");
            }
            248 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_image_width()>0),("b.png",true));
                press_key(&ui,slint::platform::Key::RightArrow.into());
                assert_eq!((ui.get_current(),ui.get_loading()),(1,false),"the pinned photo is passed over");
                snapshot(&ui,"side-by-side");
                assert_eq!((shown_at(&ui,0.25,0.5),shown_at(&ui,0.75,0.5)),([90,120,150],[90,120,150]));
                ui.set_fit(false);ui.set_zoom(16.);
                // Dragging or scrolling over the pinned photo moves both.
                let zoom=ui.get_zoom();
                let position=slint::LogicalPosition::new(120.,size.height/2.);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerScrolled {position,delta_x:0.,delta_y:-60.});
                assert!(ui.get_zoom()<zoom&&ui.get_pair_open());
                snapshot(&ui,"side-by-side-zoomed");
                assert_eq!((shown_at(&ui,0.25,0.5),shown_at(&ui,0.75,0.5)),([90,120,150],[90,120,150]));
                press_key(&ui,slint::platform::Key::LeftArrow.into());
            }
            249 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_fit()),("a.png",false));
                assert!(ui.get_pair_open()&&ui.get_pinned_name()=="c.png");
                press_key(&ui,slint::platform::Key::RightArrow.into());
            }
            250 => {
                // Without b, the photo to go on with is a, not the pinned c after it.
                assert_eq!(ui.get_filename(),"b.png");
                press_key(&ui,slint::platform::Key::Delete.into());
            }
            251 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_total(),ui.get_pair_open()),("a.png",2,true));
                assert_eq!((ui.get_toast_message().as_str(),ui.get_toast_undoable()),("已移到資源回收筒",true));
                snapshot(&ui,"deleted");
                click(size.width/2.+61.,size.height-56.-if ui.get_dock_visible() {58.} else {0.});
                assert!(ui.get_toast_message().is_empty(),"the photo is on its way back");
            }
            252 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_total(),ui.get_pair_open()),("b.png",3,true));
                // At this zoom only the upright photo on the left is taller than its half.
                ui.set_fit(false);ui.set_zoom(ui.get_display_fit_scale()*1.4);
                assert!(ui.get_image_height() as f32*ui.get_zoom()<size.height-128.);
                let limit=ui.get_pan_limit_y();
                assert!(limit>0.,"all of the pinned photo can be reached");
                ui.set_pan_y(limit);
                assert_eq!(shown_at(&ui,0.25,150./size.height),[90,120,150]);
                // Turning the right photo changes its fit, but not how large the left one is.
                let grown=ui.get_zoom()/ui.get_display_fit_scale();
                press_key(&ui,"r".into());
                assert!((ui.get_zoom()/ui.get_display_fit_scale()-grown).abs()<0.001);
                press_key(&ui,"R".into());
                ui.invoke_rotate_photo(false);ui.invoke_rotate_photo(false);
                assert_eq!(ui.get_quarter_turns(),0);
            }
            253 => {
                // The one on the right won, so it is kept and compared with the next.
                press_key(&ui,"c".into());
                assert_eq!((ui.get_pinned_name().as_str(),ui.get_current()),("b.png",2));
            }
            254 => {
                assert!(ui.get_pair_open());
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_pair_open()&&ui.get_current()==2);
                press_key(&ui,"c".into());
            }
            255 => {
                ui.invoke_select_photo(2);
                assert!(!ui.get_pair_open(),"choosing the pinned photo leaves only that one");
            }
            256 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_total()),("c.png",3));
                ui.invoke_reset_view();
                press_key(&ui,"c".into());
                assert!(ui.get_pair_open());
            }
            257 => {
                ui.invoke_show_toast("已移到資源回收筒".into(),true);
                ui.invoke_enter_editor();
                assert!(ui.get_editing()&&!ui.get_pair_open());
                assert!(!ui.get_toast_undoable()&&ui.get_toast_message().is_empty(),"nothing comes back while editing");
            }
            258 => {
                ui.invoke_leave_editor();
                press_key(&ui,slint::platform::Key::RightArrow.into());
            }
            259 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_pair_open()),("c.png",false));
                move_pointer(size.width/2.,size.height-10.);
            }
            260 => {
                snapshot(&ui,"marked");
                let _=std::fs::remove_dir_all("test-output/整理");
                std::fs::create_dir_all("test-output/整理").unwrap();
                ui.invoke_copy_marked();
                assert!(ui.get_filing());
            }
            261 => {
                assert!(ui.get_status().starts_with("已複製 2 張："),"{}",ui.get_status());
                let mut copied:Vec<_>=std::fs::read_dir("test-output/整理").unwrap().map(|file|file.unwrap().file_name()).collect();
                copied.sort();
                assert_eq!(copied,["b.png","c.png"]);
                ui.invoke_act(PhotoAction::Share);
                assert_eq!(ui.get_share_scope(),0);
                // The second of the three buttons under the title takes the selected photos.
                click(size.width/2.,size.height/2.-133.+24.+27.+16.+17.);
                assert_eq!(ui.get_share_scope(),1);
            }
            262 => {
                snapshot(&ui,"share-marked");
                ui.set_share_side(1600);
                press_key(&ui,slint::platform::Key::Return.into());
                assert!(ui.get_filing()&&!ui.get_share_open());
            }
            263 => {
                assert!(ui.get_status().starts_with("已匯出 2 張："),"{}",ui.get_status());
                assert_eq!(ui.get_export_total(),0);
                for name in ["b","c"] {
                    let (width,height)=image::image_dimensions(format!("test-output/整理/{name}.jpg")).unwrap();
                    assert!(width.max(height)<=1600);
                }
                // The check on the photo takes it out of the selection.
                let (width,height)=(ui.get_image_width() as f32*ui.get_display_scale(),ui.get_image_height() as f32*ui.get_display_scale());
                click((size.width+width)/2.-24.,84.+top(&ui)+(size.height-108.-top(&ui)-height)/2.+24.);
                assert!(!ui.get_marked()&&ui.get_marked_count()==1);
                ui.invoke_clear_marks();
                assert_eq!(ui.get_marked_count(),0);
            }
            264 => {
                ui.invoke_enter_editor();
            }
            265 => {
                open_tab(1);
                let apply=(size.width/2.+72.,size.height-72.);
                click(apply.0,apply.1);
                assert!(!ui.get_apply_open(),"nothing to apply yet");
                ui.set_brightness(30.);ui.invoke_adjust_preview();ui.invoke_adjust_finished();
                click(apply.0,apply.1);
                assert!(ui.get_apply_open()&&ui.get_share_scope()==2);
            }
            266 => {
                snapshot(&ui,"apply-adjustments");
                press_key(&ui,slint::platform::Key::Return.into());
                assert!(ui.get_filing()&&!ui.get_apply_open()&&ui.get_editing());
            }
            267 => {
                assert!(ui.get_status().starts_with("已匯出 3 張："),"{}",ui.get_status());
                assert!(ui.get_editing()&&ui.get_edit_dirty(),"the photo being edited is not saved by this");
                let middle=|path:String| {let image=read_image(Path::new(&path)).unwrap().into_rgb8();image.get_pixel(image.width()/2,image.height()/2)[0]};
                assert!(middle("test-output/整理/b (2).jpg".into())>middle("test-output/整理/b.jpg".into()));
                ui.set_brightness(-10.);ui.invoke_adjust_preview();ui.invoke_adjust_finished();
            }
            268 => {
                assert!(ui.get_batch_note().starts_with("已匯出 3 張："),"an editing preview must not hide the result");
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("test-output/整理/b.jpg").canonicalize().unwrap()));
                assert!(ui.get_toast_message().starts_with("請先退出編輯")&&ui.get_batch_note().starts_with("已匯出 3 張："),"the hint must not cost the result");
                for _ in 0..2 {ui.invoke_edit_action(EditAction::Undo);}
                assert!(ui.get_batch_note().is_empty()&&!ui.get_edit_dirty(),"the next step has its own messages");
                ui.invoke_leave_editor();
                assert!(!ui.get_editing());
            }
            269 => {
                let folder=PathBuf::from("test-output/調整測試");
                let _=std::fs::remove_dir_all(&folder);
                std::fs::create_dir_all(&folder).unwrap();
                // Dull tones only, with a line that falls to the right.
                image::RgbImage::from_fn(1200,800,|x,y| {
                    let value=if (y as f32-400.-(x as f32-600.)*0.06).abs()<4. {60} else {(90+x/10) as u8};
                    image::Rgb([value,value,value])
                }).save(folder.join("平淡.png")).unwrap();
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(folder.join("平淡.png").canonicalize().unwrap()));
            }
            270 => {
                assert_eq!(ui.get_filename(),"平淡.png");
                ui.invoke_enter_editor();
            }
            271 => {
                for degrees in [-1.,-2.5,-3.4] {ui.set_straightening(degrees);ui.invoke_adjust_preview();}
                assert!(ui.get_leveling()&&!ui.get_edit_locked(),"the slider must stay usable while it is dragged");
            }
            272 => {
                let expected=editing::dimensions(1200,800,&[editing::Edit::Straighten {degrees:-3.4}]);
                assert_eq!((ui.get_image_width() as u32,ui.get_image_height() as u32),expected);
                snapshot(&ui,"editor-straighten");
                ui.invoke_adjust_finished();
                assert!(!ui.get_leveling());
                // The line falls to the right in the original, and is level in the edited photo.
                let middle=photo_position(&ui,(0.5,0.5));
                let fitted=((size.width-136.)/1200.).min((size.height-286.)/800.);
                let line=|ui:&AppWindow| shown_at(ui,(middle.x+500.*fitted)/size.width,(middle.y+30.*fitted)/size.height)[0];
                assert!(line(&ui)>150);
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:"b".into()});
                assert!(ui.get_showing_original());
                snapshot(&ui,"compare-straightened");
                assert!(line(&ui)<120,"the original must come back unstraightened: {}",line(&ui));
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:"b".into()});
                assert!(!ui.get_showing_original()&&line(&ui)>150);
                ui.invoke_select_edit_tab(1);
                ui.invoke_edit_action(EditAction::AutoTone);
            }
            273 => {
                assert!(ui.get_contrast()>15.,"a dull photo gets more contrast");
                ui.set_warmth(40.);ui.invoke_adjust_preview();ui.invoke_adjust_finished();
            }
            274 => {
                snapshot(&ui,"editor-auto");
                ui.invoke_edit_action(EditAction::Undo);ui.invoke_edit_action(EditAction::Undo);
                assert_eq!((ui.get_warmth(),ui.get_contrast(),ui.get_straightening()),(0.,0.,-3.4));
                ui.invoke_edit_action(EditAction::Undo);
                assert_eq!(ui.get_straightening(),0.);
            }
            275 => {
                assert_eq!((ui.get_image_width(),ui.get_edit_dirty()),(1200,false));
                ui.invoke_leave_editor();
                assert!(!ui.get_editing());
            }
            276 => {
                ui.invoke_enter_editor();
            }
            277 => {
                open_tab(2);
                assert_eq!(ui.get_draw_tool(),DrawTool::Pen,"the pen is ready");
                assert_photo_cursor(&ui,(0.5,0.5),"BuiltIn(Crosshair)");
                click_tool(81.);
                assert_eq!((ui.get_draw_tool(),ui.get_tool_size()),(DrawTool::Arrow,8.));
                drag_photo((0.2,0.2),(0.6,0.4));
                assert_eq!(ui.get_drawn(),1,"the arrow stays on screen until the preview has it");
            }
            278 => {
                assert!(ui.get_edit_dirty()&&ui.get_drawn()==0);
                let photo=ui.get_photo().to_rgba8().unwrap();
                let at=|x:f32,y:f32| {let place=((y*photo.height() as f32) as usize*photo.width() as usize+(x*photo.width() as f32) as usize)*4;photo.as_bytes()[place..place+3].to_vec()};
                assert_eq!(at(0.4,0.3),[0xe5,0x32,0x2d]);
                // A click makes no arrow, but starts text where it is.
                drag_photo((0.8,0.8),(0.8,0.8));
                assert!(!ui.get_typing());
                click_tool(35.);
                assert_eq!((ui.get_draw_tool(),ui.get_status().as_str()),(DrawTool::Text,"點一下照片就能打字"));
                ui.set_draw_color(shade(0x2f7fe8));
                assert_photo_cursor(&ui,(0.5,0.7),"BuiltIn(Text)");
                let left=0.5-crate::annotate::text_extent("微光 Glint").0*0.05/2.;
                drag_photo((left,0.7),(left,0.7));
                assert!(ui.get_typing()&&!ui.get_gesture_active());
            }
            279 => {
                for letter in "微光 Glint".chars() {press_key(&ui,letter.to_string().as_str().into());}
                assert_eq!(ui.get_draw_text(),"微光 Glint");
            }
            280 => {
                snapshot(&ui,"editor-typing");
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_typing()&&ui.get_editing()&&ui.get_drawn()==2);
                // A click without typing leaves nothing behind.
                let steps=ui.get_can_redo();
                drag_photo((0.8,0.2),(0.8,0.2));
                assert!(ui.get_typing());
                drag_photo((0.8,0.1),(0.8,0.1));
                assert!(!ui.get_typing()&&ui.get_can_redo()==steps);
            }
            281 => {
                ui.invoke_pick_tool(DrawTool::Cover);
                drag_photo((0.05,0.6),(0.2,0.9));
            }
            282 => {
                // A click picks up what is there, whichever tool is chosen, and a drag moves it.
                ui.invoke_pick_tool(DrawTool::Arrow);
                assert_photo_cursor(&ui,(0.1,0.7),"BuiltIn(Pointer)");
                drag_photo((0.1,0.7),(0.1,0.7));
                assert!(ui.get_shape_selected()&&ui.get_draw_tool()==DrawTool::Cover&&ui.get_grips().row_count()==4);
                assert_photo_cursor(&ui,(0.05,0.6),"BuiltIn(NwseResize)");
                assert_photo_cursor(&ui,(0.2,0.6),"BuiltIn(NeswResize)");
                assert_photo_cursor(&ui,(0.1,0.7),"BuiltIn(Move)");
                drag_photo((0.1,0.7),(0.7,0.7));
                let corner=ui.get_grips().row_data(0).unwrap();
                assert!((corner.x-0.65).abs()<0.01&&(corner.y-0.6).abs()<0.01,"{corner:?}");
            }
            283 => {
                drag_photo((0.65,0.6),(0.6,0.5));
                let corner=ui.get_grips().row_data(0).unwrap();
                assert!((corner.x-0.6).abs()<0.01&&(corner.y-0.5).abs()<0.01,"{corner:?}");
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_shape_selected()&&ui.get_editing(),"Esc lets go of the shape first");
                // The mosaic covers the end of the text, so a click there picks the mosaic.
                drag_photo((0.45,0.7),(0.45,0.7));
                assert!(ui.get_shape_selected()&&ui.get_draw_tool()==DrawTool::Text);
                // The slider follows a corner that is dragged.
                let grips=ui.get_grips();
                let (first,last)=(grips.row_data(0).unwrap(),grips.row_data(grips.row_count()-1).unwrap());
                let size_before=ui.get_tool_size();
                let away=|from:f32,to:f32| to+(to-from)*0.3;
                drag_photo((last.x,last.y),(away(first.x,last.x),away(first.y,last.y)));
                assert!(ui.get_tool_size()>size_before+5.,"{size_before} {}",ui.get_tool_size());
                ui.invoke_edit_action(EditAction::Undo);
                drag_photo((0.605,0.7),(0.605,0.7));
                assert!(ui.get_shape_selected()&&ui.get_draw_tool()==DrawTool::Cover,"a click picks the topmost shape");
                press_key(&ui,slint::platform::Key::Escape.into());
                drag_photo((0.4,0.3),(0.4,0.3));
                assert!(ui.get_shape_selected()&&(ui.get_draw_tool(),ui.get_draw_color())==(DrawTool::Arrow,shade(0xe5322d)));
                ui.set_draw_color(shade(0x2f7fe8));ui.invoke_draw_styled(0);
                drag_photo((0.6,0.4),(0.6,0.2));
            }
            284 => {
                snapshot(&ui,"editor-annotate-selected");
                let photo=ui.get_photo().to_rgba8().unwrap();
                let at=|x:f32,y:f32| {let place=((y*photo.height() as f32) as usize*photo.width() as usize+(x*photo.width() as f32) as usize)*4;photo.as_bytes()[place..place+3].to_vec()};
                assert_eq!(at(0.4,0.2),[0x2f,0x7f,0xe8]);
                assert_ne!(at(0.4,0.3),[0xe5,0x32,0x2d]);
                // A right click calls the drag off.
                let grips=|| ui.get_grips().iter().map(|grip|(grip.x,grip.y)).collect::<Vec<_>>();
                let before=grips();
                ui.invoke_edit_pointer(0,0.4,0.2);ui.invoke_edit_pointer(1,0.4,0.6);
                assert!(ui.get_gesture_active()&&grips()!=before);
                ui.invoke_edit_pointer(3,0.,0.);
                assert!(!ui.get_gesture_active()&&grips()==before);
                press_key(&ui,slint::platform::Key::Delete.into());
                assert!(!ui.get_shape_selected());
            }
            285 => {
                let photo=ui.get_photo().to_rgba8().unwrap();
                let place=((0.2*photo.height() as f32) as usize*photo.width() as usize+(0.4*photo.width() as f32) as usize)*4;
                assert_ne!(photo.as_bytes()[place..place+3],[0x2f,0x7f,0xe8]);
                // Turned, the text is still where it is seen, and typing changes it in one step.
                ui.invoke_edit_action(EditAction::Rotate);
            }
            286 => {
                drag_photo((0.3,0.5),(0.3,0.5));
                assert!(ui.get_shape_selected()&&ui.get_draw_tool()==DrawTool::Text);
                // Another click on it changes the words.
                drag_photo((0.3,0.5),(0.3,0.5));
                assert!(ui.get_typing()&&ui.get_draw_text()=="微光 Glint");
                ui.set_draw_text("微光 12\n第二行\n第三行\n第四行".into());
                // The text in the picture is empty until the typing ends.
                move_pointer(size.width/2.,size.height/2.);move_pointer(size.width*0.4,size.height*0.4);
            }
            287 => {
                snapshot(&ui,"editor-typing-again");
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_typing());
            }
            288 => {
                snapshot(&ui,"editor-typed-again");
                drag_photo((0.3,0.5),(0.3,0.5));
                assert!(ui.get_shape_selected()&&ui.get_draw_tool()==DrawTool::Text);
                let middle=|| ui.get_grips().iter().fold((0.,0.),|sum,grip|(sum.0+grip.x/4.,sum.1+grip.y/4.));
                let before=middle();
                drag_photo((0.3,0.5),(0.5,0.3));
                let after=middle();
                assert!((after.0-before.0-0.2_f32).abs()<0.01&&(after.1-before.1+0.2_f32).abs()<0.01,"{before:?} {after:?}");
            }
            289 => {
                snapshot(&ui,"editor-annotate-turned");
                // The move, the typing and the turn. Undoing a turn locks editing until it shows.
                for _ in 0..3 {ui.invoke_edit_action(EditAction::Undo);}
                assert!(!ui.get_shape_selected());
            }
            290 => {
                // The deletion, the tip, the color, the corner and the first move.
                for _ in 0..5 {ui.invoke_edit_action(EditAction::Undo);}
                snapshot(&ui,"editor-annotate");
                ui.invoke_edit_action(EditAction::Undo);ui.invoke_edit_action(EditAction::Undo);
                assert!(ui.get_can_undo(),"the arrow is a step of its own");
                ui.invoke_edit_action(EditAction::Undo);
                assert!(!ui.get_can_undo()&&!ui.get_edit_dirty());
                // The third tool, a solid cover, along a brush.
                click_tool(-80.);
                click((size.width-598.)/2.+156.,size.height-141.);
                click((size.width-318.)/2.+276.,size.height-141.);
                assert_eq!((ui.get_draw_tool(),ui.get_cover_style(),ui.get_cover_brush()),(DrawTool::Cover,2,true));
            }
            291 => {
                ui.invoke_edit_pointer(0,0.2,0.3);
                for step in 1..=20 {ui.invoke_edit_pointer(1,0.2+step as f32*0.03,0.3);}
                assert_eq!(ui.get_drawn(),4);
                snapshot(&ui,"editor-brush-stroke");
                ui.invoke_edit_pointer(2,0.8,0.3);
                assert!(ui.get_edit_dirty());
            }
            292 => {
                assert_eq!(ui.get_drawn(),0);
                let photo=ui.get_photo().to_rgba8().unwrap();
                let at=|x:f32,y:f32| {let place=((y*photo.height() as f32) as usize*photo.width() as usize+(x*photo.width() as f32) as usize)*4;photo.as_bytes()[place..place+3].to_vec()};
                assert_eq!((at(0.5,0.3),at(0.19,0.32)),(vec![0x1b,0x1f,0x27],vec![0x1b,0x1f,0x27]));
                assert_ne!(at(0.5,0.37),[0x1b,0x1f,0x27]);
                snapshot(&ui,"editor-brush");
                // Picked up again, it can become a mosaic with tiles of another size.
                drag_photo((0.5,0.3),(0.5,0.3));
                assert!(ui.get_shape_selected()&&ui.get_cover_brush());
                click((size.width-600.)/2.+46.,size.height-141.);
                assert_eq!(ui.get_cover_style(),0);
                for grain in [40.,80.] {ui.set_cover_grain(grain);ui.invoke_draw_styled(2);}
                ui.invoke_adjust_finished();
            }
            293 => {
                snapshot(&ui,"editor-mosaic");
                let photo=ui.get_photo().to_rgba8().unwrap();
                let place=((0.3*photo.height() as f32) as usize*photo.width() as usize+photo.width() as usize/2)*4;
                assert_ne!(photo.as_bytes()[place..place+3],[0x1b,0x1f,0x27]);
                ui.set_cover_style(1);ui.invoke_draw_styled(2);ui.invoke_adjust_finished();
            }
            294 => {
                snapshot(&ui,"editor-blur");
                // The blur, the tile size, the mosaic and the stroke.
                for _ in 0..4 {assert!(ui.get_can_undo());ui.invoke_edit_action(EditAction::Undo);}
                assert!(!ui.get_can_undo()&&!ui.get_edit_dirty());
                ui.set_cover_style(0);ui.set_cover_brush(false);ui.set_cover_grain(30.);
                // The highlighter, in its own size and color.
                click_tool(-180.);
                assert_eq!((ui.get_draw_tool(),ui.get_draw_color(),ui.get_tool_size()),(DrawTool::Highlighter,shade(0xffc21a),30.));
                ui.invoke_edit_pointer(0,0.1,0.52);
                for step in 1..=20 {ui.invoke_edit_pointer(1,0.1+step as f32*0.03,0.52);}
                assert_eq!((ui.get_drawn(),ui.get_drawn_alpha()),(5,0.5));
                ui.invoke_edit_pointer(2,0.7,0.52);
                click_tool(-280.);
                assert_eq!((ui.get_draw_tool(),ui.get_draw_color()),(DrawTool::Pen,shade(0xe5322d)));
                ui.invoke_edit_pointer(0,0.1,0.8);
                for step in 1..=30 {ui.invoke_edit_pointer(1,0.1+step as f32*0.01,0.8+(step as f32*0.6).sin()*0.05);}
                assert_eq!(ui.get_drawn(),1);
                ui.invoke_edit_pointer(2,0.4,0.8);
                // A loop that ends where it began, on another stroke, is not a click.
                for (kind,x,y) in [(0,0.4,0.52),(1,0.5,0.6),(1,0.4,0.7),(1,0.3,0.6),(2,0.4,0.52)] {ui.invoke_edit_pointer(kind,x,y);}
                assert!(ui.get_drawn()==1&&!ui.get_shape_selected());
                ui.invoke_edit_action(EditAction::Undo);
            }
            295 => {
                click_tool(127.);
                drag_photo((0.1,0.1),(0.3,0.3));
                click_tool(173.);
                click_tool(282.);
                assert!(ui.get_palette_open());
                click(palette.0+325.+30.*4.,palette.1+232.);
                assert_eq!((ui.get_draw_tool(),ui.get_draw_color()),(DrawTool::Ellipse,shade(0x2f7fe8)));
                drag_photo((0.4,0.1),(0.6,0.3));
                click_tool(219.);
                assert_eq!(ui.get_draw_tool(),DrawTool::Number);
                for x in [0.5,0.6,0.7] {drag_photo((x,0.8),(x,0.8));}
                click_tool(35.);
                ui.set_text_backing(1);
                drag_photo((0.7,0.2),(0.7,0.2));
                press_key(&ui,"底".into());
                // The zoom controls leave the keyboard with the text.
                click(size.width-72.,44.+top(&ui));
            }
            296 => {
                if ui.get_draw_text()=="底" {press_key(&ui,"色".into());return;}
                assert_eq!(ui.get_draw_text(),"底色");
                snapshot(&ui,"editor-tools");
                click(20.,size.height/2.);
                assert!(!ui.get_typing()&&ui.get_editing(),"a press beside the photo ends the typing");
            }
            297 => {
                snapshot(&ui,"editor-tools-drawn");
                let photo=ui.get_photo().to_rgba8().unwrap();
                let at=|x:f32,y:f32| {let place=((y*photo.height() as f32) as usize*photo.width() as usize+(x*photo.width() as f32) as usize)*4;photo.as_bytes()[place..place+3].to_vec()};
                assert_eq!((at(0.1,0.2),at(0.2,0.1)),(vec![0xe5,0x32,0x2d],vec![0xe5,0x32,0x2d]));
                assert_eq!((at(0.4,0.2),at(0.5,0.3)),(vec![0x2f,0x7f,0xe8],vec![0x2f,0x7f,0xe8]));
                assert_ne!(at(0.5,0.2),[0x2f,0x7f,0xe8]);
                let marked=at(0.3,0.52);
                assert!(marked[0]>marked[2]+40,"{marked:?}");
                // The middle of a frame is free, and its line can be picked up.
                assert_photo_cursor(&ui,(0.2,0.2),"BuiltIn(Text)");
                drag_photo((0.1,0.2),(0.1,0.2));
                assert!(ui.get_shape_selected()&&ui.get_draw_tool()==DrawTool::Rectangle);
                press_key(&ui,slint::platform::Key::Delete.into());
                // Every tool left one step.
                for _ in 0..9 {assert!(ui.get_can_undo());ui.invoke_edit_action(EditAction::Undo);}
                assert!(!ui.get_can_undo()&&!ui.get_edit_dirty());
                ui.set_text_backing(0);
                open_tab(1);
                ui.set_shadows(60.);ui.set_highlights(-40.);ui.set_sharpness(70.);
                ui.invoke_adjust_preview();ui.invoke_adjust_finished();
            }
            298 => {
                snapshot(&ui,"editor-tones");
                assert_eq!((ui.get_shadows(),ui.get_highlights(),ui.get_sharpness()),(60.,-40.,70.));
                ui.invoke_edit_action(EditAction::Undo);
                assert_eq!((ui.get_shadows(),ui.get_edit_dirty()),(0.,false));
                ui.invoke_leave_editor();
                assert!(!ui.get_editing());
            }
            299 => {
                ui.invoke_enter_editor();
            }
            300 => {
                open_tab(1);
                ui.set_brightness(30.);ui.set_warmth(20.);ui.invoke_adjust_preview();ui.invoke_adjust_finished();
                click_tool(-16.);
                assert_eq!((ui.get_brightness(),ui.get_warmth(),ui.get_edit_dirty()),(0.,0.,false));
            }
            301 => {
                ui.invoke_edit_action(EditAction::Undo);
                assert_eq!((ui.get_brightness(),ui.get_warmth()),(30.,20.),"a reset is one step");
                ui.invoke_edit_action(EditAction::Undo);
            }
            302 => {
                open_tab(2);
                click_tool(-230.);
                assert_eq!((ui.get_draw_tool(),ui.get_draw_color()),(DrawTool::Marker,shade(0x2f7fe8)));
                ui.invoke_edit_pointer(0,0.1,0.3);
                for step in 1..=20 {ui.invoke_edit_pointer(1,0.1+step as f32*0.03,0.3);}
                ui.invoke_edit_pointer(2,0.7,0.3);
            }
            303 => {
                click_tool(-130.);
                assert_eq!(ui.get_draw_tool(),DrawTool::Pencil);
                ui.set_tool_size(12.);
                ui.invoke_edit_pointer(0,0.1,0.6);
                for step in 1..=20 {ui.invoke_edit_pointer(1,0.1+step as f32*0.03,0.6);}
                ui.invoke_edit_pointer(2,0.7,0.6);
            }
            304 => {
                drag_photo((0.4,0.6),(0.4,0.6));
                assert!(ui.get_shape_selected());
                // A typed thickness and then a press on the slider are two steps.
                click(size.width/2.+78.,size.height-140.);
                replace_focused_text(&ui,"30");
                assert_eq!(ui.get_tool_size(),30.);
                click(size.width/2.-78.,size.height-140.);
                assert!(ui.get_tool_size()<15.,"{}",ui.get_tool_size());
                ui.invoke_edit_action(EditAction::Undo);
                drag_photo((0.4,0.6),(0.4,0.6));
                assert_eq!(ui.get_tool_size(),30.,"the typed thickness stays");
                ui.invoke_edit_action(EditAction::Undo);
                drag_photo((0.4,0.6),(0.4,0.6));
                assert_eq!(ui.get_tool_size(),12.);
                click_tool(282.);
                // A drag after typing is a step of its own.
                click(palette.0+560.,palette.1+71.);
                replace_focused_text(&ui,"200");
                click(palette.0+338.+80.,palette.1+104.);
                assert!(ui.get_draw_color().green()>100&&ui.get_draw_color().red()==200);
                ui.invoke_edit_action(EditAction::Undo);
                click(palette.0+328.,palette.1+32.);
                assert!(ui.get_palette_open());
                assert!(ui.get_photo_colors().row_count()>0);
                // Red and green at their ends and blue at its start make yellow.
                click(palette.0+338.+173.,palette.1+71.);click(palette.0+338.+173.,palette.1+104.);click(palette.0+339.,palette.1+137.);
                let picked=ui.get_draw_color();
                assert!(picked.red()>245&&picked.green()>245&&picked.blue()<10,"{picked:?}");
                let kept=ui.get_saved_colors().row_count();
                click(palette.0+325.+30.*kept as f32,palette.1+232.);
                assert_eq!((ui.get_saved_colors().row_count(),ui.get_saved_colors().row_data(0)),(kept+1,Some(picked)));
                assert!(std::fs::read_to_string(crate::window_state::settings_file("colors.txt").unwrap()).unwrap().starts_with(&*ui.invoke_color_name(picked)));
                snapshot(&ui,"editor-palette");
                // Another window keeps a color meanwhile, which removing one here must not lose.
                let colors=crate::window_state::settings_file("colors.txt").unwrap();
                let before=std::fs::read_to_string(&colors).unwrap();
                std::fs::write(&colors,format!("{before}123456\n")).unwrap();
                right_click(palette.0+325.,palette.1+232.);
                assert_eq!((ui.get_saved_colors().row_count(),ui.get_saved_colors().row_data(kept)),(kept+1,Some(shade(0x123456))));
                right_click(palette.0+325.+30.*kept as f32,palette.1+232.);
                assert_eq!(ui.get_saved_colors().row_count(),kept);
                click(palette.0+16.+264.,palette.1+16.+126.);
                let dark=ui.get_draw_color();
                assert!(dark.red()<40&&dark!=picked,"{dark:?}");
                // The left half of the swatch goes back to the color at the start.
                click(palette.0+328.,palette.1+32.);
                assert_eq!(ui.get_draw_color(),shade(0x1b1f27));
                // The middle of the last track.
                click(palette.0+380.+66.,palette.1+170.);
                assert!((ui.get_draw_opacity()-50.).abs()<=1.,"{}",ui.get_draw_opacity());
                move_pointer(size.width/2.-180.,size.height-72.);
            }
            305 => {
                snapshot(&ui,"editor-palette-custom");
                let photo=ui.get_photo().to_rgba8().unwrap();
                let row=(photo.height() as f32*0.6) as usize*photo.width() as usize;
                let line=&photo.as_slice()[row..row+photo.width() as usize];
                assert!(line.iter().any(|pixel| pixel.r>170&&pixel.g<60),"undoing the drag keeps the typed red");
                assert!(!line.iter().any(|pixel| pixel.r>170&&pixel.b<60&&pixel.g>95),"the drag is undone");
                click(palette.0+560.,palette.1+71.);
                replace_focused_text(&ui,"200");
                assert_eq!(ui.get_draw_color(),shade(0xc81f27));
                replace_focused_text(&ui,"300");
                assert_eq!(ui.get_draw_color().red(),200,"a number that is too high is not taken");
                click(palette.0+430.,palette.1+32.);
                replace_focused_text(&ui,"12ab34");
                assert_eq!((ui.get_draw_color(),ui.get_palette_open()),(shade(0x12ab34),true));
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_palette_open()&&ui.get_editing());
                move_pointer(size.width/2.-180.,size.height-72.);
            }
            306 => {
            }
            307 => {
                // The tip appears after a short rest, so not at the step before this one.
                let frame=ui.window().take_snapshot().unwrap();
                let dpi=ui.window().scale_factor();
                let column=((size.width/2.-180.)*dpi) as usize;
                let light=((size.height-160.)*dpi) as usize..((size.height-100.)*dpi) as usize;
                // Panels are whiter than the glass around them.
                let light=light.filter(|row| {
                    let place=(row*frame.width() as usize+column)*4;
                    frame.as_bytes()[place+2]>=248
                }).count();
                // It fades in, which takes longer on a busy computer. Without it this stage never ends.
                if light as f32<=10.*dpi {return;}
                snapshot(&ui,"editor-tip");
                click_tool(282.);
                click(palette.0+564.,palette.1+32.);
                assert!(ui.get_sampling()&&!ui.get_palette_open());
                drag_photo((0.4,0.3),(0.4,0.3));
                let photo=ui.get_photo().to_rgba8().unwrap();
                let place=((0.3*photo.height() as f32) as usize*photo.width() as usize+(0.4*photo.width() as f32) as usize)*4;
                let found=&photo.as_bytes()[place..place+3];
                let taken=ui.get_draw_color();
                assert!(!ui.get_sampling()&&!ui.get_shape_selected());
                assert_eq!(found,[taken.red(),taken.green(),taken.blue()]);
                click_tool(-30.);
                assert_eq!(ui.get_draw_tool(),DrawTool::Eraser);
                assert_photo_cursor(&ui,(0.4,0.3),"BuiltIn(None)");
                // One quick drag over both lines.
                drag_photo((0.5,0.1),(0.5,0.9));
                assert!(ui.get_can_undo()&&!ui.get_edit_dirty());
            }
            308 => {
                snapshot(&ui,"editor-erased");
                ui.invoke_edit_action(EditAction::Undo);ui.invoke_edit_action(EditAction::Undo);
            }
            309 => {
                snapshot(&ui,"editor-pens");
                ui.invoke_edit_action(EditAction::Undo);ui.invoke_edit_action(EditAction::Undo);ui.invoke_edit_action(EditAction::Undo);
                assert!(!ui.get_edit_dirty());
                ui.invoke_leave_editor();
                assert!(!ui.get_editing());
            }
            310 => {
                ui.invoke_enter_editor();
            }
            311 => {
                open_tab(2);click_tool(35.);
                drag_photo((0.3,0.3),(0.3,0.3));
                assert!(ui.get_typing());
            }
            312 => {
                press_key(&ui,"a".into());
                click_tool(282.);
                assert!(ui.get_palette_open());
            }
            313 => {
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_palette_open()&&ui.get_typing(),"Esc closes the palette before it ends the typing");
                press_control(&ui,",");
                assert!(ui.get_settings_open()&&ui.get_typing(),"the settings open while typing");
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_settings_open()&&ui.get_typing(),"and Esc closes them first");
                press_key(&ui,"b".into());
                click_tool(282.);
                click(palette.0+564.,palette.1+32.);
                assert!(ui.get_sampling());
            }
            314 => {
                click(40.,size.height/2.);
                assert!(ui.get_sampling()&&ui.get_typing(),"beside the photo there is no color");
            }
            315 => {
                press_key(&ui,"c".into());
                assert_eq!(ui.get_draw_text(),"abc","the typing keeps the keyboard");
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_sampling()&&ui.get_typing());
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_typing()&&ui.get_editing());
            }
            316 => {
                ui.invoke_edit_action(EditAction::Undo);
                click_tool(-280.);
                ui.invoke_edit_pointer(0,0.2,0.98);ui.invoke_edit_pointer(1,0.8,0.98);ui.invoke_edit_pointer(2,0.8,0.98);
            }
            317 => {
                click_tool(-30.);
                ui.invoke_edit_pointer(0,0.05,0.5);
                for (x,y) in [(0.05,1.4),(0.9,1.4)] {ui.invoke_edit_pointer(1,x,y);}
                assert!(ui.get_edit_dirty(),"nothing is erased beside the photo");
                ui.invoke_edit_pointer(2,0.9,1.4);
                assert!(!ui.get_gesture_active(),"a release beside the photo ends the drag too");
                ui.invoke_edit_pointer(0,0.9,0.5);
                ui.invoke_edit_pointer(1,0.5,0.98);ui.invoke_edit_pointer(2,0.5,0.98);
                assert!(ui.get_can_undo()&&!ui.get_edit_dirty());
                ui.invoke_leave_editor();
                assert!(!ui.get_editing());
            }
            318 => {
                let saved=|| std::fs::read_to_string(crate::window_state::settings_file("settings.txt").unwrap()).unwrap();
                ui.set_sort_order(4);
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Control.into()});
                press_key(&ui,",".into());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Control.into()});
                assert!(ui.get_settings_open());
                assert_eq!(ui.get_sort_order(),0,"the settings look up the order themselves");
                snapshot(&ui,"settings");
                // The last choice of the first row is English, and the last of the third turns photos.
                let row=|number:f32| 80.+top(&ui)+14.+32.+20.+number*40.;
                click(size.width-75.,row(0.));
                assert_eq!(ui.get_language(),2);
                assert_eq!(say!("{} 秒","{} s",3),"3 s");
                click(size.width-90.,row(2.));
                assert!(ui.get_wheel_browses());
                assert!(saved().contains("language=en")&&saved().contains("wheel=browse"),"{}",saved());
                let kept=ui.get_keep_view();
                click(size.width-61.,row(3.));
                assert_eq!(ui.get_keep_view(),!kept,"a switch turns with one click");
                click(size.width-61.,row(3.));
                assert_eq!(ui.get_keep_view(),kept);
            }
            319 => {
                snapshot(&ui,"settings-english");
                // The information takes the place of the settings, and the settings that of the information.
                press_key(&ui,"i".into());
                assert!(!ui.get_settings_open()&&ui.get_info_open());
                ui.invoke_act(PhotoAction::Settings);
                press_key(&ui,"i".into());
                assert!(!ui.get_settings_open()&&ui.get_info_open());
                press_key(&ui,"i".into());
                assert!(!ui.get_info_open());
                ui.invoke_act(PhotoAction::Settings);
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_settings_open());
                right_click(300.,150.);
            }
            320 => {
                snapshot(&ui,"photo-menu-english");
                press_key(&ui,slint::platform::Key::Escape.into());
                ui.invoke_enter_editor();
            }
            321 => {
                snapshot(&ui,"editor-english");
                ui.invoke_select_edit_tab(1);
            }
            322 => {
                snapshot(&ui,"editor-adjust-english");
                ui.invoke_leave_editor();
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(Path::new("test-output/縮放測試/a.png").canonicalize().unwrap()));
            }
            323 => {
                assert_eq!(ui.get_filename(),"a.png");
                let position=slint::LogicalPosition::new(size.width/2.,size.height/2.);
                let scroll=|delta_y| ui.window().dispatch_event(slint::platform::WindowEvent::PointerScrolled {position,delta_x:0.,delta_y});
                move_pointer(position.x,position.y);
                scroll(-20.);
                assert_eq!(ui.get_current(),0,"a touchpad needs a notch of travel");
                scroll(-40.);
                assert_eq!((ui.get_current(),ui.get_fit()),(1,true));
            }
            324 => {
                ui.set_language(1);ui.set_wheel_browses(false);
                ui.invoke_settings_changed();
                assert_eq!(say!("{} 秒","{} s",3),"3 秒");
            }
            325 => {
                ui.invoke_enter_editor();
            }
            326 => {
                click_degrees();replace_focused_text(&ui,"3");press_key(&ui,"0".into());
            }
            327 => {
                // Out of range, but the 3 on the way there was not.
                assert!(ui.get_straightening()==3.&&ui.get_leveling());
                press_key(&ui,slint::platform::Key::Return.into());
                assert!(!ui.get_leveling()&&ui.get_can_undo());
                ui.invoke_edit_action(EditAction::Undo);
            }
            328 => {
                assert_eq!(ui.get_straightening(),0.);
                replace_focused_text(&ui,"3.46");
            }
            329 => {
                assert!(ui.get_straightening()==3.5&&ui.get_leveling());
                press_key(&ui,slint::platform::Key::Return.into());
                assert!(!ui.get_leveling());
                ui.invoke_edit_action(EditAction::Undo);
                assert!(!ui.get_edit_dirty(),"typing one number is one step");
            }
            330 => {
                ui.invoke_select_edit_tab(2);
                ui.invoke_pick_tool(DrawTool::Text);
                right_click(size.width/2.-60.,size.height*0.4);
                assert!(!ui.get_can_undo()&&!ui.get_typing(),"only the left button draws");
                // It opened the menu of the photo.
                press_key(&ui,slint::platform::Key::Escape.into());
                ui.invoke_pick_tool(DrawTool::Arrow);
                let position=slint::LogicalPosition::new(size.width/2.-60.,size.height*0.4);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position,button:slint::platform::PointerEventButton::Left});
                move_pointer(size.width/2.+60.,position.y);
                assert!(ui.get_gesture_active()&&ui.get_drawn()==1);
                right_click(size.width/2.+60.,position.y);
                assert!(!ui.get_gesture_active()&&ui.get_drawn()==0,"another button calls the drag off");
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position,button:slint::platform::PointerEventButton::Left});
                assert!(!ui.get_can_undo());
                ui.invoke_leave_editor();
                assert!(!ui.get_editing()&&!ui.get_leveling());
            }
            331 => {
                ui.set_wheel_browses(true);
                ui.invoke_act(PhotoAction::Settings);
            }
            332 => {
                let current=ui.get_current();
                let unmoved=|x,y| for delta_y in [60.,-60.] {
                    let position=slint::LogicalPosition::new(x,y);
                    ui.window().dispatch_event(slint::platform::WindowEvent::PointerScrolled {position,delta_x:0.,delta_y});
                    assert_eq!((ui.get_current(),ui.get_loading(),ui.get_fit()),(current,false,true),"the wheel must not reach the photo behind a panel");
                };
                unmoved(size.width-100.,200.);
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_settings_open());
                // The dialog takes the place of the panel, and the keyboard with it.
                ui.invoke_act(PhotoAction::Settings);
                assert!(ui.get_settings_open());
                ui.invoke_act(PhotoAction::Share);
                assert!(ui.get_share_open()&&!ui.get_settings_open());
                unmoved(size.width/2.,size.height/2.);
                press_key(&ui,slint::platform::Key::Escape.into());
                ui.set_wheel_browses(false);
            }
            333 => {
                // The middle caption button restores, then maximizes again for the saved placement.
                assert!(ui.get_window_maximized()); snapshot(&ui, "title-maximized");
                click(size.width-69.,16.);
            }
            334 => {
                // Slint may not learn of it on Linux, but the button must.
                if ui.get_window_maximized() {return;}
                assert!(cfg!(target_os="linux")||!ui.window().is_maximized());
                click(size.width-69.,16.);
            }
            335 => {if !ui.get_window_maximized() {return;}}
            336 => {
                let folder=PathBuf::from("test-output/放大測試");
                let _=std::fs::remove_dir_all(&folder);
                std::fs::create_dir_all(&folder).unwrap();
                let photo=photo_with_preview((9000,6000),[230,20,20],[230,20,20]);
                for number in 1..=2 {std::fs::write(folder.join(format!("{number}.jpg")),&photo).unwrap();}
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(folder.join("1.jpg").canonicalize().unwrap()));
            }
            337 => {
                // Only the pixels a monitor can show, until something needs them all.
                assert_eq!((ui.get_filename().as_str(),ui.get_image_width()),("1.jpg",9000));
                assert!(ui.get_photo().size().width<9000,"a large photo is decoded at the size of the screen");
                let path=PathBuf::from(ui.get_folder_label().as_str()).join("1.jpg");
                assert_eq!(detail::Shown::new(&ui,&path).unwrap().whole().unwrap().width(),9000);
                press_key(&ui,"c".into());
                assert!(ui.get_pair_open());
            }
            338 => {
                assert!(ui.get_photo().size().width<9000&&ui.get_pinned_photo().size().width<9000);
                press_key(&ui,"1".into());
            }
            339 => {
                if ui.get_photo().size().width!=9000||ui.get_pinned_photo().size().width!=9000 {return;}
                assert_eq!((ui.get_zoom(),ui.get_fit(),ui.get_image_width()),(1.,false,9000),"the view stays");
                snapshot(&ui,"zoomed-whole");
                for x in [0.25,0.75] {
                    let color=shown_at(&ui,x,0.5);
                    assert!(color.iter().zip([230,20,20]).all(|(shown,saved)|shown.abs_diff(saved)<3),"{color:?}");
                }
            }
            340 => {
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_pair_open());
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("test-output/縮放測試/b.png").canonicalize().unwrap()));
            }
            341 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_total()),("b.png",3));
                ui.invoke_reset_view();
                // The middle of the window is not a side.
                click(size.width/2.,size.height/2.);
                assert_eq!(ui.get_current(),1);
                // Far from the button, both above and below it.
                click(size.width-150.,size.height*0.3);
                assert_eq!(ui.get_current(),2,"a click near the right side opens the next photo");
            }
            342 => {
                snapshot(&ui,"side-last");
                click(size.width-150.,size.height*0.3);
                assert_eq!(ui.get_current(),2,"there is no photo after the last one");
                assert_eq!(format!("{:?}",ui.get_canvas_cursor()),"BuiltIn(Default)");
                click(3.,size.height*0.7);
                assert_eq!(ui.get_current(),1,"the edge of the window counts too");
            }
            343 => {
                move_pointer(150.,size.height*0.3);
                snapshot(&ui,"side-hover");
                click(150.,size.height*0.3);
                assert_eq!(ui.get_current(),0);
            }
            344 => {
                // Dragging an enlarged photo from a side moves it.
                ui.set_fit(false);ui.set_zoom(3.);
                let start=slint::LogicalPosition::new(size.width-150.,size.height*0.3);
                let end=slint::LogicalPosition::new(start.x-60.,start.y);
                move_pointer(start.x,start.y);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position:start,button:slint::platform::PointerEventButton::Left});
                move_pointer(end.x,end.y);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position:end,button:slint::platform::PointerEventButton::Left});
                assert_eq!((ui.get_current(),ui.get_loading()),(0,false),"a drag must not change photos");
                assert!((ui.get_pan_x()+60.).abs()<1.,"{}",ui.get_pan_x());
                move_pointer(start.x,start.y);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position:start,button:slint::platform::PointerEventButton::Left});
                move_pointer(end.x,end.y);
                move_pointer(start.x,start.y);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position:start,button:slint::platform::PointerEventButton::Left});
                assert_eq!((ui.get_current(),ui.get_loading()),(0,false),"nor one that returns to where it began");
                ui.invoke_reset_view();
                press_native_side_button(&ui,false);
            }
            345 => {
                assert_eq!(ui.get_current(),1,"the forward button of the mouse opens the next photo");
                press_native_side_button(&ui,true);
            }
            346 => {
                assert_eq!(ui.get_current(),0,"the back button of the mouse opens the previous photo");
                ui.invoke_act(PhotoAction::Share);
                press_native_side_button(&ui,false);
            }
            347 => {
                assert_eq!(ui.get_current(),0,"the photo behind a dialog must stay");
                press_key(&ui,slint::platform::Key::Escape.into());
                ui.invoke_enter_editor();
            }
            348 => {
                click(size.width-150.,size.height*0.3);
                press_native_side_button(&ui,false);
            }
            349 => {
                assert!(ui.get_editing()&&ui.get_current()==0,"the editor keeps its photo");
                ui.invoke_leave_editor();
                assert!(!ui.get_editing());
            }
            350 => {press_key(&ui,"i".into());assert!(ui.get_info_open());}
            351 => {
                click(size.width-275.,size.height*0.5);
                assert_eq!((ui.get_current(),ui.get_loading()),(0,false),"the info panel is not a side");
                press_key(&ui,"i".into());
            }
            352 => {click(size.width-150.,size.height*0.3);assert_eq!(ui.get_current(),1);}
            353 => {
                // Below, so that the menu leaves the place of the last press free.
                right_click(size.width-150.,size.height*0.3+60.);
                click(size.width-150.,size.height*0.3);
                assert_eq!((ui.get_current(),ui.get_loading()),(1,false),"the click that closes the menu does nothing else");
            }
            354 => {
                press_key(&ui,slint::platform::Key::Escape.into());
                assert_eq!(ui.get_update_stage(),UpdateStage::None);
                ui.set_update_version("99.0.0".into());ui.set_update_stage(UpdateStage::Available);
                assert!(!ui.get_update_shown());
                ui.invoke_show_update();
                assert!(ui.get_update_shown());
            }
            355 => {
                snapshot(&ui,"update-available");
                click(ui.get_update_end()-55.,size.height-56.);
                assert_eq!(ui.get_update_stage(),UpdateStage::Downloading,"the button starts the download");
                ui.set_update_progress(0.4);
            }
            356 => {
                snapshot(&ui,"update-downloading");
                assert!(ui.get_update_shown());
                click(ui.get_update_end()-33.,size.height-56.);
                assert!(ui.get_update_stage()==UpdateStage::Available&&!ui.get_update_shown(),"cancelling offers it again later");
                ui.set_update_failure("無法連線到 GitHub".into());ui.invoke_show_update();
                snapshot(&ui,"update-failed");
                click(ui.get_update_end()-68.,size.height-56.);
                assert!(ui.get_update_stage()==UpdateStage::Downloading&&ui.get_update_failure()=="","it can be tried again");
                click(ui.get_update_end()-33.,size.height-56.);
                assert_eq!(ui.get_update_stage(),UpdateStage::Available);
                right_click(300.,150.);
            }
            357 => {
                snapshot(&ui,"update-menu");
                // The first entry of the menu, above the others.
                let upper=(size.height-(MENU_ENTRIES+1.)*30.-5.*9.-16.-8.).min(150.);
                click(400.,upper+8.+15.);
                assert_eq!(ui.get_update_stage(),UpdateStage::Downloading);
                ui.set_update_stage(UpdateStage::Ready);
            }
            358 => {
                snapshot(&ui,"update-ready");
                assert!(ui.get_update_shown());
                ui.invoke_show_toast("a".into(),false);
                assert!(!ui.get_update_shown(),"one message at a time");
                ui.invoke_show_toast("".into(),false);
                assert!(ui.get_update_shown());
                click(ui.get_update_end()-24.,size.height-56.);
                assert!(!ui.get_update_shown()&&ui.get_update_stage()==UpdateStage::Ready,"dismissing keeps the update");
                ui.set_offer_default_app(true);
                let weak=ui.as_weak();
                ui.on_open_default_apps(move||weak.unwrap().set_offer_default_app(false));
                ui.invoke_act(PhotoAction::Settings);
            }
            359 => {
                snapshot(&ui,"update-settings");
                // Below the row for the newer version.
                click(size.width-73.,80.+top(&ui)+14.+32.+20.+6.*40.);
                assert!(!ui.get_offer_default_app()&&ui.get_settings_open(),"the button opens the page of Windows");
                let weak=ui.as_weak();
                ui.on_check_default_app(move||weak.unwrap().set_offer_default_app(true));
                let passed_on=drop_event(&slint::winit_030::winit::event::WindowEvent::Focused(true));
                assert!(ui.get_offer_default_app(),"coming back from Windows looks again");
                assert!(matches!(passed_on,slint::winit_030::EventResult::Propagate),"Slint must hear that the window is active");
                assert!(ui.get_auto_update());
                if cfg!(windows) {
                    click(size.width-61.,80.+top(&ui)+14.+32.+20.+8.*40.);
                } else {
                    // Linux has no row for updates.
                    ui.set_auto_update(false);ui.invoke_settings_changed();
                }
                assert!(!ui.get_auto_update());
                let saved=std::fs::read_to_string(crate::window_state::settings_file("settings.txt").unwrap()).unwrap();
                assert!(saved.contains("auto-update=no"),"{saved}");
                ui.invoke_show_update();ui.set_update_stage(UpdateStage::Downloading);
                ui.set_auto_update(true);ui.invoke_settings_changed();
                assert!(ui.get_update_shown());
                ui.set_auto_update(false);ui.invoke_settings_changed();
                assert!(!ui.get_update_shown()&&ui.get_update_stage()==UpdateStage::Available,"switching it off stops the download");
                press_key(&ui,slint::platform::Key::Escape.into());
            }
            360 => {
                let folder=PathBuf::from("test-output/選取測試");
                let _=std::fs::remove_dir_all(&folder);
                std::fs::create_dir_all(&folder).unwrap();
                for (number,name) in ["a","b","c","d","e","f"].iter().enumerate() {
                    let shade=40*number as u8;
                    image::RgbImage::from_fn(640,480,|x,y|image::Rgb([shade,(x/3) as u8,(y/2) as u8])).save(folder.join(name).with_extension("png")).unwrap();
                }
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(folder.join("a.png").canonicalize().unwrap()));
            }
            361 => {
                assert_eq!((ui.get_total(),ui.get_marked_count()),(6,0));
                press_key(&ui," ".into());
                move_pointer(size.width/2.,size.height-10.);
            }
            362 => {}
            363 => {
                // With Ctrl a click on the strip selects, and the photo on screen stays.
                let left=(size.width-(6.*66.+32.))/2.;
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Control.into()});
                for place in [2.,3.,4.,3.] {click(left+12.+place*66.+16.+29.,size.height-67.);}
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Control.into()});
                assert_eq!((ui.get_current(),ui.get_marked_count()),(0,3));
                assert!(ui.get_thumbnails().iter().map(|thumb|thumb.marked).eq([true,false,true,false,true,false]));
                assert_eq!(ui.get_marked_pile().row_count(),3);
                move_pointer(size.width/2.,200.);
            }
            364 => {}
            365 => {
                snapshot(&ui,"selection");
                click(54.,size.height-116.-25.);
                assert!(ui.get_marked_open());
            }
            366 => {
                let photos=ui.get_marked_photos();
                assert!(photos.iter().map(|photo|photo.index).eq([0,2,4]));
                if photos.iter().any(|photo|photo.image.size().width!=384) {return;}
                snapshot(&ui,"selected-photos");
                for key in [slint::platform::Key::RightArrow,slint::platform::Key::Delete] {press_key(&ui,key.into());}
                assert!(ui.get_current()==0&&!ui.get_deleting(),"keys for the photo that is not on screen do nothing");
                // The cross of the last one takes it out, and a click on the second goes there.
                let tile=selected_tile(size.width);
                click(60.+2.*(tile+16.)+tile-22.,84.+top(&ui)+26.);
                assert_eq!((ui.get_marked_count(),ui.get_marked_open()),(2,true));
                click(60.+tile+16.+tile/2.,84.+top(&ui)+4.+tile*0.35);
                assert!(!ui.get_marked_open());
            }
            367 => {
                assert_eq!((ui.get_filename().as_str(),ui.get_marked(),ui.get_marked_count()),("c.png",true,2));
                click(54.,size.height-116.-25.);
                assert!(ui.get_marked_open());
                // The way back.
                click(60.,44.+top(&ui));
                assert!(!ui.get_marked_open()&&ui.get_marked_count()==2);
                click(54.,size.height-116.-25.);
                click(size.width-412.+6.+3.*86.+42.,44.+top(&ui));
                assert!(ui.get_deleting());
            }
            368 => {
                assert_eq!((ui.get_total(),ui.get_filename().as_str(),ui.get_marked_count()),(4,"d.png",0),"the photo after it takes its place");
                assert!(!ui.get_marked_open()&&ui.get_toast_undoable());
                assert_eq!(ui.get_toast_message(),"已把 2 張移到資源回收筒");
                snapshot(&ui,"selection-deleted");
                press_undo(&ui);
            }
            369 => {
                assert_eq!((ui.get_total(),ui.get_filename().as_str(),ui.get_marked_count()),(6,"a.png",2),"one step brings all of them back");
                std::fs::remove_dir_all("test-output/整理").unwrap();
                std::fs::create_dir_all("test-output/整理").unwrap();
                ui.invoke_open_marked();
                click(size.width-412.+6.+42.,44.+top(&ui));
                assert!(ui.get_filing());
            }
            370 => {
                assert_eq!((ui.get_total(),ui.get_filename().as_str(),ui.get_marked_count()),(4,"b.png",0));
                assert!(ui.get_status().starts_with("已移動 2 張："),"{}",ui.get_status());
                assert!(Path::new("test-output/整理/a.png").exists()&&!Path::new("test-output/選取測試/c.png").exists());
                press_key(&ui," ".into());
                ui.invoke_open_marked();
                press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_marked_open()&&ui.get_marked_count()==1,"leaving keeps the selection");
                ui.invoke_open_marked();
                click(size.width-412.+6.+4.*86.+19.,44.+top(&ui));
                assert!(!ui.get_marked_open()&&ui.get_marked_count()==0);
                assert_eq!(std::fs::read_dir("test-output/選取測試").unwrap().count(),4);
            }
            _ => unreachable!(),
        }
        stage += 1;
        if stage == 371 {
            std::fs::write("test-output/self-test.txt", "PASS: bundled HEIC/HEIF and common image formats; thumbnails and file drop; zoom, bounded panning and lazy photo information; composition/adjustment-only editor; crop handles, ratios, cancel and keyboard confirmation; persistent numeric adjustments, reset, original comparison and history; full-size export with unchanged source; compact layouts. All GUI checks ran on an isolated background desktop.\n").unwrap();
            slint::quit_event_loop().unwrap();
        }
    });
    timer
}
