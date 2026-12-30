//! Checks what the editor does with marks, in a window of its own beside the long integration run.
use crate::{
    AppWindow, DrawTool, EditAction, Keyboard,
    clipboard::COPIED,
    self_test::{assert_photo_cursor, photo_position, press_key, report_failures, snapshot},
};
use slint::{
    ComponentHandle, LogicalPosition,
    platform::{Key, PointerEventButton, WindowEvent},
};
use std::time::{Duration, Instant};

/// Two marks, as fractions of the photo: the ends of an arrow, and the corners of a cover.
const ARROW: [(f32, f32); 2] = [(0.7, 0.3), (0.4, 0.3)];
const COVER: [(f32, f32); 2] = [(0.1, 0.6), (0.3, 0.8)];

fn at(ui: &AppWindow, place: (f32, f32), (right, down): (f32, f32)) -> LogicalPosition {
    let position = photo_position(ui, place);
    LogicalPosition::new(position.x + right, position.y + down)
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

fn right_click(ui: &AppWindow, position: LogicalPosition) {
    press(ui, position, PointerEventButton::Right);
    release(ui, position, PointerEventButton::Right);
}

/// Chooses a line of a menu whose corner is at a position.
fn click_row(ui: &AppWindow, corner: LogicalPosition, row: f32) {
    let place = LogicalPosition::new(corner.x + 60., corner.y + 8. + 15. + row * 30.);
    press(ui, place, PointerEventButton::Left);
    release(ui, place, PointerEventButton::Left);
}

fn draw(ui: &AppWindow, tool: DrawTool, [from, to]: [(f32, f32); 2]) {
    ui.invoke_pick_tool(tool);
    press(ui, at(ui, from, (0., 0.)), PointerEventButton::Left);
    let end = at(ui, to, (0., 0.));
    point(ui, end);
    release(ui, end, PointerEventButton::Left);
}

fn press_control(ui: &AppWindow, key: &str) {
    let control: slint::SharedString = slint::platform::Key::Control.into();
    let window = ui.window();
    window.dispatch_event(WindowEvent::KeyPressed {
        text: control.clone(),
    });
    press_key(ui, key.into());
    window.dispatch_event(WindowEvent::KeyReleased { text: control });
}

/// The color of the picture at a place of the photo.
fn pictured(ui: &AppWindow, (x, y): (f32, f32)) -> [u8; 3] {
    let photo = ui.get_photo().to_rgba8().unwrap();
    let (column, row) = (x * photo.width() as f32, y * photo.height() as f32);
    let pixel = photo.as_slice()[row as usize * photo.width() as usize + column as usize];
    [pixel.r, pixel.g, pixel.b]
}

/// The color on screen at a place of the window.
fn seen(ui: &AppWindow, position: LogicalPosition) -> [u8; 3] {
    let shown = ui.window().take_snapshot().unwrap();
    let position = position.to_physical(ui.window().scale_factor());
    let pixel = shown.as_slice()[(position.y as u32 * shown.width() + position.x as u32) as usize];
    [pixel.r, pixel.g, pixel.b]
}

const RED: [u8; 3] = [0xe5, 0x32, 0x2d];
const MIDDLE: (f32, f32) = (0.6, 0.3);
/// No mark is here, and no message covers it.
const FREE: (f32, f32) = (0.7, 0.75);

pub(crate) fn start(ui: &AppWindow) -> slint::Timer {
    report_failures();
    let timer = slint::Timer::default();
    let weak = ui.as_weak();
    let mut stage = 0;
    let mut plain = [0; 3];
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
            if ui.get_loading() || ui.get_picking() || ui.get_edit_busy() || ui.get_copying() {
                return;
            }
            // Half the arrow's line, and then how far its middle is from the edge of the circle.
            let half = 0.004 * ui.get_image_width() as f32 * ui.get_display_scale();
            let edge = ui.get_eraser_reach() + half;
            // Just out of its reach, on a whole pixel, so that the thin line of the circle is on one too.
            let outside = {
                let place = at(&ui, MIDDLE, (0., edge + 1.5));
                let scale = ui.window().scale_factor();
                LogicalPosition::new(place.x, (place.y * scale).ceil() / scale)
            };
            // Where the copy of the arrow has its line.
            let shown = (
                ui.get_image_width() as f32 * ui.get_display_scale(),
                ui.get_image_height() as f32 * ui.get_display_scale(),
            );
            let beside = (0.5 + 16. / shown.0, 0.3 + 16. / shown.1);
            match stage {
                0 => assert!(ui.get_editing(), "--edit opens the editor by itself"),
                1 => {
                    ui.invoke_select_edit_tab(2);
                    plain = pictured(&ui, MIDDLE);
                    draw(&ui, DrawTool::Arrow, ARROW);
                }
                2 => {
                    ui.set_cover_style(2);
                    draw(&ui, DrawTool::Cover, COVER);
                }
                3 => {
                    assert_eq!(pictured(&ui, MIDDLE), RED);
                    ui.invoke_pick_tool(DrawTool::Eraser);
                    point(&ui, outside);
                }
                4 => {
                    assert_photo_cursor(&ui, (0.6, 0.5), "BuiltIn(None)");
                    point(&ui, outside);
                    assert_eq!(pictured(&ui, MIDDLE), RED);
                    // The upper edge of the circle, dark outside.
                    let above = outside.y - ui.get_eraser_reach() + 0.5;
                    let ring = seen(&ui, LogicalPosition::new(outside.x, above));
                    assert!(ring.iter().all(|part| *part < 110), "{ring:?}");
                    point(&ui, at(&ui, MIDDLE, (0., edge - 1.5)));
                }
                5 => {
                    let faded = pictured(&ui, MIDDLE);
                    for part in 0..3 {
                        let expected = f32::from(plain[part]) * 0.65 + f32::from(RED[part]) * 0.35;
                        assert!(
                            (f32::from(faded[part]) - expected).abs() < 12.,
                            "{plain:?} {faded:?}"
                        );
                    }
                    assert_eq!(
                        pictured(&ui, (0.2, 0.7)),
                        [0x1b, 0x1f, 0x27],
                        "the other mark stays"
                    );
                    snapshot(&ui, "eraser");
                    // Zooming in on the same place takes the mark out of reach.
                    let position = at(&ui, MIDDLE, (0., edge - 1.5));
                    ui.window().dispatch_event(WindowEvent::PointerScrolled {
                        position,
                        delta_x: 0.,
                        delta_y: 60.,
                    });
                }
                6 => {
                    assert_eq!(pictured(&ui, MIDDLE), RED);
                    ui.invoke_reset_view();
                }
                7 => {
                    point(&ui, at(&ui, MIDDLE, (0., 0.)));
                }
                8 => {
                    assert_ne!(pictured(&ui, MIDDLE), RED);
                    // Over the bar the eraser is on nothing, also when it gets there while saving.
                    ui.invoke_save_edit();
                    assert!(ui.get_edit_locked());
                    let size = ui.window().size().to_logical(ui.window().scale_factor());
                    point(
                        &ui,
                        LogicalPosition::new(size.width / 2., size.height - 40.),
                    );
                }
                9 => {
                    assert_eq!(pictured(&ui, MIDDLE), RED);
                    let place = at(&ui, MIDDLE, (0., edge - 1.5));
                    press(&ui, place, PointerEventButton::Left);
                    release(&ui, place, PointerEventButton::Left);
                }
                10 => {
                    assert_eq!(pictured(&ui, MIDDLE), plain, "all of the mark is gone");
                    ui.invoke_edit_action(EditAction::Undo);
                }
                11 => {
                    assert_ne!(pictured(&ui, MIDDLE), RED, "it comes back under the eraser");
                    assert_ne!(pictured(&ui, MIDDLE), plain);
                    ui.invoke_pick_tool(DrawTool::Pen);
                }
                12 => {
                    assert_eq!(pictured(&ui, MIDDLE), RED, "another tool fades nothing");
                    press_control(&ui, "c");
                    assert!(ui.get_copying());
                }
                13 => {
                    let copied = COPIED.lock().unwrap().take().unwrap();
                    assert_eq!(copied.dimensions(), (1440, 960), "the full size");
                    assert_eq!(copied.get_pixel(864, 288).0[..3], RED);
                    assert_eq!(ui.get_toast_message(), "已複製圖片");
                    assert!(ui.get_status().contains("編輯預覽"), "{}", ui.get_status());
                    // The field of the text takes the key for itself. Nothing is selected in it, so
                    // the clipboard stays as it is.
                    draw(&ui, DrawTool::Text, [(0.5, 0.1); 2]);
                    assert!(ui.get_typing());
                }
                14 => {
                    press_key(&ui, "a".into());
                    press_control(&ui, "c");
                    assert!(!ui.get_copying() && ui.get_typing());
                    assert_eq!(ui.get_draw_text(), "a");
                    press_key(&ui, slint::platform::Key::Escape.into());
                    assert!(!ui.get_typing());
                }
                15 => {
                    ui.invoke_edit_action(EditAction::Undo);
                    ui.invoke_edit_action(EditAction::Rotate);
                    // At once, although the turned preview is still on its way.
                    press_control(&ui, "c");
                }
                16 => {
                    let copied = COPIED.lock().unwrap().take().unwrap();
                    assert_eq!(copied.dimensions(), (960, 1440));
                    assert_eq!(copied.get_pixel(959 - 288, 864).0[..3], RED);
                    ui.invoke_edit_action(EditAction::Undo);
                }
                17 => {
                    ui.invoke_select_edit_tab(0);
                    ui.invoke_edit_action(EditAction::StartCrop);
                    press_control(&ui, "c");
                }
                18 => {
                    let copied = COPIED.lock().unwrap().take().unwrap();
                    assert_eq!(
                        copied.dimensions(),
                        (1152, 768),
                        "the crop being chosen counts"
                    );
                    assert!(ui.get_crop_active(), "and stays as it was");
                    ui.invoke_edit_action(EditAction::CancelCrop);
                    ui.invoke_select_edit_tab(2);
                    right_click(&ui, at(&ui, MIDDLE, (0., 0.)));
                    assert!(ui.get_shape_selected());
                    assert_eq!(ui.get_draw_tool(), DrawTool::Arrow);
                }
                19 => {
                    snapshot(&ui, "menu-mark");
                    // The first line puts a copy to the lower right.
                    click_row(&ui, at(&ui, MIDDLE, (0., 0.)), 0.);
                }
                20 => {
                    assert!(ui.get_shape_selected() && ui.get_can_undo());
                    assert_eq!(pictured(&ui, MIDDLE), RED);
                    assert_eq!(pictured(&ui, beside), RED);
                    snapshot(&ui, "duplicate");
                    right_click(&ui, at(&ui, (0.5, 0.3), (16., 16.)));
                    click_row(&ui, at(&ui, (0.5, 0.3), (16., 16.)), 1.);
                }
                21 => {
                    assert_ne!(pictured(&ui, beside), RED, "deleted");
                    assert!(!ui.get_shape_selected());
                    ui.invoke_edit_action(EditAction::Undo);
                    ui.invoke_edit_action(EditAction::Undo);
                    draw(&ui, DrawTool::Text, [(0.4, 0.1); 2]);
                    press_key(&ui, "露營車".into());
                    // Its menu ends the typing first.
                    right_click(&ui, at(&ui, (0.4, 0.1), (20., 0.)));
                    assert!(!ui.get_typing() && ui.get_shape_selected());
                }
                22 => {
                    snapshot(&ui, "menu-text");
                    click_row(&ui, at(&ui, (0.4, 0.1), (20., 0.)), 0.);
                    assert!(ui.get_typing());
                    assert_eq!(ui.get_draw_text(), "露營車");
                }
                23 => {
                    press_key(&ui, "a".into());
                    assert!(
                        ui.get_draw_text().contains('a'),
                        "the keyboard is in the text"
                    );
                    press_key(&ui, slint::platform::Key::Escape.into());
                }
                24 => {
                    right_click(&ui, at(&ui, FREE, (0., 0.)));
                    assert!(!ui.get_shape_selected());
                }
                25 => {
                    snapshot(&ui, "menu-photo");
                    click_row(&ui, at(&ui, FREE, (0., 0.)), 0.);
                    assert!(ui.get_copying());
                }
                26 => {
                    assert!(COPIED.lock().unwrap().take().is_some());
                    ui.invoke_edit_action(EditAction::Undo);
                    ui.invoke_edit_action(EditAction::Undo);
                    assert_eq!(pictured(&ui, MIDDLE), RED);
                    right_click(&ui, at(&ui, FREE, (0., 0.)));
                    click_row(&ui, at(&ui, FREE, (0., 0.)), 1.);
                }
                27 => {
                    assert_ne!(pictured(&ui, (0.2, 0.7)), [0x1b, 0x1f, 0x27], "undone");
                    right_click(&ui, at(&ui, FREE, (0., 0.)));
                    click_row(&ui, at(&ui, FREE, (0., 0.)), 2.);
                }
                28 => {
                    assert_eq!(pictured(&ui, (0.2, 0.7)), [0x1b, 0x1f, 0x27], "done again");
                    // Beside the photo there is no menu, so the next press reaches the photo.
                    right_click(&ui, at(&ui, (0., 0.5), (-20., 0.)));
                    draw(&ui, DrawTool::Pen, [(0.5, 0.5), (0.6, 0.5)]);
                }
                29 => {
                    assert_eq!(pictured(&ui, (0.55, 0.5)), RED);
                    // A right-click that calls off a drag opens none either.
                    ui.invoke_pick_tool(DrawTool::Arrow);
                    press(&ui, at(&ui, (0.5, 0.7), (0., 0.)), PointerEventButton::Left);
                    point(&ui, at(&ui, (0.7, 0.7), (0., 0.)));
                    right_click(&ui, at(&ui, (0.7, 0.7), (0., 0.)));
                    release(&ui, at(&ui, (0.7, 0.7), (0., 0.)), PointerEventButton::Left);
                    draw(&ui, DrawTool::Pen, [(0.5, 0.8), (0.6, 0.8)]);
                }
                30 => {
                    assert_eq!(pictured(&ui, (0.55, 0.8)), RED);
                    // A click beside the menu closes it, and the shortcuts work, also after typing.
                    draw(&ui, DrawTool::Text, [FREE; 2]);
                    assert!(ui.get_typing());
                    right_click(&ui, at(&ui, FREE, (0., 0.)));
                    let beside = at(&ui, (0.05, 0.1), (0., 0.));
                    press(&ui, beside, PointerEventButton::Left);
                    release(&ui, beside, PointerEventButton::Left);
                    assert!(!ui.get_typing() && !ui.get_copying());
                    press_control(&ui, "c");
                    assert!(ui.get_copying(), "the keyboard is back at the photo");
                }
                31 => {
                    // The tabs and the tools with the keyboard, which stays on the one pressed.
                    let keyboard = ui.global::<Keyboard>();
                    for step in 1..=9 {
                        press_key(&ui, Key::Tab.into());
                        assert!(keyboard.get_on());
                        snapshot(&ui, &format!("tab-edit-{step}"));
                    }
                }
                32 => {
                    // The menu: up from nothing is its last entry in use.
                    press(
                        &ui,
                        at(&ui, (0.05, 0.1), (0., 0.)),
                        PointerEventButton::Left,
                    );
                    release(
                        &ui,
                        at(&ui, (0.05, 0.1), (0., 0.)),
                        PointerEventButton::Left,
                    );
                    assert!(!ui.global::<Keyboard>().get_on());
                    draw(&ui, DrawTool::Cover, COVER);
                    ui.invoke_edit_action(EditAction::Deselect);
                    assert_eq!(pictured(&ui, (0.2, 0.7)), [0x1b, 0x1f, 0x27]);
                    right_click(&ui, at(&ui, FREE, (0., 0.)));
                    press_key(&ui, Key::DownArrow.into());
                    press_key(&ui, Key::DownArrow.into());
                    snapshot(&ui, "tab-edit-menu");
                }
                33 => {
                    press_key(&ui, Key::Return.into());
                }
                34 => {
                    std::fs::write("test-output/self-test.txt", "PASS: editing\n").unwrap();
                    slint::quit_event_loop().unwrap();
                }
                _ => {}
            }
            stage += 1;
        },
    );
    timer
}
