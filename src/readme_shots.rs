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
            1 => {
                snapshot(&ui, "viewer");
                point(size.width / 2., 200.);
            }
            2 => {}
            3 => press(&ui, "c"),
            4 => {
                snapshot(&ui, "compare");
                press(&ui, slint::platform::Key::Escape);
                ui.invoke_select_photo(3);
            }
            5 => ui.invoke_enter_editor(),
            6 => {
                ui.invoke_select_edit_tab(1);
                ui.set_brightness(8.);
                ui.set_contrast(12.);
                ui.set_shadows(30.);
                ui.set_saturation(120.);
                ui.invoke_adjust_preview();
                ui.invoke_adjust_finished();
            }
            7 => {
                snapshot(&ui, "adjust");
                ui.invoke_leave_editor();
                ui.invoke_confirm_leave(true);
            }
            8 => ui.invoke_select_photo(2),
            9 => ui.invoke_enter_editor(),
            10 => {
                // A mosaic over the plate of the van.
                ui.invoke_select_edit_tab(2);
                ui.set_cover_style(0);
                draw(&ui, DrawTool::Cover, (0.20, 0.61), (0.29, 0.69));
            }
            11 => draw(&ui, DrawTool::Arrow, (0.50, 0.17), (0.41, 0.28)),
            12 => {
                ui.set_text_backing(1);
                draw(&ui, DrawTool::Text, (0.51, 0.11), (0.51, 0.11));
                for letter in crate::lang::tr("我們的露營車", "Our camper van").chars() {
                    press(&ui, letter);
                }
            }
            13 => ui.invoke_pick_tool(DrawTool::Pen),
            14 => {
                snapshot(&ui, "annotate");
                slint::quit_event_loop().unwrap();
            }
            _ => {}
        }
        stage += 1;
    });
    timer
}
