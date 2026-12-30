//! Checks how photos are viewed, in a window of its own beside the long integration run.
use crate::{
    AppWindow, Keyboard, PhotoAction,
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

/// A move of the mouse as Windows reports it.
fn move_to(ui: &AppWindow, x: f32, y: f32) {
    point(ui, LogicalPosition::new(x, y));
    ui.invoke_pointer_moved(x, y);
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

/// Shift+Tab as Windows sends it.
fn press_backwards(ui: &AppWindow) {
    let window = ui.window();
    let text: slint::SharedString = Key::Shift.into();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    press_key(ui, Key::Tab.into());
    window.dispatch_event(WindowEvent::KeyReleased { text });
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

/// Types it over the number. The field is there from the next picture on.
fn type_number(ui: &AppWindow, text: impl Into<slint::SharedString>) {
    ui.window().take_snapshot().unwrap();
    press_key(ui, text.into());
}

/// The middle of the photo, or of the left one of two.
fn middle(ui: &AppWindow) -> LogicalPosition {
    let photo = photo_position(ui, (0.5, 0.5));
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    LogicalPosition::new(photo.x, size.height / 2.)
}

/// How the photo is shown: fitted, its scale and its place.
fn view(ui: &AppWindow) -> (bool, f32, f32, f32) {
    let (x, y) = (ui.get_pan_x(), ui.get_pan_y());
    (ui.get_fit(), ui.get_display_scale(), x, y)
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
    let mut fitted = view(ui);
    let mut chosen = fitted;
    let mut held = LogicalPosition::default();
    let mut under = [0; 3];
    let (mut moved, mut pause) = (Instant::now(), Instant::now());
    let started = Instant::now();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(200),
        move || {
            assert!(
                started.elapsed() < Duration::from_secs(90),
                "timed out at stage {stage}, picking {}, loading {}",
                weak.unwrap().get_picking(),
                weak.unwrap().get_loading()
            );
            let ui = weak.unwrap();
            if Instant::now() < pause
                || ui.get_loading() || ui.get_picking() || ui.get_total() == 0 {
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
                    type_number(&ui, "9");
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
                    type_number(&ui, "3");
                }
                7 => {
                    snapshot(&ui, "number-typing");
                    press_key(&ui, Key::Escape.into());
                    assert!(!ui.get_number_typing());
                    assert_eq!(ui.get_current(), 0);
                    // An empty field, and a click elsewhere, leave it as well.
                    press_control(&ui, "g");
                    type_number(&ui, Key::Backspace);
                    press_key(&ui, Key::Return.into());
                    assert!(!ui.get_number_typing());
                    press_control(&ui, "g");
                    type_number(&ui, "3");
                    click(&ui, photo_position(&ui, (0.5, 0.5)));
                }
                8 => {
                    assert!(!ui.get_number_typing());
                    assert_eq!(ui.get_current(), 0);
                    press_control(&ui, "g");
                    type_number(&ui, Key::Escape);
                    assert!(!ui.get_number_typing());
                    // A folder that is opened meanwhile ends it.
                    press_control(&ui, "g");
                    type_number(&ui, "3");
                    ui.set_picking(true);
                    let weak = ui.as_weak();
                    slint::Timer::single_shot(Duration::from_millis(100), move || {
                        weak.unwrap().set_picking(false);
                    });
                }
                9 => {
                    assert!(!ui.get_number_typing());
                    press_key(&ui, Key::End.into());
                    assert_eq!(ui.get_current(), 3, "the photo has the keyboard");
                    // The slider of the zoom has it.
                    let size = ui.window().size().to_logical(ui.window().scale_factor());
                    click(&ui, LogicalPosition::new(size.width - 285., 62.));
                    assert!(!ui.get_fit());
                    press_control(&ui, "g");
                }
                10 => {
                    assert!(ui.get_number_typing());
                    // Another photo comes without the keyboard.
                    type_number(&ui, "2");
                    ui.invoke_navigate(-1);
                }
                11 => {
                    assert!(!ui.get_number_typing());
                    press_key(&ui, Key::Home.into());
                    assert_eq!(ui.get_current(), 0);
                }
                12 => {
                    if !ui.get_editing() {
                        ui.invoke_enter_editor();
                        return;
                    }
                    if ui.get_edit_busy() || ui.get_edit_locked() {
                        return;
                    }
                    click(&ui, number(&ui));
                    press_control(&ui, "g");
                    assert!(ui.get_editing() && !ui.get_number_typing());
                    ui.invoke_leave_editor();
                    ui.window().set_size(slint::LogicalSize::new(800., 520.));
                    ui.set_batch_note("已匯出 478 張，2 張無法匯出（IMG_0418.HEIC）：D:\\相片\\2026 日本旅行\\京都和奈良\\縮小".into());
                }
                13 => {
                    snapshot(&ui, "line-note");
                    ui.set_batch_note("".into());
                    ui.set_export_done(12);
                    ui.set_export_total(480);
                }
                14 => {
                    snapshot(&ui, "line-export");
                    ui.set_export_total(0);
                    ui.invoke_select_photo(1);
                }
                15 => {
                    fitted = view(&ui);
                    assert!(fitted.0 && fitted.1 < 1.);
                    let place = middle(&ui);
                    held = LogicalPosition::new(place.x - 60., place.y - 40.);
                    // A click, however often, changes nothing.
                    click(&ui, held);
                    assert_eq!(view(&ui), fitted);
                    press(&ui, held, PointerEventButton::Left);
                    assert!(!ui.get_peeking());
                }
                // Longer than it takes.
                16 | 19 | 23 | 25 | 27 | 29 | 32 | 36 | 39 => {}
                17 => {
                    assert!(ui.get_peeking() && !ui.get_fit());
                    assert_eq!(ui.get_display_scale(), 1.);
                    assert!((ui.get_zoom() - 1.).abs() < 1e-6);
                    snapshot(&ui, "hold");
                    // The photo follows the pointer.
                    let before = view(&ui);
                    point(&ui, LogicalPosition::new(held.x + 30., held.y + 20.));
                    let after = view(&ui);
                    assert!((after.2 - before.2 - 30.).abs() < 0.5, "{before:?} {after:?}");
                    assert!((after.3 - before.3 - 20.).abs() < 0.5, "{before:?} {after:?}");
                    // Let go outside the window.
                    release(&ui, LogicalPosition::new(-50., -50.), PointerEventButton::Left);
                    assert!(!ui.get_peeking());
                    assert_eq!(view(&ui), fitted);
                    // A view that was chosen comes back as well.
                    ui.set_fit(false);
                    ui.set_zoom(0.8);
                    ui.set_pan_x(-24.);
                }
                18 => {
                    chosen = view(&ui);
                    press(&ui, held, PointerEventButton::Left);
                }
                20 => {
                    assert!(ui.get_peeking());
                    // The window is left for another one.
                    ui.window()
                        .dispatch_event(WindowEvent::WindowActiveChanged(false));
                }
                21 => {
                    assert!(!ui.get_peeking());
                    assert_eq!(view(&ui), chosen);
                    ui.window()
                        .dispatch_event(WindowEvent::WindowActiveChanged(true));
                    point(&ui, LogicalPosition::new(held.x + 40., held.y));
                    assert_eq!(view(&ui), chosen, "it no longer follows");
                    release(&ui, held, PointerEventButton::Left);
                    ui.invoke_reset_view();
                }
                22 => press(&ui, held, PointerEventButton::Left),
                24 => {
                    // The next photo by key, still holding.
                    assert!(ui.get_peeking());
                    press_key(&ui, Key::RightArrow.into());
                    assert!(!ui.get_peeking());
                    assert_eq!(ui.get_current(), 2);
                }
                26 => {
                    assert!(ui.get_fit() && ui.get_pan_x() == 0.);
                    release(&ui, held, PointerEventButton::Left);
                    // The menu opens with the other button.
                    press(&ui, held, PointerEventButton::Left);
                }
                28 => {
                    assert!(ui.get_peeking());
                    let window = ui.window();
                    let button = PointerEventButton::Right;
                    window.dispatch_event(WindowEvent::PointerPressed { position: held, button });
                    assert!(!ui.get_peeking() && ui.get_fit());
                    release(&ui, held, button);
                    ui.invoke_close_menu();
                    release(&ui, held, PointerEventButton::Left);
                    // Moved before it enlarged, it is a drag.
                    press(&ui, held, PointerEventButton::Left);
                    point(&ui, LogicalPosition::new(held.x + 9., held.y));
                }
                30 => {
                    assert!(!ui.get_peeking() && ui.get_fit());
                    release(&ui, held, PointerEventButton::Left);
                    // A slow click at the side turns the photo.
                    let side = LogicalPosition::new(70., held.y);
                    press(&ui, side, PointerEventButton::Left);
                }
                31 => {}
                33 => {
                    assert!(!ui.get_peeking() && ui.get_fit());
                    let side = LogicalPosition::new(70., held.y);
                    release(&ui, side, PointerEventButton::Left);
                    assert_eq!(ui.get_current(), 1);
                }
                34 => {
                    // Another photo is opened meanwhile.
                    press(&ui, held, PointerEventButton::Left);
                }
                35 => {}
                37 => {
                    assert!(ui.get_peeking());
                    ui.invoke_select_photo(0);
                    assert!(!ui.get_peeking());
                }
                38 => {
                    assert!(ui.get_fit());
                    release(&ui, held, PointerEventButton::Left);
                    press(&ui, held, PointerEventButton::Left);
                }
                40 => {
                    // This photo is decoded whole for it, which does not end it.
                    if ui.get_photo().size().width < 6000 {
                        return;
                    }
                    assert!(ui.get_peeking());
                    assert_eq!(ui.get_display_scale(), 1.);
                    release(&ui, held, PointerEventButton::Left);
                    assert!(ui.get_fit());
                    // Held twice in a row it is no double click, and the view that was chosen stays.
                    ui.set_fit(false);
                    ui.set_zoom(0.05);
                    chosen = view(&ui);
                    press(&ui, held, PointerEventButton::Left);
                }
                41 | 43 | 45 | 48 | 49 | 51 | 52 => {}
                42 => {
                    assert!(ui.get_peeking());
                    release(&ui, held, PointerEventButton::Left);
                    press(&ui, held, PointerEventButton::Left);
                }
                44 => {
                    assert!(ui.get_peeking());
                    release(&ui, held, PointerEventButton::Left);
                    assert_eq!(view(&ui), chosen);
                    // Nor is a click right after it.
                    click(&ui, held);
                    assert_eq!(view(&ui), chosen);
                    ui.invoke_reset_view();
                    ui.invoke_compare_photos();
                }
                46 => {
                    // A smaller photo of other proportions beside it.
                    assert!(ui.get_pair_open());
                    ui.invoke_select_photo(3);
                }
                47 => {
                    let size = ui.window().size().to_logical(ui.window().scale_factor());
                    held = LogicalPosition::new(size.width * 0.18, size.height * 0.52);
                    under = seen(&ui, held);
                    assert!(under[0].abs_diff(40) < 12, "{under:?} is on the left photo");
                    press(&ui, held, PointerEventButton::Left);
                }
                50 => {
                    assert!(ui.get_peeking());
                    let scale = ui.get_display_scale() * ui.get_display_pinned_growth();
                    assert!((scale - 1.).abs() < 1e-3, "{scale}");
                    let now = seen(&ui, held);
                    assert!(
                        (0..3).all(|i| now[i].abs_diff(under[i]) < 5),
                        "{under:?} {now:?}"
                    );
                    snapshot(&ui, "hold-pair");
                    release(&ui, held, PointerEventButton::Left);
                    assert!(!ui.get_peeking() && ui.get_fit());
                    let size = ui.window().size().to_logical(ui.window().scale_factor());
                    held = LogicalPosition::new(size.width * 0.7, size.height * 0.52);
                    under = seen(&ui, held);
                    press(&ui, held, PointerEventButton::Left);
                }
                53 => {
                    assert!(ui.get_peeking());
                    assert_eq!(ui.get_display_scale(), 1.);
                    // Its whole height fits now, so only the place across can stay.
                    let now = seen(&ui, held);
                    assert!(
                        (0..2).all(|i| now[i].abs_diff(under[i]) < 5),
                        "{under:?} {now:?}"
                    );
                    // The other photo goes while this one is held.
                    ui.invoke_end_pair();
                    assert!(!ui.get_peeking());
                    release(&ui, held, PointerEventButton::Left);
                    assert!(!ui.get_pair_open());
                    ui.invoke_select_photo(1);
                }
                54 => ui.invoke_toggle_fullscreen(),
                55 => {
                    assert!(ui.get_fullscreen_mode() && !ui.get_faded());
                    move_to(&ui, 500., 300.);
                    moved = Instant::now();
                    fitted = view(&ui);
                }
                56 => {
                    if !ui.get_faded() {
                        assert!(moved.elapsed() < Duration::from_secs(4));
                        return;
                    }
                    assert!(moved.elapsed() > Duration::from_millis(1100));
                    pause = Instant::now() + Duration::from_millis(500);
                }
                57 => {
                    snapshot(&ui, "full-screen-faded");
                    assert_eq!(view(&ui), fitted, "the photo keeps its size and place");
                    // Turning photos leaves them away, whichever way.
                    press_key(&ui, Key::RightArrow.into());
                    assert_eq!(ui.get_current(), 2);
                }
                58 => {
                    let size = ui.window().size().to_logical(ui.window().scale_factor());
                    let side = LogicalPosition::new(size.width - 40., size.height / 2.);
                    click(&ui, side);
                    assert_eq!(ui.get_current(), 3);
                    // What is not seen takes no clicks, here the information button.
                    click(&ui, LogicalPosition::new(138., 43.));
                    assert!(!ui.get_info_open());
                    // Beside the photo the wheel does nothing.
                    for (x, y) in [(4., 300.), (500., 6.), (500., 300.)] {
                        ui.window().dispatch_event(WindowEvent::PointerScrolled {
                            position: LogicalPosition::new(x, y),
                            delta_x: 0.,
                            delta_y: 60.,
                        });
                    }
                    ui.invoke_pointer_moved(501., 301.);
                    pause = Instant::now() + Duration::from_millis(300);
                }
                59 => {
                    assert!(ui.get_faded());
                    assert!(!ui.get_fit(), "the wheel zoomed");
                    move_to(&ui, 520., 310.);
                    assert!(!ui.get_faded());
                    // On a control they stay.
                    move_to(&ui, 90., 43.);
                    pause = Instant::now() + Duration::from_millis(1800);
                }
                60 => {
                    assert!(!ui.get_faded());
                    snapshot(&ui, "full-screen-controls");
                    ui.invoke_pointer_left();
                    pause = Instant::now() + Duration::from_millis(1800);
                }
                61 => {
                    assert!(ui.get_faded(), "the pointer is not in the window");
                    press_key(&ui, Key::Tab.into());
                    pause = Instant::now() + Duration::from_millis(1800);
                }
                62 => {
                    assert!(!ui.get_faded(), "a control has the keyboard");
                    snapshot(&ui, "full-screen-tab");
                    move_to(&ui, 500., 300.);
                    click(&ui, LogicalPosition::new(500., 300.));
                    pause = Instant::now() + Duration::from_millis(1800);
                }
                63 => {
                    assert!(ui.get_faded());
                    ui.invoke_open_menu(400., 300.);
                    pause = Instant::now() + Duration::from_millis(1800);
                }
                64 => {
                    assert!(!ui.get_faded(), "the menu is open");
                    // It closes under the pointer, which then rests on the photo.
                    move_to(&ui, 430., 330.);
                    ui.invoke_close_menu();
                    pause = Instant::now() + Duration::from_millis(1800);
                }
                65 => {
                    assert!(ui.get_faded());
                    press_control(&ui, "g");
                    pause = Instant::now() + Duration::from_millis(1800);
                }
                66 => {
                    assert!(ui.get_number_typing() && !ui.get_faded());
                    press_key(&ui, Key::Escape.into());
                    press_key(&ui, "i".into());
                    pause = Instant::now() + Duration::from_millis(1800);
                }
                67 => {
                    assert!(ui.get_info_open() && !ui.get_faded());
                    press_key(&ui, "i".into());
                    // A click leaves the keyboard at the slider, which then goes away.
                    let size = ui.window().size().to_logical(ui.window().scale_factor());
                    let slider = LogicalPosition::new(size.width - 285., 43.);
                    point(&ui, slider);
                    press(&ui, slider, PointerEventButton::Left);
                    move_to(&ui, 500., 300.);
                    pause = Instant::now() + Duration::from_millis(1800);
                }
                68 => {
                    assert!(!ui.get_faded(), "the slider is held");
                    // The release goes to another window.
                    crate::opening::leave_window(&ui);
                    let zoom = ui.get_zoom();
                    click(&ui, LogicalPosition::new(500., 300.));
                    assert_eq!(ui.get_zoom(), zoom, "the slider no longer has the mouse");
                    // Alt+Tab while the photo is held: the key comes first.
                    let photo = LogicalPosition::new(500., 300.);
                    press(&ui, photo, PointerEventButton::Left);
                    press_key(&ui, Key::Alt.into());
                    assert!(ui.get_holding());
                    crate::opening::leave_window(&ui);
                    assert!(!ui.get_holding());
                    pause = Instant::now() + Duration::from_millis(1800);
                }
                69 => {
                    assert!(ui.get_faded());
                    press_key(&ui, Key::Home.into());
                    assert_eq!(ui.get_current(), 0, "the photo has the keyboard");
                }
                70 => {
                    assert!(ui.get_faded());
                    ui.invoke_toggle_fullscreen();
                    pause = Instant::now() + Duration::from_millis(1800);
                }
                71 => {
                    assert!(!ui.get_faded(), "only in full screen");
                    // The buttons with the keyboard, which stays where it is.
                    for step in 1..=7 {
                        press_key(&ui, Key::Tab.into());
                        snapshot(&ui, &format!("tab-{step}"));
                    }
                }
                72 => {
                    click(&ui, LogicalPosition::new(500., 300.));
                    assert!(!ui.global::<Keyboard>().get_on());
                    ui.invoke_act(PhotoAction::Share);
                    assert!(ui.get_share_open());
                }
                73 => {
                    press_key(&ui, Key::Tab.into());
                    snapshot(&ui, "tab-share");
                    // The photo alone or the folder, the three sizes and the switch come first.
                    for _ in 0..6 {
                        press_key(&ui, Key::Tab.into());
                        assert!(ui.global::<Keyboard>().get_on(), "Tab stays in the dialog");
                    }
                    snapshot(&ui, "tab-share-cancel");
                    press_key(&ui, Key::Return.into());
                }
                74 => {
                    assert!(!ui.get_share_open(), "Enter presses what has the keyboard");
                    assert!(!ui.global::<Keyboard>().get_on(), "the photo has it again");
                    let photo = ui.get_current();
                    press_key(&ui, Key::RightArrow.into());
                    assert_ne!(ui.get_current(), photo);
                }
                75 => {
                    // Now that the photo is there.
                    ui.invoke_open_menu(400., 300.);
                    press_key(&ui, Key::DownArrow.into());
                    snapshot(&ui, "tab-menu");
                    // Down, down and back again is the second entry, which exports a copy.
                    press_key(&ui, Key::Tab.into());
                    press_key(&ui, Key::Tab.into());
                    press_backwards(&ui);
                    press_key(&ui, Key::Return.into());
                }
                76 => {
                    assert!(ui.get_share_open(), "Shift+Tab goes up in a menu");
                    let keyboard = ui.global::<Keyboard>();
                    press_key(&ui, Key::Tab.into());
                    press_key(&ui, Key::Tab.into());
                    // Neither a letter nor Shift+Tab leaves the dialog, and Escape closes it.
                    press_key(&ui, "x".into());
                    assert!(keyboard.get_on());
                    press_backwards(&ui);
                    press_backwards(&ui);
                    assert!(keyboard.get_on());
                    snapshot(&ui, "tab-share-back");
                    press_key(&ui, Key::Escape.into());
                    assert!(!ui.get_share_open());
                }
                77 => {
                    assert!(!ui.global::<Keyboard>().get_on());
                    press_key(&ui, Key::F2.into());
                }
                78 => {
                    assert!(ui.get_rename_open());
                    // The name, 取消 and the main button. Escape works from there too.
                    press_key(&ui, Key::Tab.into());
                    press_key(&ui, Key::Tab.into());
                    snapshot(&ui, "tab-rename");
                    press_key(&ui, Key::Escape.into());
                }
                79 => {
                    assert!(!ui.get_rename_open());
                    press_key(&ui, Key::F2.into());
                }
                80 => {
                    press_key(&ui, Key::Tab.into());
                    press_key(&ui, Key::Return.into());
                }
                81 => {
                    assert!(!ui.get_rename_open(), "Enter presses 取消");
                    press_key(&ui, Key::Tab.into());
                    assert!(ui.global::<Keyboard>().get_on());
                    // Backwards from the first button are those of the window, which full screen hides.
                    press_backwards(&ui);
                    press_backwards(&ui);
                    snapshot(&ui, "tab-title");
                    ui.invoke_toggle_fullscreen();
                    pause = Instant::now() + Duration::from_millis(600);
                }
                82 => {
                    assert!(ui.window().is_fullscreen());
                    press_key(&ui, Key::Escape.into());
                    pause = Instant::now() + Duration::from_millis(600);
                }
                83 => {
                    assert!(!ui.window().is_fullscreen(), "the keyboard is not lost with the title bar");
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
