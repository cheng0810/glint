//! Checks what the editor does with marks, in a window of its own beside the long integration run.
use crate::{
    AppWindow, DrawTool, EditAction,
    clipboard::COPIED,
    self_test::{assert_photo_cursor, photo_position, press_key, report_failures, snapshot},
};
use slint::{
    ComponentHandle, LogicalPosition,
    platform::{PointerEventButton, WindowEvent},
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
            let half = 0.003 * ui.get_image_width() as f32 * ui.get_display_scale();
            let edge = ui.get_eraser_reach() + half;
            match stage {
                0 => ui.invoke_enter_editor(),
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
                    // Just out of reach.
                    point(&ui, at(&ui, MIDDLE, (0., edge + 1.5)));
                }
                4 => {
                    assert_photo_cursor(&ui, (0.6, 0.5), "BuiltIn(None)");
                    point(&ui, at(&ui, MIDDLE, (0., edge + 1.5)));
                    assert_eq!(pictured(&ui, MIDDLE), RED);
                    // The upper edge of the circle, dark outside.
                    let ring = seen(
                        &ui,
                        at(&ui, MIDDLE, (0., edge + 1.5 - ui.get_eraser_reach() + 0.5)),
                    );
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
