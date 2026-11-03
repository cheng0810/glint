//! Lazy editor: no worker, image copy, font load or timer starts on viewer launch.
use super::*;
use crate::editor_geometry::{self as geometry, Point, Rect};
use editing::Edit;

enum Request {
    Load(PathBuf),
    Render(u64, Vec<Edit>),
    Save(Vec<Edit>, PathBuf),
}
enum Response {
    Loaded(Result<(Pixels, (u32, u32)), String>),
    Rendered(u64, Result<(Pixels, (u32, u32)), String>),
    Saved(Result<Option<PathBuf>, String>),
}
struct Worker {
    tx: mpsc::Sender<Request>,
    rx: mpsc::Receiver<Response>,
}
fn pixels(image: image::RgbaImage) -> Pixels {
    Pixels {
        width: image.width(),
        height: image.height(),
        bytes: image.into_raw(),
        backdrop: None,
    }
}
fn worker() -> Worker {
    let (tx, requests) = mpsc::channel();
    let (responses, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut full = None;
        let mut preview = None;
        while let Ok(mut request) = requests.recv() {
            // Rendering requests can supersede each other; save is issued only while idle.
            if matches!(request, Request::Render(..)) {
                while let Ok(newer) = requests.try_recv() {
                    request = newer;
                }
            }
            let response = match request {
                Request::Load(path) => {
                    let result = read_image(&path).map(|image| {
                        let dims = (image.width(), image.height());
                        let small = image.thumbnail(1400, 1400).into_rgba8();
                        let first = pixels(small.clone());
                        full = Some(image.into_rgba8());
                        preview = Some(small);
                        (first, dims)
                    });
                    Response::Loaded(result)
                }
                Request::Render(id, ops) => {
                    let result = preview
                        .as_ref()
                        .ok_or_else(|| "編輯影像尚未載入".to_string())
                        .and_then(|source| {
                            let rendered = editing::render(source, &ops)?;
                            let original = full.as_ref().unwrap();
                            Ok((
                                pixels(rendered),
                                editing::dimensions(original.width(), original.height(), &ops),
                            ))
                        });
                    Response::Rendered(id, result)
                }
                Request::Save(ops, source_path) => {
                    let stem = source_path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy();
                    let dialog = rfd::FileDialog::new()
                        .set_title("另存編輯副本")
                        .set_directory(source_path.parent().unwrap_or(Path::new(".")))
                        .set_file_name(format!("{stem}-edited.png"))
                        .add_filter("PNG（保留透明度）", &["png"])
                        .add_filter("JPEG", &["jpg", "jpeg"]);
                    #[cfg(feature = "self-test")]
                    let selected = if std::env::var_os("PHOTO_VIEWER_SELF_TEST").is_some() {
                        Some(PathBuf::from(format!(
                            "test-output/editor-integration-{}.png",
                            std::process::id()
                        )))
                    } else {
                        dialog.save_file()
                    };
                    #[cfg(not(feature = "self-test"))]
                    let selected = dialog.save_file();
                    Response::Saved(match selected {
                        None => Ok(None),
                        Some(mut path) => {
                            if path.extension().is_none() {
                                path.set_extension("png");
                            }
                            full.as_ref()
                                .ok_or_else(|| "沒有可儲存的影像".to_string())
                                .and_then(|source| editing::render(source, &ops))
                                .and_then(|image| editing::save_copy(image, &path))
                                .map(|_| Some(path))
                        }
                    })
                }
            };
            if responses.send(response).is_err() {
                break;
            }
        }
    });
    Worker { tx, rx }
}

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
    ops: Vec<Edit>,
    undo: Vec<Vec<Edit>>,
    redo: Vec<Vec<Edit>>,
    saved: Vec<Edit>,
    draft: Option<Edit>,
    style_before: Option<Vec<Edit>>,
    selected: Option<usize>,
    gesture: Option<Gesture>,
    generation: u64,
    exit_app: bool,
}
impl Session {
    fn effective(&self) -> Vec<Edit> {
        let mut ops = self.ops.clone();
        if let Some(draft) = &self.draft {
            ops.push(draft.clone());
        }
        ops
    }
    fn sync(&self, ui: &AppWindow) {
        ui.set_edit_dirty(self.effective() != self.saved || ui.get_crop_active());
        ui.set_can_undo(
            !self.undo.is_empty() || self.draft.is_some() || self.style_before.is_some(),
        );
        ui.set_can_redo(!self.redo.is_empty());
        ui.set_gesture_active(self.gesture.is_some());
        let selected = self
            .selected
            .and_then(|index| geometry::object_bounds(&self.ops, index, self.original));
        ui.set_has_selection(selected.is_some());
        ui.set_selected_kind(
            self.selected
                .and_then(|index| self.ops.get(index))
                .map(geometry::annotation_kind)
                .unwrap_or(0),
        );
        if let Some(bounds) = selected {
            ui.set_selection_x(bounds.x);
            ui.set_selection_y(bounds.y);
            ui.set_selection_w(bounds.w);
            ui.set_selection_h(bounds.h);
            if let Some(Edit::Arrow { from, to, .. }) =
                self.selected.and_then(|index| self.ops.get(index))
            {
                let transform =
                    geometry::object_transform(&self.ops, self.selected.unwrap(), self.original);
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
        let mut ops = self.effective();
        if let Some(extra) = extra {
            ops.push(extra);
        }
        self.generation += 1;
        if let Some(worker) = &self.worker {
            let _ = worker.tx.send(Request::Render(self.generation, ops));
            ui.set_edit_busy(true);
        }
        self.sync(ui);
    }
    fn commit_draft(&mut self, ui: &AppWindow) {
        if let Some(draft) = self.draft.take() {
            let before = self.ops.clone();
            self.ops.push(draft);
            self.record(before);
        }
        ui.set_brightness(0.);
        ui.set_contrast(0.);
        ui.set_saturation(100.);
    }
    fn push(&mut self, ui: &AppWindow, op: Edit) {
        self.finish_style();
        self.commit_draft(ui);
        let before = self.ops.clone();
        self.ops.push(op);
        self.record(before);
        self.render(ui, None);
    }
    fn record(&mut self, before: Vec<Edit>) {
        if before == self.ops {
            return;
        }
        self.undo.push(before);
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    fn finish_style(&mut self) {
        if let Some(before) = self.style_before.take() {
            self.record(before);
        }
    }
    fn select_object(&mut self, ui: &AppWindow, index: Option<usize>) {
        self.selected = index;
        if let Some(edit) = index.and_then(|index| self.ops.get(index)) {
            let paint = match edit {
                Edit::Text {
                    text, size, color, ..
                } => {
                    ui.set_annotation_text(text.as_str().into());
                    ui.set_text_size(*size * 1000.);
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
                .unwrap_or(0);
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

fn paint(ui: &AppWindow) -> [u8; 4] {
    let mut paint = color(ui.get_ink());
    paint[3] = (ui.get_ink_opacity().clamp(5., 100.) / 100. * 255.).round() as u8;
    paint
}

fn pointer(session: &mut Session, ui: &AppWindow, kind: i32, point: Point) {
    if kind == 3 {
        match session.gesture.take() {
            Some(Gesture::Object { before, .. }) => {
                session.ops = before;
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
        if ui.get_edit_busy() {
            return;
        }
        session.finish_style();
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
                if let Some(Edit::Arrow { from, to, .. }) = session.ops.get(index) {
                    let transform =
                        geometry::object_transform(&session.ops, index, session.original);
                    let tolerance = tolerance(ui);
                    corner = [transform.map(*from), transform.map(*to)]
                        .iter()
                        .position(|p| {
                            (point.0 - p.0).abs() <= tolerance.0
                                && (point.1 - p.1).abs() <= tolerance.1
                        });
                } else if let Some(bounds) =
                    geometry::object_bounds(&session.ops, index, session.original)
                {
                    corner = bounds.corner(point, tolerance(ui));
                }
            }
            let selected = if corner.is_some() {
                session.selected
            } else {
                geometry::hit_test(&session.ops, session.original, point, tolerance(ui))
            };
            session.select_object(ui, selected);
            let Some(index) = selected else {
                return;
            };
            let bounds = geometry::object_bounds(&session.ops, index, session.original).unwrap();
            Gesture::Object {
                index,
                start: point,
                bounds,
                corner,
                before: session.ops.clone(),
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
                    let mut next = Rect::between(anchor, point);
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
            session.ops[*index] = edit;
            if kind == 2 {
                session.record(before.clone());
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
            let edit = match ui.get_edit_tool() {
                2 => Edit::Stroke {
                    points: points.clone(),
                    width,
                    color,
                },
                3 => Edit::Arrow {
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
                    let text = ui.get_annotation_text().to_string();
                    if text.trim().is_empty() {
                        ui.set_status("請先輸入文字".into());
                        session.sync(ui);
                        return;
                    }
                    Edit::Text {
                        at: point,
                        text,
                        size: ui.get_text_size() / 1000.,
                        color,
                    }
                }
                5 | 6 => Edit::Shape {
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
            if kind == 2 {
                session.push(ui, edit);
                if ui.get_edit_tool() == 2 {
                    session.select_object(ui, None);
                } else {
                    ui.set_edit_tool(0);
                    session.select_object(ui, Some(session.ops.len() - 1));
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
            geometry::hit_test(&session.ops, session.original, (x, y), tolerance(&ui)).is_some()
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
                                ui.set_edit_busy(false);
                                ui.set_status(error.into());
                            }
                            Response::Loaded(Ok((image, dims))) => {
                                s.original = dims;
                                ui.set_edit_locked(false);
                                ui.set_photo(image.into_image());
                                ui.set_image_width(dims.0 as i32);
                                ui.set_image_height(dims.1 as i32);
                                ui.set_edit_busy(false);
                                ui.set_status("編輯副本 · 原始照片保持不變".into());
                            }
                            Response::Rendered(id, Ok((image, dims))) if id == s.generation => {
                                ui.set_photo(image.into_image());
                                ui.set_image_width(dims.0 as i32);
                                ui.set_image_height(dims.1 as i32);
                                ui.set_edit_busy(false);
                                ui.set_status(
                                    format!("{} × {} 像素 · 編輯預覽", dims.0, dims.1).into(),
                                );
                            }
                            Response::Saved(result) => {
                                ui.set_edit_locked(false);
                                ui.set_edit_busy(false);
                                match result {
                                    Ok(Some(path)) => {
                                        s.saved = s.effective();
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
            if !ui.get_editing() || ui.get_edit_busy() || ui.get_confirm_discard() {
                return;
            }
            let mut s = session.borrow_mut();
            if s.worker.is_none() || s.gesture.is_some() {
                return;
            }
            s.finish_style();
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
                    if s.draft.is_some() {
                        let current = s.effective();
                        s.draft = None;
                        s.redo.push(current);
                        ui.set_brightness(0.);
                        ui.set_contrast(0.);
                        ui.set_saturation(100.);
                    } else if let Some(before) = s.undo.pop() {
                        let current = std::mem::replace(&mut s.ops, before);
                        s.redo.push(current);
                    }
                    s.render(&ui, None);
                }
                4 => {
                    if let Some(after) = s.redo.pop() {
                        let before = std::mem::replace(&mut s.ops, after);
                        s.undo.push(before);
                    }
                    s.render(&ui, None);
                }
                5 => {
                    s.commit_draft(&ui);
                    let before = std::mem::take(&mut s.ops);
                    s.record(before);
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
                        let before = s.ops.clone();
                        s.ops.remove(index);
                        s.record(before);
                        s.render(&ui, None);
                    }
                }
                11 => {
                    s.select_object(&ui, None);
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
            if !ui.get_editing() || ui.get_edit_busy() || ui.get_confirm_discard() {
                return;
            }
            let mut s = session.borrow_mut();
            if s.worker.is_none() || s.gesture.is_some() || ui.get_crop_active() {
                return;
            }
            s.finish_style();
            s.redo.clear();
            s.draft = if ui.get_brightness() == 0.
                && ui.get_contrast() == 0.
                && ui.get_saturation() == 100.
            {
                None
            } else {
                Some(Edit::Adjust {
                    brightness: ui.get_brightness().round() as i32,
                    contrast: ui.get_contrast(),
                    saturation: ui.get_saturation(),
                })
            };
            s.render(&ui, None);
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
            if ui.get_edit_busy() || ui.get_confirm_discard() {
                return;
            }
            let mut session = session.borrow_mut();
            if session.gesture.is_some() {
                return;
            }
            session.finish_style();
            session.commit_draft(&ui);
            session.select_object(&ui, None);
            ui.set_crop_active(false);
            ui.set_edit_tool(tool);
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
            let before = session.ops.clone();
            match &mut session.ops[index] {
                Edit::Text {
                    text, size, color, ..
                } => {
                    let value = ui.get_annotation_text().to_string();
                    if value.trim().is_empty() {
                        ui.set_status("文字不可空白，可使用刪除移除標註".into());
                        return;
                    }
                    *text = value;
                    *size = ui.get_text_size() / 1000.;
                    *color = paint(&ui);
                }
                Edit::Arrow { width, color, .. }
                | Edit::Shape { width, color, .. }
                | Edit::Stroke { width, color, .. } => {
                    *width = ui.get_brush_size() / 1000.;
                    *color = paint(&ui);
                }
                _ => return,
            }
            if before != session.ops {
                if session.style_before.is_none() {
                    session.style_before = Some(before);
                }
                session.redo.clear();
                session.render(&ui, None);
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
            if !ui.get_editing() || ui.get_edit_busy() || ui.get_confirm_discard() {
                return;
            }
            let mut s = session.borrow_mut();
            if s.gesture.is_some() || ui.get_crop_active() {
                return;
            }
            s.finish_style();
            s.commit_draft(&ui);
            if let Some(worker) = &s.worker {
                let _ = worker.tx.send(Request::Save(s.effective(), s.path.clone()));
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
            if ui.get_edit_busy() || ui.get_gesture_active() {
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
            ui.set_editing(false);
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
                if ui.get_editing() && (ui.get_edit_busy() || ui.get_gesture_active()) {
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
