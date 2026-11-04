//! Lazy editor: no worker, image copy, font load or timer starts on viewer launch.
use crate::editor_document::Document;
use crate::editor_geometry::{self as geometry, Point, Rect};
use crate::editor_worker::{Request, Response, Worker, worker};
use crate::{AppWindow, State, editing, select};
use editing::Edit;
use slint::ComponentHandle;
use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Duration};

enum Gesture {
    Draw {
        points: Vec<Point>,
    },
    Object {
        index: usize,
        start: Point,
        bounds: Rect,
        corner: Option<usize>,
        before: Vec<Edit>,
    },
    Crop {
        start: Point,
        bounds: Rect,
        corner: Option<usize>,
        drawing: bool,
    },
}

#[derive(Default)]
struct Session {
    worker: Option<Worker>,
    path: PathBuf,
    original: (u32, u32),
    document: Document,
    selected: Option<usize>,
    gesture: Option<Gesture>,
    generation: u64,
    exit_app: bool,
    saving: bool,
    displayed_geometry: Vec<Edit>,
    comparison: Option<std::sync::Arc<image::RgbaImage>>,
}
fn geometry_operations(operations: &[Edit]) -> Vec<Edit> {
    operations
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Edit::Rotate | Edit::FlipH | Edit::FlipV | Edit::Crop { .. }
            )
        })
        .cloned()
        .collect()
}

impl Session {
    fn sync(&self, ui: &AppWindow) {
        let (brightness, contrast, saturation) = self.document.adjustment();
        ui.set_brightness(brightness as f32);
        ui.set_contrast(contrast);
        ui.set_saturation(saturation);
        let text_draft_dirty = ui.get_text_editing()
            && self.selected.and_then(|index| self.document.ops.get(index)).is_some_and(|edit| {
                matches!(edit, Edit::Text { text, .. } if text.as_str() != ui.get_annotation_text().as_str())
            });
        ui.set_edit_dirty(self.document.is_dirty() || ui.get_crop_active() || text_draft_dirty);
        ui.set_can_undo(self.document.can_undo());
        ui.set_can_redo(self.document.can_redo());
        ui.set_gesture_active(self.gesture.is_some());
        let selected = self
            .selected
            .and_then(|index| geometry::object_bounds(&self.document.ops, index, self.original));
        ui.set_has_selection(selected.is_some());
        let order = editing::annotation_indices(&self.document.ops);
        let position = self
            .selected
            .and_then(|index| order.iter().position(|&candidate| candidate == index));
        ui.set_can_raise(position.is_some_and(|position| position + 1 < order.len()));
        ui.set_can_lower(position.is_some_and(|position| position > 0));
        ui.set_selected_kind(
            self.selected
                .and_then(|index| self.document.ops.get(index))
                .map(geometry::annotation_kind)
                .unwrap_or(0),
        );
        if let Some(bounds) = selected {
            ui.set_selection_x(bounds.x);
            ui.set_selection_y(bounds.y);
            ui.set_selection_w(bounds.w);
            ui.set_selection_h(bounds.h);
            if let Some(Edit::Arrow { from, to, .. }) =
                self.selected.and_then(|index| self.document.ops.get(index))
            {
                let transform = geometry::object_transform(
                    &self.document.ops,
                    self.selected.unwrap(),
                    self.original,
                );
                let from = transform.map(*from);
                let to = transform.map(*to);
                ui.set_selection_from_x(from.0);
                ui.set_selection_from_y(from.1);
                ui.set_selection_to_x(to.0);
                ui.set_selection_to_y(to.1);
            }
        }
    }
    fn render(&mut self, ui: &AppWindow, extra: Option<Edit>) {
        let mut ops = self.document.effective();
        if let Some(extra) = extra {
            ops.push(extra);
        }
        self.generation += 1;
        ui.set_edit_locked(self.saving || geometry_operations(&ops) != self.displayed_geometry);
        if let Some(worker) = &self.worker {
            let _ = worker.tx.send(Request::Render(self.generation, ops));
            ui.set_edit_busy(true);
        }
        self.sync(ui);
    }
    fn commit_draft(&mut self, ui: &AppWindow) {
        self.document.finish_style();
        self.sync(ui);
    }
    fn push(&mut self, ui: &AppWindow, operation: Edit) {
        self.document.push(operation);
        self.render(ui, None);
    }
    fn finish_text(&mut self, ui: &AppWindow) {
        if !ui.get_text_editing() {
            return;
        }
        ui.set_text_editing(false);
        self.document.finish_style();
        if ui.get_annotation_text().trim().is_empty() {
            if let Some(index) = self.selected.take() {
                let before = self.document.ops.clone();
                self.document.ops.remove(index);
                self.document.record(before);
                self.render(ui, None);
            }
        }
        self.sync(ui);
    }

    fn select_object(&mut self, ui: &AppWindow, index: Option<usize>) {
        ui.set_text_editing(false);
        self.selected = index;
        if let Some(edit) = index.and_then(|index| self.document.ops.get(index)) {
            let paint = match edit {
                Edit::Text {
                    text,
                    size,
                    color,
                    style,
                    ..
                } => {
                    ui.set_annotation_text(text.as_str().into());
                    ui.set_text_size(*size * 1000.);
                    ui.set_text_bold(style.bold);
                    ui.set_text_align(style.alignment);
                    ui.set_text_background(style.background);
                    color
                }
                Edit::Arrow { width, color, .. }
                | Edit::Shape { width, color, .. }
                | Edit::Stroke { width, color, .. } => {
                    ui.set_brush_size(*width * 1000.);
                    color
                }
                _ => return,
            };
            let ink = (0..5)
                .find(|&index| color(index)[..3] == paint[..3])
                .unwrap_or(-1);
            ui.set_custom_ink(slint::Color::from_rgb_u8(paint[0], paint[1], paint[2]));
            ui.set_ink_hex(format!("#{:02X}{:02X}{:02X}", paint[0], paint[1], paint[2]).into());
            if let Edit::Arrow { head, .. } = edit {
                ui.set_arrow_head(*head * 100.);
            }
            if let Edit::Shape { filled, .. } = edit {
                ui.set_shape_filled(*filled);
            }
            ui.set_ink(ink);
            ui.set_ink_opacity(paint[3] as f32 / 255. * 100.);
        }
        self.sync(ui);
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

fn text_style(ui: &AppWindow) -> editing::TextStyle {
    editing::TextStyle {
        bold: ui.get_text_bold(),
        alignment: ui.get_text_align(),
        background: ui.get_text_background(),
    }
}

fn parse_ink(value: &str) -> Option<[u8; 3]> {
    let value = value.trim().strip_prefix('#').unwrap_or(value.trim());
    if value.len() != 6 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(value, 16).ok()?;
    Some([(value >> 16) as u8, (value >> 8) as u8, value as u8])
}

fn paint(ui: &AppWindow) -> [u8; 4] {
    let custom = ui.get_custom_ink();
    let mut paint = if ui.get_ink() >= 0 {
        color(ui.get_ink())
    } else {
        [custom.red(), custom.green(), custom.blue(), 255]
    };
    paint[3] = (ui.get_ink_opacity().clamp(5., 100.) / 100. * 255.).round() as u8;
    paint
}

fn pointer(session: &mut Session, ui: &AppWindow, kind: i32, point: Point) {
    if kind == 3 {
        match session.gesture.take() {
            Some(Gesture::Object { before, .. }) => {
                session.document.ops = before;
                session.render(ui, None);
            }
            Some(Gesture::Crop { bounds, .. }) => set_crop(ui, bounds),
            Some(Gesture::Draw { .. }) => session.render(ui, None),
            None => {}
        }
        session.sync(ui);
        return;
    }
    if kind == 0 {
        if ui.get_edit_locked() {
            return;
        }
        session.document.finish_style();
        session.commit_draft(ui);
        let gesture = if ui.get_crop_active() {
            let bounds = crop(ui);
            let corner = bounds.corner(point, tolerance(ui));
            let drawing = corner.is_none() && !bounds.contains(point, (0., 0.));
            Gesture::Crop {
                start: point,
                bounds,
                corner,
                drawing,
            }
        } else if ui.get_edit_tool() == 0 {
            let mut corner = None;
            if let Some(index) = session.selected {
                if let Some(Edit::Arrow { from, to, .. }) = session.document.ops.get(index) {
                    let transform =
                        geometry::object_transform(&session.document.ops, index, session.original);
                    let tolerance = tolerance(ui);
                    corner = [transform.map(*from), transform.map(*to)]
                        .iter()
                        .position(|p| {
                            (point.0 - p.0).abs() <= tolerance.0
                                && (point.1 - p.1).abs() <= tolerance.1
                        });
                } else if let Some(bounds) =
                    geometry::object_bounds(&session.document.ops, index, session.original)
                {
                    corner = bounds.corner(point, tolerance(ui));
                }
            }
            let selected = if corner.is_some() {
                session.selected
            } else {
                geometry::hit_test(
                    &session.document.ops,
                    session.original,
                    point,
                    tolerance(ui),
                )
            };
            session.select_object(ui, selected);
            let Some(index) = selected else {
                return;
            };
            let bounds =
                geometry::object_bounds(&session.document.ops, index, session.original).unwrap();
            Gesture::Object {
                index,
                start: point,
                bounds,
                corner,
                before: session.document.ops.clone(),
            }
        } else {
            session.select_object(ui, None);
            Gesture::Draw {
                points: vec![point],
            }
        };
        session.gesture = Some(gesture);
        session.sync(ui);
        return;
    }
    let Some(mut gesture) = session.gesture.take() else {
        return;
    };
    match &mut gesture {
        Gesture::Crop {
            start,
            bounds,
            corner,
            drawing,
        } => {
            let updated = if *drawing {
                geometry::crop_rect(*start, point, crop_ratio(ui))
            } else if let Some(corner) = *corner {
                geometry::crop_rect(bounds.corners()[3 - corner], point, crop_ratio(ui))
            } else {
                bounds.moved((point.0 - start.0, point.1 - start.1))
            };
            if updated.w > 0.001 && updated.h > 0.001 {
                set_crop(ui, updated);
            }
        }
        Gesture::Object {
            index,
            start,
            bounds,
            corner,
            before,
        } => {
            let transform = geometry::object_transform(before, *index, session.original);
            let mut edit = before[*index].clone();
            if let Some(corner) = *corner {
                if let Edit::Arrow { from, to, .. } = &mut edit {
                    if corner == 0 {
                        *from = transform.inverse(point);
                    } else {
                        *to = transform.inverse(point);
                    }
                } else {
                    let anchor = bounds.corners()[3 - corner];
                    let mut next = if ui.get_constrain_resize() {
                        geometry::crop_rect(anchor, point, Some(bounds.w / bounds.h))
                    } else {
                        Rect::between(anchor, point)
                    };
                    let mut scale = 1.;
                    if let Edit::Text { size, .. } = &edit {
                        scale = (next.w / bounds.w).max(next.h / bounds.h).clamp(0.1, 8.);
                        scale = (*size * scale).clamp(0.005, 0.25) / *size;
                        next.w = bounds.w * scale;
                        next.h = bounds.h * scale;
                        next.x = if corner % 2 == 0 {
                            anchor.0 - next.w
                        } else {
                            anchor.0
                        };
                        next.y = if corner < 2 {
                            anchor.1 - next.h
                        } else {
                            anchor.1
                        };
                    }
                    if next.w > 0.001 && next.h > 0.001 {
                        geometry::map_object(
                            &mut edit,
                            |point| {
                                let point = transform.map(point);
                                transform.inverse((
                                    next.x + (point.0 - bounds.x) * next.w / bounds.w,
                                    next.y + (point.1 - bounds.y) * next.h / bounds.h,
                                ))
                            },
                            scale,
                        );
                    }
                }
            } else {
                let delta = (point.0 - start.0, point.1 - start.1);
                geometry::map_object(
                    &mut edit,
                    |point| {
                        let point = transform.map(point);
                        transform.inverse((point.0 + delta.0, point.1 + delta.1))
                    },
                    1.,
                );
            }
            session.document.ops[*index] = edit;
            if kind == 2 {
                session.document.record(before.clone());
                session.select_object(ui, Some(*index));
            }
            session.render(ui, None);
        }
        Gesture::Draw { points } => {
            if points.len() < 2048 {
                points.push(point);
            }
            let first = points[0];
            let width = ui.get_brush_size() / 1000.;
            let color = paint(ui);
            let mut edit = match ui.get_edit_tool() {
                2 => Edit::Stroke {
                    order: 0,
                    points: points.clone(),
                    width,
                    color,
                },
                3 => Edit::Arrow {
                    order: 0,
                    head: ui.get_arrow_head() / 100.,
                    from: first,
                    to: point,
                    width,
                    color,
                },
                4 => {
                    if kind != 2 {
                        session.gesture = Some(gesture);
                        session.sync(ui);
                        return;
                    }
                    let text = match ui.get_annotation_text().trim() {
                        "" => "文字".to_string(),
                        _ => ui.get_annotation_text().to_string(),
                    };
                    Edit::Text {
                        order: 0,
                        style: text_style(ui),
                        at: point,
                        text,
                        size: ui.get_text_size() / 1000.,
                        color,
                    }
                }
                5 | 6 => Edit::Shape {
                    order: 0,
                    filled: ui.get_shape_filled(),
                    from: first,
                    to: point,
                    ellipse: ui.get_edit_tool() == 6,
                    width,
                    color,
                },
                _ => {
                    session.sync(ui);
                    return;
                }
            };
            edit.set_order(
                session
                    .document
                    .ops
                    .iter()
                    .filter_map(Edit::order)
                    .max()
                    .unwrap_or(0)
                    + 1,
            );
            if kind == 2 {
                let is_text = matches!(edit, Edit::Text { .. });
                session.push(ui, edit);
                if ui.get_edit_tool() == 2 {
                    session.select_object(ui, None);
                } else {
                    ui.set_edit_tool(0);
                    session.select_object(ui, Some(session.document.ops.len() - 1));
                    ui.set_text_editing(is_text);
                }
            } else {
                session.render(ui, Some(edit));
            }
        }
    }
    if kind != 2 {
        session.gesture = Some(gesture);
    }
    session.sync(ui);
}

fn color(index: i32) -> [u8; 4] {
    match index {
        1 => [239, 68, 68, 255],
        2 => [255, 255, 255, 255],
        3 => [20, 24, 32, 255],
        4 => [255, 197, 45, 255],
        _ => [38, 126, 240, 255],
    }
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
        ui.on_annotation_hit(move |x, y| {
            let Some(ui) = weak.upgrade() else {
                return false;
            };
            // A cursor binding can be evaluated while selection properties are updating.
            let Ok(session) = session.try_borrow() else {
                return false;
            };
            geometry::hit_test(
                &session.document.ops,
                session.original,
                (x, y),
                tolerance(&ui),
            )
            .is_some()
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        let timer = timer.clone();
        let viewer = viewer.clone();
        ui.on_enter_editor(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if ui.get_editing() || ui.get_loading() || ui.get_image_width() == 0 || ui.get_picking()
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
                ..Default::default()
            };
            let _ = s.worker.as_ref().unwrap().tx.send(Request::Load(path));
            ui.set_info_open(false);
            ui.set_editor_panel_open(true);
            ui.set_editing(true);
            ui.set_edit_busy(true);
            ui.set_edit_locked(true);
            ui.set_edit_dirty(false);
            ui.set_has_selection(false);
            ui.set_selected_kind(0);
            ui.set_gesture_active(false);
            ui.set_space_pan(false);
            ui.set_crop_active(false);
            ui.set_crop_ratio(0);
            ui.set_ink_opacity(100.);
            ui.set_edit_tool(0);
            ui.set_edit_tab(0);
            ui.set_brightness(0.);
            ui.set_contrast(0.);
            ui.set_saturation(100.);
            ui.set_can_undo(false);
            ui.set_can_redo(false);
            ui.invoke_reset_view();
            ui.set_status("正在準備編輯預覽…".into());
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
                                ui.set_status(error.into());
                            }
                            Response::Loaded(Ok((image, dims))) => {
                                s.original = dims;
                                ui.set_edit_locked(false);
                                let image = image.into_image();
                                ui.set_comparison_photo(image.clone());
                                ui.set_photo(image);
                                ui.set_image_width(dims.0 as i32);
                                ui.set_image_height(dims.1 as i32);
                                ui.set_edit_busy(false);
                                ui.set_status("編輯副本 · 原始照片保持不變".into());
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
                                ui.set_image_width(dims.0 as i32);
                                ui.set_image_height(dims.1 as i32);
                                ui.set_edit_locked(s.saving);
                                ui.set_edit_busy(s.saving);
                                ui.set_status(
                                    format!("{} × {} 像素 · 編輯預覽", dims.0, dims.1).into(),
                                );
                            }
                            Response::Saved(result) => {
                                s.saving = false;
                                ui.set_edit_locked(false);
                                ui.set_edit_busy(false);
                                match result {
                                    Ok(Some(path)) => {
                                        s.document.mark_saved();
                                        s.sync(&ui);
                                        ui.set_status(format!("已另存：{}", path.display()).into());
                                    }
                                    Ok(None) => ui.set_status("已取消另存，編輯內容仍保留".into()),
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
            if s.worker.is_none() || s.gesture.is_some() {
                return;
            }
            s.finish_text(&ui);
            s.document.finish_style();
            if ui.get_crop_active() && !matches!(action, 8 | 9) {
                return;
            }
            if matches!(action, 0..=5) {
                s.select_object(&ui, None);
            }
            match action {
                0 => s.push(&ui, Edit::Rotate),
                1 => s.push(&ui, Edit::FlipH),
                2 => s.push(&ui, Edit::FlipV),
                3 => {
                    s.document.undo();
                    s.render(&ui, None);
                }
                4 => {
                    s.document.redo();
                    s.render(&ui, None);
                }
                5 => {
                    s.document.reset();
                    s.render(&ui, None);
                }
                6 => {
                    s.commit_draft(&ui);
                    s.sync(&ui);
                }
                7 => {
                    s.select_object(&ui, None);
                    ui.set_edit_tool(1);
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
                    ui.set_edit_tool(0);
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
                    ui.set_edit_tool(0);
                    s.sync(&ui);
                }
                10 => {
                    if let Some(index) = s.selected.take() {
                        let before = s.document.ops.clone();
                        s.document.ops.remove(index);
                        s.document.record(before);
                        s.render(&ui, None);
                    }
                }
                11 => {
                    s.select_object(&ui, None);
                }
                12 => {
                    if let Some(index) = s.selected {
                        let before = s.document.ops.clone();
                        let transform = geometry::object_transform(&before, index, s.original);
                        let bounds = geometry::object_bounds(&before, index, s.original).unwrap();
                        let moved = bounds.moved((0.03, 0.03));
                        let delta = (moved.x - bounds.x, moved.y - bounds.y);
                        let mut duplicate = before[index].clone();
                        geometry::map_object(
                            &mut duplicate,
                            |point| {
                                let point = transform.map(point);
                                transform.inverse((point.0 + delta.0, point.1 + delta.1))
                            },
                            1.,
                        );
                        // Keep both objects before the same subsequent crop/rotation operations.
                        s.document.ops.insert(index + 1, duplicate);
                        s.document.record(before);
                        s.select_object(&ui, Some(index + 1));
                        s.render(&ui, None);
                    }
                }
                13 | 14 => {
                    if let Some(index) = s.selected {
                        let mut order = editing::annotation_indices(&s.document.ops);
                        let position = order
                            .iter()
                            .position(|&candidate| candidate == index)
                            .unwrap();
                        let next = if action == 13 {
                            (position + 1).min(order.len() - 1)
                        } else {
                            position.saturating_sub(1)
                        };
                        if next != position {
                            let before = s.document.ops.clone();
                            order.swap(position, next);
                            for (rank, index) in order.into_iter().enumerate() {
                                s.document.ops[index].set_order(rank as i32);
                            }
                            s.document.record(before);
                            s.render(&ui, None);
                        }
                    }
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
            s.selected = None;
            s.document.set_adjustment(
                ui.get_brightness().round() as i32,
                ui.get_contrast(),
                ui.get_saturation(),
            );
            s.render(&ui, None);
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_adjust_finished(move || {
            if let Some(ui) = weak.upgrade() {
                let mut session = session.borrow_mut();
                session.document.finish_style();
                session.sync(&ui);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_nudge_annotation(move |dx, dy| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if !ui.get_editing()
                || ui.get_edit_locked()
                || ui.get_gesture_active()
                || ui.get_text_editing()
                || ui.get_crop_active()
                || ui.get_confirm_discard()
                || ui.get_comparing()
            {
                return;
            }
            let mut session = session.borrow_mut();
            let Some(index) = session.selected else {
                return;
            };
            let transform =
                geometry::object_transform(&session.document.ops, index, session.original);
            let delta = (
                dx / ui.get_image_width().max(1) as f32,
                dy / ui.get_image_height().max(1) as f32,
            );
            let mut edit = session.document.ops[index].clone();
            geometry::map_object(
                &mut edit,
                |point| {
                    let point = transform.map(point);
                    transform.inverse((point.0 + delta.0, point.1 + delta.1))
                },
                1.,
            );
            session.document.replace_style(index, edit);
            session.render(&ui, None);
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
            pointer(&mut session, &ui, kind, (x.clamp(0., 1.), y.clamp(0., 1.)));
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_choose_tool(move |tool| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if ui.get_edit_locked() || ui.get_confirm_discard() {
                return;
            }
            let mut session = session.borrow_mut();
            if session.gesture.is_some() {
                return;
            }
            session.finish_text(&ui);
            session.document.finish_style();
            session.commit_draft(&ui);
            session.select_object(&ui, None);
            ui.set_crop_active(false);
            ui.set_edit_tool(tool);
            if tool == 4 {
                ui.set_annotation_text("".into());
            }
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
        ui.on_edit_text(move || {
            if let Some(ui) = weak.upgrade() {
                if ui.get_editing()
                    && ui.get_selected_kind() == 1
                    && !ui.get_edit_locked()
                    && !ui.get_confirm_discard()
                {
                    if ui.get_gesture_active() {
                        pointer(&mut session.borrow_mut(), &ui, 3, (0., 0.));
                    }
                    ui.set_text_editing(true);
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_finish_text(move || {
            if let Some(ui) = weak.upgrade() {
                if !ui.get_edit_locked() && !ui.get_confirm_discard() {
                    session.borrow_mut().finish_text(&ui);
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_annotation_changed(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if !ui.get_editing() || ui.get_edit_locked() || ui.get_confirm_discard() {
                return;
            }
            let mut session = session.borrow_mut();
            if session.gesture.is_some() {
                return;
            }
            let Some(index) = session.selected else {
                return;
            };
            let mut updated = session.document.ops[index].clone();
            match &mut updated {
                Edit::Text {
                    text, size, color, ..
                } => {
                    let value = ui.get_annotation_text().to_string();
                    if value.trim().is_empty() {
                        ui.set_status("清空後按完成即可刪除文字".into());
                        session.sync(&ui);
                        return;
                    }
                    *text = value;
                    *size = ui.get_text_size() / 1000.;
                    *color = paint(&ui);
                    if let Edit::Text { style, .. } = &mut updated {
                        *style = text_style(&ui);
                    }
                }
                Edit::Arrow { width, color, .. }
                | Edit::Shape { width, color, .. }
                | Edit::Stroke { width, color, .. } => {
                    *width = ui.get_brush_size() / 1000.;
                    *color = paint(&ui);
                }
                _ => return,
            }
            if let Edit::Arrow { head, .. } = &mut updated {
                *head = ui.get_arrow_head() / 100.;
            }
            if let Edit::Shape { filled, .. } = &mut updated {
                *filled = ui.get_shape_filled();
            }
            if updated != session.document.ops[index] {
                session.document.replace_style(index, updated);
                session.render(&ui, None);
            }
            session.sync(&ui);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_apply_color(move |value| {
            let Some(ui) = weak.upgrade() else {
                return false;
            };
            let Some(rgb) = parse_ink(&value) else {
                return false;
            };
            if !ui.get_editing() || ui.get_edit_locked() || ui.get_gesture_active() {
                return false;
            }
            let color = slint::Color::from_rgb_u8(rgb[0], rgb[1], rgb[2]);
            let hex: slint::SharedString =
                format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]).into();
            ui.set_ink(-1);
            ui.set_custom_ink(color);
            ui.set_ink_hex(hex.clone());
            use slint::Model;
            let mut recent = vec![crate::ColorChoice {
                color,
                hex: hex.clone(),
            }];
            recent.extend(
                ui.get_recent_colors()
                    .iter()
                    .filter(|choice| choice.hex != hex)
                    .take(4),
            );
            ui.set_recent_colors(Rc::new(slint::VecModel::from(recent)).into());
            ui.invoke_annotation_changed();
            ui.invoke_adjust_finished();
            true
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_save_edit(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if !ui.get_editing()
                || ui.get_edit_locked()
                || ui.get_text_editing()
                || ui.get_confirm_discard()
            {
                return;
            }
            let mut s = session.borrow_mut();
            if s.worker.is_none() || s.gesture.is_some() || ui.get_crop_active() {
                return;
            }
            s.document.finish_style();
            s.commit_draft(&ui);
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
            session.borrow_mut().finish_text(&ui);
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
            ui.set_comparison_photo(slint::Image::default());
            ui.set_editing(false);
            ui.set_text_editing(false);
            ui.set_edit_busy(false);
            ui.set_edit_locked(false);
            ui.set_edit_dirty(false);
            ui.set_crop_active(false);
            ui.set_has_selection(false);
            ui.set_selected_kind(0);
            ui.set_gesture_active(false);
            if exit_app {
                let _ = slint::quit_event_loop();
            } else {
                let index = viewer.borrow().index;
                select(&ui, &viewer, index);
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_colors_accept_rgb_hex_and_reject_invalid_values() {
        assert_eq!(parse_ink(" #a0B1c2 "), Some([160, 177, 194]));
        assert_eq!(parse_ink("000000"), Some([0, 0, 0]));
        for value in ["#123", "#12345678", "#GG0000", "NaN", "色彩色"] {
            assert_eq!(parse_ink(value), None);
        }
    }
}
