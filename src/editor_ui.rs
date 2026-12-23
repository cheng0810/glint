//! Lazy editor: no worker, image copy or timer starts on viewer launch.
use crate::annotate::{self, Shape};
use crate::editor_document::{Adjustment, Document};
use crate::editor_geometry::{self as geometry, Point, Rect};
use crate::editor_worker::{Request, Response, Worker, worker};
use crate::{AppWindow, State, apply_folder_change, editing, scanned_too_early, select, turned};
use editing::Edit;
use slint::{ComponentHandle, Model};
use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::atomic::Ordering, time::Duration};

struct CropGesture {
    start: Point,
    bounds: Rect,
    corner: Option<usize>,
    drawing: bool,
}

/// Shaft widths and letter heights for the three sizes offered.
const ARROW_SIZES: [f32; 3] = [0.004, 0.008, 0.014];
const TEXT_SIZES: [f32; 3] = [0.03, 0.05, 0.09];
/// A shorter drag is a click that went astray.
const SHORTEST_DRAG: f32 = 0.008;
/// The same in pixels on screen, so that zooming in allows smaller ones.
const SHORTEST_DRAG_SHOWN: f32 = 8.;

#[derive(Default)]
struct Session {
    worker: Option<Worker>,
    path: PathBuf,
    document: Document,
    gesture: Option<CropGesture>,
    /// Where the shape being drawn was started.
    drawing: Option<Point>,
    generation: u64,
    exit_app: bool,
    saving: bool,
    displayed_geometry: Vec<Edit>,
    comparison: Option<std::sync::Arc<image::RgbaImage>>,
}
/// Those the picture on screen must have before its edges mean anything. Straightening is left
/// out: its slider would be switched off while it is dragged.
fn geometry_operations(operations: &[Edit]) -> Vec<Edit> {
    operations
        .iter()
        .filter(|operation| {
            operation.is_geometry() && !matches!(operation, Edit::Straighten { .. })
        })
        .cloned()
        .collect()
}

impl Session {
    fn sync(&self, ui: &AppWindow) {
        let adjustment = self.document.adjustment();
        ui.set_brightness(adjustment.brightness as f32);
        ui.set_contrast(adjustment.contrast);
        ui.set_saturation(adjustment.saturation);
        ui.set_warmth(adjustment.warmth);
        ui.set_straightening(self.document.straightening());
        ui.set_leveling(
            ui.get_edit_tab() == 0 && !ui.get_crop_active() && self.document.is_adjusting(),
        );
        ui.set_edit_dirty(self.document.is_dirty() || ui.get_crop_active());
        ui.set_can_undo(self.document.can_undo());
        ui.set_can_redo(self.document.can_redo());
        ui.set_gesture_active(self.gesture.is_some() || self.drawing.is_some());
    }
    fn render(&mut self, ui: &AppWindow) {
        let ops = self.document.effective();
        self.generation += 1;
        ui.set_edit_locked(self.saving || geometry_operations(&ops) != self.displayed_geometry);
        if let Some(worker) = &self.worker {
            let _ = worker.tx.send(Request::Render(self.generation, ops));
            ui.set_edit_busy(true);
        }
        self.sync(ui);
    }
    fn finish_adjustment(&mut self, ui: &AppWindow) {
        self.document.finish_adjustment();
        self.sync(ui);
    }
    fn push(&mut self, ui: &AppWindow, operation: Edit) {
        self.document.push(operation);
        self.render(ui);
    }
}

fn crop(ui: &AppWindow) -> Rect {
    Rect {
        x: ui.get_crop_x(),
        y: ui.get_crop_y(),
        w: ui.get_crop_w(),
        h: ui.get_crop_h(),
    }
}

fn set_crop(ui: &AppWindow, bounds: Rect) {
    ui.set_crop_x(bounds.x);
    ui.set_crop_y(bounds.y);
    ui.set_crop_w(bounds.w);
    ui.set_crop_h(bounds.h);
}

fn crop_ratio(ui: &AppWindow) -> Option<f32> {
    let image_ratio = ui.get_image_width() as f32 / ui.get_image_height().max(1) as f32;
    let ratio = match ui.get_crop_ratio() {
        1 => image_ratio,
        2 => 1.,
        3 => 4. / 3.,
        4 => 16. / 9.,
        _ => return None,
    };
    Some(ratio / image_ratio)
}

fn reset_crop_ratio(ui: &AppWindow) {
    let old = crop(ui);
    let mut width = old.w.max(1. / ui.get_image_width().max(1) as f32);
    let mut height = old.h.max(1. / ui.get_image_height().max(1) as f32);
    if let Some(ratio) = crop_ratio(ui) {
        width = width.min(height * ratio);
        height = width / ratio;
    }
    set_crop(
        ui,
        Rect {
            x: old.x + (old.w - width) / 2.,
            y: old.y + (old.h - height) / 2.,
            w: width,
            h: height,
        },
    );
}

fn tolerance(ui: &AppWindow) -> Point {
    (
        10. / (ui.get_image_width() as f32 * ui.get_display_scale()).max(1.),
        10. / (ui.get_image_height() as f32 * ui.get_display_scale()).max(1.),
    )
}

fn pointer(session: &mut Session, ui: &AppWindow, kind: i32, point: Point) {
    if kind == 3 {
        if let Some(gesture) = session.gesture.take() {
            set_crop(ui, gesture.bounds);
        }
        session.sync(ui);
        return;
    }
    if !ui.get_crop_active() || ui.get_edit_locked() {
        return;
    }
    if kind == 0 {
        session.finish_adjustment(ui);
        let bounds = crop(ui);
        let corner = bounds.corner(point, tolerance(ui));
        session.gesture = Some(CropGesture {
            start: point,
            bounds,
            corner,
            drawing: corner.is_none() && !bounds.contains(point, (0., 0.)),
        });
        session.sync(ui);
        return;
    }
    let Some(gesture) = session.gesture.take() else {
        return;
    };
    let updated = if gesture.drawing {
        geometry::crop_rect(gesture.start, point, crop_ratio(ui))
    } else if let Some(corner) = gesture.corner {
        geometry::crop_rect(gesture.bounds.corners()[3 - corner], point, crop_ratio(ui))
    } else {
        gesture
            .bounds
            .moved((point.0 - gesture.start.0, point.1 - gesture.start.1))
    };
    if updated.w > 0.001 && updated.h > 0.001 {
        set_crop(ui, updated);
    }
    if kind != 2 {
        session.gesture = Some(gesture);
    }
    session.sync(ui);
}

/// The shape that a drag from `start` to `point` makes with the chosen tool.
fn shape(ui: &AppWindow, start: Point, point: Point) -> Option<Shape> {
    let color = || {
        let color = ui
            .get_draw_colors()
            .row_data(ui.get_draw_color() as usize)?;
        Some([color.red(), color.green(), color.blue()])
    };
    let size = |sizes: [f32; 3]| sizes[ui.get_draw_size().clamp(0, 2) as usize];
    let (width, height) = (ui.get_image_width() as f32, ui.get_image_height() as f32);
    let across = (point.0 - start.0) * width;
    let down = (point.1 - start.1) * height;
    let shortest = (width.max(height) * SHORTEST_DRAG)
        .min(SHORTEST_DRAG_SHOWN / ui.get_display_scale().max(0.001));
    match ui.get_draw_tool() {
        0 => (across.hypot(down) >= shortest).then_some(Shape::Arrow {
            from: start,
            to: point,
            size: size(ARROW_SIZES),
            color: color()?,
        }),
        1 => Some(Shape::Text {
            at: point,
            size: size(TEXT_SIZES),
            color: color()?,
            text: ui.get_draw_text().trim().to_owned(),
        }),
        _ => (across.abs() >= shortest && down.abs() >= shortest).then_some(Shape::Mosaic {
            from: start,
            to: point,
        }),
    }
}

/// Outlines the shape over the photo until the rendered preview contains it.
fn show_shape(ui: &AppWindow, shape: Option<&Shape>) {
    let (width, height) = (ui.get_image_width() as f32, ui.get_image_height() as f32);
    let mut path = String::new();
    let mut shown = 0;
    match shape {
        Some(Shape::Arrow { from, to, size, .. }) => {
            shown = 1;
            let place = |point: &Point| (point.0 * width, point.1 * height);
            let outline = annotate::arrow(place(from), place(to), size * width.max(height));
            for (index, (x, y)) in outline.iter().enumerate() {
                let command = if index == 0 { 'M' } else { 'L' };
                path.push_str(&format!("{command} {x} {y} "));
            }
            path.push('Z');
        }
        Some(Shape::Text { at, size, .. }) => {
            shown = 2;
            ui.set_drawn_x(at.0);
            ui.set_drawn_y(at.1);
            ui.set_drawn_size(*size);
        }
        Some(Shape::Mosaic { from, to }) => {
            shown = 3;
            ui.set_drawn_x(from.0.min(to.0));
            ui.set_drawn_y(from.1.min(to.1));
            ui.set_drawn_w((from.0 - to.0).abs());
            ui.set_drawn_h((from.1 - to.1).abs());
        }
        None => {}
    }
    ui.set_drawn_path(path.into());
    ui.set_drawn(shown);
}

fn draw_pointer(session: &mut Session, ui: &AppWindow, kind: i32, point: Point) {
    if kind == 3 {
        session.drawing = None;
        show_shape(ui, None);
        session.sync(ui);
        return;
    }
    if kind == 0 {
        if ui.get_draw_tool() == 1 && ui.get_draw_text().trim().is_empty() {
            ui.set_status(crate::lang::tr("請先輸入文字", "Enter some text first").into());
            return;
        }
        session.document.finish_adjustment();
        session.drawing = Some(point);
    }
    let Some(start) = session.drawing else {
        return;
    };
    let shape = shape(ui, start, point);
    show_shape(ui, shape.as_ref());
    if kind == 2 {
        session.drawing = None;
        if let Some(shape) = shape {
            session.push(ui, Edit::Draw(shape));
        }
    }
    session.sync(ui);
}

pub struct EditorController {
    _timer: Rc<slint::Timer>,
}
pub fn install(ui: &AppWindow, viewer: Rc<RefCell<State>>) -> EditorController {
    let session = Rc::new(RefCell::new(Session::default()));
    let timer = Rc::new(slint::Timer::default());

    {
        let weak = ui.as_weak();
        let session = session.clone();
        let timer = timer.clone();
        let viewer = viewer.clone();
        ui.on_enter_editor(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if ui.get_editing()
                || ui.get_loading()
                || ui.get_image_width() == 0
                || ui.get_picking()
                || ui.get_deleting()
            {
                return;
            }
            let path = {
                let s = viewer.borrow();
                s.files[s.index].clone()
            };
            let mut s = session.borrow_mut();
            *s = Session {
                path: path.clone(),
                worker: Some(worker()),
                document: Document::turned(ui.get_quarter_turns()),
                ..Default::default()
            };
            let _ = s.worker.as_ref().unwrap().tx.send(Request::Load(path));
            ui.set_info_open(false);
            ui.set_editor_panel_open(true);
            ui.set_editing(true);
            // Leaving the editor loads the photo again, so its frames are not needed meanwhile.
            // A newer selection also stops reading the ones not yet decoded.
            {
                let mut viewer = viewer.borrow_mut();
                viewer.playing = None;
                viewer.generation.fetch_add(1, Ordering::Relaxed);
            }
            ui.set_edit_busy(true);
            ui.set_edit_locked(true);
            ui.set_edit_dirty(false);
            ui.set_gesture_active(false);
            ui.set_space_pan(false);
            ui.set_crop_active(false);
            ui.set_crop_ratio(0);
            ui.set_edit_tab(0);
            ui.set_brightness(0.);
            ui.set_contrast(0.);
            ui.set_saturation(100.);
            ui.set_warmth(0.);
            ui.set_straightening(0.);
            ui.set_leveling(false);
            ui.set_drawn(0);
            ui.set_can_undo(false);
            ui.set_can_redo(false);
            ui.invoke_reset_view();
            ui.set_status(
                crate::lang::tr("正在準備編輯預覽…", "Preparing the editing preview…").into(),
            );
            let session = session.clone();
            let weak = ui.as_weak();
            timer.start(
                slint::TimerMode::Repeated,
                Duration::from_millis(16),
                move || {
                    let Some(ui) = weak.upgrade() else {
                        return;
                    };
                    let mut s = session.borrow_mut();
                    let events: Vec<_> = s
                        .worker
                        .as_ref()
                        .map(|w| w.rx.try_iter().collect())
                        .unwrap_or_default();
                    for event in events {
                        match event {
                            Response::Loaded(Err(error)) => {
                                ui.set_edit_locked(false);
                                ui.set_edit_busy(false);
                                ui.set_status(error.into());
                                s.worker = None;
                            }
                            Response::Rendered(id, Err(error)) if id == s.generation => {
                                ui.set_edit_locked(s.saving);
                                ui.set_edit_busy(s.saving);
                                ui.set_drawn(0);
                                ui.set_status(error.into());
                            }
                            Response::Loaded(Ok((image, dims))) => {
                                ui.set_edit_locked(false);
                                let image = image.into_image();
                                ui.set_comparison_photo(image.clone());
                                ui.set_photo(image);
                                // The viewer's turns stay on screen until a preview has them.
                                let size = (dims.0 as i32, dims.1 as i32);
                                let (width, height) = turned(size, ui.get_quarter_turns());
                                ui.set_image_width(width);
                                ui.set_image_height(height);
                                ui.set_edit_busy(false);
                                ui.set_status(
                                    crate::lang::tr(
                                        "編輯副本 · 原始照片保持不變",
                                        "Editing a copy · the original stays as it is",
                                    )
                                    .into(),
                                );
                                if ui.get_quarter_turns() != 0 {
                                    s.render(&ui);
                                }
                            }
                            Response::Rendered(id, Ok(preview)) if id == s.generation => {
                                let dims = preview.dimensions;
                                if s.comparison.as_ref().is_none_or(|previous| {
                                    !std::sync::Arc::ptr_eq(previous, &preview.comparison)
                                }) {
                                    let before = &preview.comparison;
                                    ui.set_comparison_photo(slint::Image::from_rgba8(
                                        slint::SharedPixelBuffer::clone_from_slice(
                                            before.as_raw(),
                                            before.width(),
                                            before.height(),
                                        ),
                                    ));
                                    s.comparison = Some(preview.comparison);
                                }
                                let image = preview.image;
                                s.displayed_geometry = geometry_operations(&s.document.effective());
                                ui.set_photo(image.into_image());
                                if s.drawing.is_none() {
                                    ui.set_drawn(0);
                                }
                                ui.set_quarter_turns(0);
                                ui.set_image_width(dims.0 as i32);
                                ui.set_image_height(dims.1 as i32);
                                ui.set_edit_locked(s.saving);
                                ui.set_edit_busy(s.saving);
                                ui.set_status(
                                    crate::say!(
                                        "{} × {} 像素 · 編輯預覽",
                                        "{} × {} pixels · editing preview",
                                        dims.0,
                                        dims.1
                                    )
                                    .into(),
                                );
                            }
                            Response::Saved(result) => {
                                s.saving = false;
                                ui.set_edit_locked(false);
                                ui.set_edit_busy(false);
                                match result {
                                    Ok(Some((path, exif_kept))) => {
                                        s.document.mark_saved();
                                        s.sync(&ui);
                                        let saved = if exif_kept {
                                            crate::lang::tr("已另存", "Saved")
                                        } else {
                                            crate::lang::tr(
                                                "已另存，但無法保留 EXIF",
                                                "Saved, but without its EXIF",
                                            )
                                        };
                                        ui.set_status(
                                            crate::say!(
                                                "{saved}：{}",
                                                "{saved}: {}",
                                                path.display()
                                            )
                                            .into(),
                                        );
                                    }
                                    Ok(None) => ui.set_status(
                                        crate::lang::tr(
                                            "已取消另存，編輯內容仍保留",
                                            "Not saved. Your edits are still here",
                                        )
                                        .into(),
                                    ),
                                    Err(error) => ui.set_status(error.into()),
                                }
                            }
                            _ => {}
                        }
                    }
                },
            );
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_edit_action(move |action| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if !ui.get_editing() || ui.get_edit_locked() || ui.get_confirm_discard() {
                return;
            }
            let mut s = session.borrow_mut();
            if s.worker.is_none() || s.gesture.is_some() || s.drawing.is_some() {
                return;
            }
            s.document.finish_adjustment();
            if ui.get_crop_active() && !matches!(action, 8 | 9) {
                return;
            }
            match action {
                0 => s.push(&ui, Edit::Rotate),
                1 => s.push(&ui, Edit::FlipH),
                2 => s.push(&ui, Edit::FlipV),
                3 => {
                    s.document.undo();
                    s.render(&ui);
                }
                4 => {
                    s.document.redo();
                    s.render(&ui);
                }
                5 => {
                    s.document.reset();
                    s.render(&ui);
                }
                6 => {
                    s.finish_adjustment(&ui);
                }
                7 => {
                    ui.set_crop_active(true);
                    set_crop(
                        &ui,
                        Rect {
                            x: 0.1,
                            y: 0.1,
                            w: 0.8,
                            h: 0.8,
                        },
                    );
                    reset_crop_ratio(&ui);
                    s.sync(&ui);
                }
                8 => {
                    let bounds = crop(&ui);
                    if bounds.w * (ui.get_image_width() as f32) < 1.
                        || bounds.h * (ui.get_image_height() as f32) < 1.
                    {
                        return;
                    }
                    ui.set_crop_active(false);
                    s.push(
                        &ui,
                        Edit::Crop {
                            x: bounds.x,
                            y: bounds.y,
                            w: bounds.w,
                            h: bounds.h,
                        },
                    );
                }
                9 => {
                    ui.set_crop_active(false);
                    s.sync(&ui);
                }
                10 => {
                    // The original is composed like the preview, so what was cropped away
                    // does not count.
                    let Some(original) = ui.get_comparison_photo().to_rgba8() else {
                        return;
                    };
                    let (brightness, contrast) = editing::auto_tone(original.as_bytes());
                    let before = s.document.adjustment();
                    s.document.set_adjustment(Adjustment {
                        brightness,
                        contrast,
                        ..before
                    });
                    s.document.finish_adjustment();
                    s.render(&ui);
                }
                _ => {}
            }
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_adjust_preview(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if !ui.get_editing() || ui.get_edit_locked() || ui.get_confirm_discard() {
                return;
            }
            let mut s = session.borrow_mut();
            if s.worker.is_none() || s.gesture.is_some() || ui.get_crop_active() {
                return;
            }
            if ui.get_edit_tab() == 0 {
                s.document.set_straightening(ui.get_straightening());
            } else {
                s.document.set_adjustment(Adjustment {
                    brightness: ui.get_brightness().round() as i32,
                    contrast: ui.get_contrast(),
                    saturation: ui.get_saturation(),
                    warmth: ui.get_warmth(),
                });
            }
            s.render(&ui);
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_adjust_finished(move || {
            if let Some(ui) = weak.upgrade() {
                let mut session = session.borrow_mut();
                session.finish_adjustment(&ui);
            }
        });
    }

    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_edit_pointer(move |kind, x, y| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if !ui.get_editing() || ui.get_edit_locked() || ui.get_confirm_discard() {
                return;
            }
            let mut session = session.borrow_mut();
            if session.worker.is_none() {
                return;
            }
            let point = (x.clamp(0., 1.), y.clamp(0., 1.));
            if ui.get_edit_tab() == 2 {
                draw_pointer(&mut session, &ui, kind, point);
            } else {
                pointer(&mut session, &ui, kind, point);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_select_edit_tab(move |tab| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if ui.get_edit_locked() || ui.get_confirm_discard() {
                return;
            }
            let mut session = session.borrow_mut();
            if session.gesture.is_some() || session.drawing.is_some() {
                return;
            }
            session.finish_adjustment(&ui);
            ui.set_crop_active(false);
            ui.set_edit_tab(tab.clamp(0, 2));
            session.sync(&ui);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_crop_ratio_changed(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if ui.get_crop_active() && !ui.get_gesture_active() {
                reset_crop_ratio(&ui);
            }
        });
    }

    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_save_edit(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if !ui.get_editing() || ui.get_edit_locked() || ui.get_confirm_discard() {
                return;
            }
            let mut s = session.borrow_mut();
            if s.worker.is_none()
                || s.gesture.is_some()
                || s.drawing.is_some()
                || ui.get_crop_active()
            {
                return;
            }
            s.finish_adjustment(&ui);
            s.saving = true;
            if let Some(worker) = &s.worker {
                let _ = worker
                    .tx
                    .send(Request::Save(s.document.effective(), s.path.clone()));
                ui.set_edit_busy(true);
                ui.set_edit_locked(true);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_leave_editor(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if ui.get_edit_locked() || ui.get_gesture_active() {
                return;
            }
            if ui.get_edit_dirty() {
                session.borrow_mut().exit_app = false;
                ui.set_confirm_discard(true);
            } else {
                ui.invoke_confirm_leave(true);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        let timer = timer.clone();
        let viewer = viewer.clone();
        ui.on_confirm_leave(move |discard| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            ui.set_confirm_discard(false);
            if !discard {
                return;
            }
            let exit_app = session.borrow().exit_app;
            *session.borrow_mut() = Session::default();
            timer.stop();
            ui.set_leveling(false);
            ui.set_comparison_photo(slint::Image::default());
            ui.set_editing(false);
            // The zoom was about the edited picture, not the photo that comes back.
            ui.invoke_reset_view();
            ui.set_edit_busy(false);
            ui.set_edit_locked(false);
            ui.set_edit_dirty(false);
            ui.set_crop_active(false);
            ui.set_gesture_active(false);
            if exit_app {
                let _ = slint::quit_event_loop();
            } else {
                // A change held for the editor may have removed the edited photo.
                let held = viewer.borrow_mut().held_files.take();
                let held = held
                    .filter(|(folder, files)| !scanned_too_early(&viewer.borrow(), folder, files));
                if held
                    .is_none_or(|(folder, files)| apply_folder_change(&ui, &viewer, folder, files))
                {
                    let index = viewer.borrow().index;
                    select(&ui, &viewer, index);
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.window().on_close_requested(move || {
            if let Some(ui) = weak.upgrade() {
                if ui.get_editing() && (ui.get_edit_locked() || ui.get_gesture_active()) {
                    return slint::CloseRequestResponse::KeepWindowShown;
                }
                if ui.get_editing() && ui.get_edit_dirty() {
                    session.borrow_mut().exit_app = true;
                    ui.set_confirm_discard(true);
                    return slint::CloseRequestResponse::KeepWindowShown;
                }
            }
            slint::CloseRequestResponse::HideWindow
        });
    }
    EditorController { _timer: timer }
}
