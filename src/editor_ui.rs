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

#[derive(Clone, Copy)]
struct CropDrag {
    start: Point,
    bounds: Rect,
    corner: Option<usize>,
    drawing: bool,
}

#[derive(Default)]
struct Session {
    worker: Option<Worker>,
    path: PathBuf,
    ops: Vec<Edit>,
    redo: Vec<Edit>,
    saved: Vec<Edit>,
    draft: Option<Edit>,
    points: Vec<(f32, f32)>,
    crop_drag: Option<CropDrag>,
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
        ui.set_can_undo(!self.ops.is_empty() || self.draft.is_some());
        ui.set_can_redo(!self.redo.is_empty());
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
            self.ops.push(draft);
            self.redo.clear();
        }
        ui.set_brightness(0.);
        ui.set_contrast(0.);
        ui.set_saturation(100.);
    }
    fn push(&mut self, ui: &AppWindow, op: Edit) {
        self.commit_draft(ui);
        self.ops.push(op);
        self.redo.clear();
        self.render(ui, None);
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
            ui.set_edit_dirty(false);
            ui.set_edit_tool(0);
            ui.set_edit_tab(0);
            ui.set_crop_active(false);
            ui.set_crop_ratio(0);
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
                                ui.set_edit_busy(false);
                                ui.set_status(error.into());
                                s.worker = None;
                            }
                            Response::Rendered(id, Err(error)) if id == s.generation => {
                                ui.set_edit_busy(false);
                                ui.set_status(error.into());
                            }
                            Response::Loaded(Ok((image, dims))) => {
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
            if s.worker.is_none() {
                return;
            }
            if ui.get_crop_active() && !matches!(action, 8 | 9) {
                return;
            }
            match action {
                0 => s.push(&ui, Edit::Rotate),
                1 => s.push(&ui, Edit::FlipH),
                2 => s.push(&ui, Edit::FlipV),
                3 => {
                    if let Some(draft) = s.draft.take() {
                        s.redo.push(draft);
                        ui.set_brightness(0.);
                        ui.set_contrast(0.);
                        ui.set_saturation(100.);
                    } else if let Some(op) = s.ops.pop() {
                        s.redo.push(op);
                    }
                    s.render(&ui, None);
                }
                4 => {
                    if let Some(op) = s.redo.pop() {
                        s.ops.push(op);
                    }
                    s.render(&ui, None);
                }
                5 => {
                    s.ops.clear();
                    s.redo.clear();
                    s.draft = None;
                    ui.set_brightness(0.);
                    ui.set_contrast(0.);
                    ui.set_saturation(100.);
                    s.render(&ui, None);
                }
                6 => {
                    s.commit_draft(&ui);
                    s.sync(&ui);
                }
                7 => {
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
                    ui.set_crop_active(false);
                    ui.set_edit_tool(0);
                    s.crop_drag = None;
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
                    s.crop_drag = None;
                    s.sync(&ui);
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
            if s.worker.is_none() {
                return;
            }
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
            if !ui.get_editing() || ui.get_edit_tool() == 0 || ui.get_confirm_discard() {
                return;
            }
            let mut s = session.borrow_mut();
            if s.worker.is_none() {
                return;
            }
            let p = (x.clamp(0., 1.), y.clamp(0., 1.));
            if ui.get_edit_tool() == 1 {
                if kind == 3 {
                    if let Some(drag) = s.crop_drag.take() {
                        set_crop(&ui, drag.bounds);
                    }
                    return;
                }
                if kind == 0 {
                    if ui.get_edit_busy() {
                        return;
                    }
                    let bounds = crop(&ui);
                    let corner = bounds.corner(p, tolerance(&ui));
                    s.crop_drag = Some(CropDrag {
                        start: p,
                        bounds,
                        corner,
                        drawing: corner.is_none() && !bounds.contains(p, (0., 0.)),
                    });
                } else if let Some(drag) = s.crop_drag {
                    let updated = if drag.drawing {
                        geometry::crop_rect(drag.start, p, crop_ratio(&ui))
                    } else if let Some(corner) = drag.corner {
                        geometry::crop_rect(drag.bounds.corners()[3 - corner], p, crop_ratio(&ui))
                    } else {
                        drag.bounds.moved((p.0 - drag.start.0, p.1 - drag.start.1))
                    };
                    if updated.w > 0.001 && updated.h > 0.001 {
                        set_crop(&ui, updated);
                    }
                    if kind == 2 {
                        s.crop_drag = None;
                    }
                }
                s.sync(&ui);
                return;
            }
            if kind == 0 {
                if ui.get_edit_busy() {
                    return;
                }
                s.points = vec![p];
                return;
            }
            if s.points.is_empty() {
                return;
            }
            if s.points.len() < 2048 {
                s.points.push(p);
            }
            let first = s.points[0];
            let paint = color(ui.get_ink());
            let width = ui.get_brush_size() / 1000.;
            let op = match ui.get_edit_tool() {
                2 => Edit::Stroke {
                    points: s.points.clone(),
                    width,
                    color: paint,
                },
                3 => Edit::Arrow {
                    from: first,
                    to: p,
                    width,
                    color: paint,
                },
                4 => {
                    if kind != 2 {
                        return;
                    }
                    let text = ui.get_annotation_text().to_string();
                    if text.trim().is_empty() {
                        s.points.clear();
                        ui.set_status("請先輸入要放上的文字".into());
                        return;
                    }
                    Edit::Text {
                        at: p,
                        text,
                        size: ui.get_text_size() / 1000.,
                        color: paint,
                    }
                }
                _ => return,
            };
            if kind == 2 {
                s.points.clear();
                s.push(&ui, op);
            } else {
                s.render(&ui, Some(op));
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
            if ui.get_crop_active() {
                return;
            }
            let mut s = session.borrow_mut();
            s.commit_draft(&ui);
            if let Some(worker) = &s.worker {
                let _ = worker.tx.send(Request::Save(s.effective(), s.path.clone()));
                ui.set_edit_busy(true);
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
            if ui.get_edit_busy() {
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
            ui.set_edit_dirty(false);
            ui.set_crop_active(false);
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
                if ui.get_editing() && ui.get_edit_busy() {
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
    {
        let weak = ui.as_weak();
        ui.on_crop_ratio_changed(move || {
            if let Some(ui) = weak.upgrade() {
                if ui.get_crop_active() {
                    reset_crop_ratio(&ui);
                }
            }
        });
    }
    EditorController { _timer: timer }
}
