//! Takes the pictures for the README, in place of the GUI test.
use crate::{AppWindow, DrawTool, self_test::snapshot};
use slint::{ComponentHandle, LogicalPosition, SharedString, platform::WindowEvent};
use std::time::Duration;

fn press(ui: &AppWindow, text: impl Into<SharedString>) {
    let text = text.into();
    let window = ui.window();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
}

/// Draws from one place of the photo to another, both given as fractions of it.
fn draw(ui: &AppWindow, tool: DrawTool, from: (f32, f32), to: (f32, f32)) {
    ui.invoke_pick_tool(tool);
    ui.invoke_edit_pointer(0, from.0, from.1);
    ui.invoke_edit_pointer(1, to.0, to.1);
    ui.invoke_edit_pointer(2, to.0, to.1);
}

pub(crate) fn start(ui: &AppWindow) -> slint::Timer {
    let timer = slint::Timer::default();
    let weak = ui.as_weak();
    let mut stage = 0;
    // Slow enough for every animation, thumbnail and preview.
    let pause = Duration::from_millis(1000);
    timer.start(slint::TimerMode::Repeated, pause, move || {
        let ui = weak.unwrap();
        if ui.get_loading() || ui.get_edit_busy() || ui.get_picking() {
            return;
        }
        let size = ui.window().size().to_logical(ui.window().scale_factor());
        let point = |x, y| {
            let position = LogicalPosition::new(x, y);
            ui.window()
                .dispatch_event(WindowEvent::PointerMoved { position });
        };
        match stage {
            0 => point(size.width / 2., size.height - 10.),
            // One frame of the moving picture for each photo.
            1..=7 => {
                snapshot(&ui, &format!("viewer-{stage}"));
                ui.invoke_select_photo(stage % 7);
                if stage == 7 {
                    point(size.width / 2., 200.);
                }
            }
            8 => press(&ui, "c"),
            // Away from both arrows, which brighten under the pointer.
            9 => point(size.width * 0.75, 200.),
            10 => {
                snapshot(&ui, "compare");
                press(&ui, slint::platform::Key::Escape);
                ui.invoke_select_photo(3);
            }
            11 => {
                // All but the second photo of the lake.
                for photo in [0, 2, 3, 4, 5, 6] {
                    ui.invoke_mark_photo(photo);
                }
                ui.invoke_open_marked();
            }
            // Below the photos, which grow under the pointer.
            12 => point(size.width / 2., size.height - 120.),
            13 => {
                snapshot(&ui, "select");
                ui.invoke_clear_marks();
                point(size.width * 0.75, 200.);
            }
            14 => ui.invoke_enter_editor(),
            15 => {
                ui.invoke_select_edit_tab(1);
                ui.set_brightness(8.);
                ui.set_contrast(12.);
                ui.set_shadows(30.);
                ui.set_saturation(20.);
                ui.invoke_adjust_preview();
                ui.invoke_adjust_finished();
            }
            16 => {
                snapshot(&ui, "adjust");
                ui.invoke_leave_editor();
                ui.invoke_confirm_leave(true);
            }
            17 => ui.invoke_select_photo(2),
            18 => ui.invoke_enter_editor(),
            19 => {
                // A mosaic over the plate of the van.
                ui.invoke_select_edit_tab(2);
                ui.set_cover_style(0);
                draw(&ui, DrawTool::Cover, (0.20, 0.61), (0.29, 0.69));
            }
            20 => draw(&ui, DrawTool::Arrow, (0.50, 0.17), (0.41, 0.28)),
            21 => {
                ui.set_text_backing(1);
                draw(&ui, DrawTool::Text, (0.51, 0.11), (0.51, 0.11));
                for letter in crate::lang::tr("我們的露營車", "Our camper van").chars() {
                    press(&ui, letter);
                }
            }
            22 => ui.invoke_pick_tool(DrawTool::Pen),
            23 => {
                snapshot(&ui, "annotate");
                slint::quit_event_loop().unwrap();
            }
            _ => {}
        }
        stage += 1;
    });
    timer
}
