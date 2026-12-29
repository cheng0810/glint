//! Checks how photos are viewed, in a window of its own beside the long integration run.
use crate::{
    AppWindow,
    self_test::{photo_position, press_key, report_failures, snapshot},
};
use slint::{
    ComponentHandle, LogicalPosition,
    platform::{Key, PointerEventButton, WindowEvent},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// The folder it opens: a photo that is first decoded at half its size, two of a camera's
/// proportions, and one that is smaller than the window.
pub(crate) fn fixtures() -> PathBuf {
    let folder = PathBuf::from("test-output/檢視 相片");
    std::fs::create_dir_all(&folder).unwrap();
    let striped = |width, height, shade: u8| {
        image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([shade, (x * 255 / width) as u8, (y * 255 / height) as u8])
        })
    };
    for (name, width, height, shade) in [
        ("1.jpg", 6000, 4000, 40),
        ("2.png", 1440, 960, 90),
        ("3.png", 1440, 960, 140),
        ("4.png", 600, 360, 190),
    ] {
        let photo = striped(width, height, shade);
        photo.save(folder.join(name)).unwrap();
    }
    folder
}

/// The color on screen at a place.
fn seen(ui: &AppWindow, position: LogicalPosition) -> [u8; 3] {
    let shown = ui.window().take_snapshot().unwrap();
    let position = position.to_physical(ui.window().scale_factor());
    let pixel = shown.as_slice()[(position.y as u32 * shown.width() + position.x as u32) as usize];
    [pixel.r, pixel.g, pixel.b]
}

/// Whether the photo reaches into its corner, whose pixels are nearly without green and blue.
fn square(ui: &AppWindow, shade: u8) -> bool {
    let corner = photo_position(ui, (0., 0.));
    let [red, green, blue] = seen(ui, LogicalPosition::new(corner.x + 1.5, corner.y + 1.5));
    red.abs_diff(shade) < 12 && green < 12 && blue < 12
}

fn point(ui: &AppWindow, position: LogicalPosition) {
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
}

fn press(ui: &AppWindow, position: LogicalPosition, button: PointerEventButton) {
    point(ui, position);
    let window = ui.window();
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
}

fn release(ui: &AppWindow, position: LogicalPosition, button: PointerEventButton) {
    let window = ui.window();
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
}

fn click(ui: &AppWindow, position: LogicalPosition) {
    press(ui, position, PointerEventButton::Left);
    release(ui, position, PointerEventButton::Left);
}

fn press_control(ui: &AppWindow, key: &str) {
    let text: slint::SharedString = Key::Control.into();
    let window = ui.window();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    press_key(ui, key.into());
    window.dispatch_event(WindowEvent::KeyReleased { text });
}

/// The middle of the photo's number, at the bottom right of the window.
fn number(ui: &AppWindow) -> LogicalPosition {
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    LogicalPosition::new(size.width - 36., size.height - 17.)
}

pub(crate) fn start(ui: &AppWindow) -> slint::Timer {
    report_failures();
    let timer = slint::Timer::default();
    let weak = ui.as_weak();
    let mut stage = 0;
    let started = Instant::now();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(200),
        move || {
            assert!(
                started.elapsed() < Duration::from_secs(90),
                "timed out at stage {stage}"
            );
            let ui = weak.unwrap();
            if ui.get_loading() || ui.get_picking() || ui.get_total() == 0 {
                return;
            }
            match stage {
                0 => ui.invoke_select_photo(1),
                1 => {
                    assert!(ui.get_display_scale() < 1.);
                    assert!(!square(&ui, 90), "a reduced photo has round corners");
                    ui.invoke_select_photo(3);
                }
                2 => {
                    assert_eq!(ui.get_display_scale(), 1.);
                    assert!(square(&ui, 190), "at 100% every pixel shows");
                    snapshot(&ui, "square-corners");
                    ui.set_fit(false);
                    ui.set_zoom(0.9);
                }
                3 => {
                    assert!(!square(&ui, 190));
                    point(&ui, number(&ui));
                }
                4 => {
                    assert!(!ui.get_dock_visible(), "the number is not for the strip");
                    click(&ui, number(&ui));
                    assert!(ui.get_number_typing());
                    // What was there is selected, so typing replaces it.
                    press_key(&ui, "9".into());
                    press_key(&ui, Key::Return.into());
                    assert!(ui.get_number_typing() && ui.get_number_invalid());
                    assert_eq!(ui.get_current(), 3);
                }
                5 => {
                    snapshot(&ui, "number-invalid");
                    press_key(&ui, Key::Backspace.into());
                    assert!(!ui.get_number_invalid());
                    press_key(&ui, "2".into());
                    press_key(&ui, Key::Return.into());
                    assert!(!ui.get_number_typing());
                    assert_eq!(ui.get_current(), 1);
                }
                6 => {
                    // The keyboard is back at the photo.
                    press_key(&ui, Key::Home.into());
                    assert_eq!(ui.get_current(), 0);
                    press_control(&ui, "g");
                    assert!(ui.get_number_typing());
                    press_key(&ui, "3".into());
                }
                7 => {
                    snapshot(&ui, "number-typing");
                    press_key(&ui, Key::Escape.into());
                    assert!(!ui.get_number_typing());
                    assert_eq!(ui.get_current(), 0);
                    // An empty field, and a click elsewhere, leave it as well.
                    press_control(&ui, "g");
                    press_key(&ui, Key::Backspace.into());
                    press_key(&ui, Key::Return.into());
                    assert!(!ui.get_number_typing());
                    press_control(&ui, "g");
                    press_key(&ui, "3".into());
                    click(&ui, photo_position(&ui, (0.5, 0.5)));
                }
                8 => {
                    assert!(!ui.get_number_typing());
                    assert_eq!(ui.get_current(), 0);
                    press_control(&ui, "g");
                    press_key(&ui, Key::Escape.into());
                    assert!(!ui.get_number_typing());
                    ui.invoke_enter_editor();
                }
                9 => {
                    if ui.get_edit_busy() || ui.get_edit_locked() {
                        return;
                    }
                    click(&ui, number(&ui));
                    press_control(&ui, "g");
                    assert!(ui.get_editing() && !ui.get_number_typing());
                    ui.invoke_leave_editor();
                    ui.window().set_size(slint::LogicalSize::new(800., 520.));
                    ui.set_batch_note("已輸出 478 張，2 張無法輸出（IMG_0418.HEIC）：D:\\相片\\2026 日本旅行\\京都和奈良\\縮小".into());
                }
                10 => {
                    snapshot(&ui, "line-note");
                    ui.set_batch_note("".into());
                    ui.set_export_done(12);
                    ui.set_export_total(480);
                }
                11 => {
                    snapshot(&ui, "line-export");
                    ui.set_export_total(0);
                    std::fs::write("test-output/self-test.txt", "PASS: viewing\n").unwrap();
                    slint::quit_event_loop().unwrap();
                }
                _ => {}
            }
            stage += 1;
        },
    );
    timer
}
