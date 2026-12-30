//! Lazy editor: no worker, image copy or timer starts on viewer launch.
use crate::annotate::{self, Backing, Cover, Nib, Shape, Style};
use crate::editor_document::{Adjustment, Document};
use crate::editor_geometry::{self as geometry, Point, Rect};
use crate::editor_worker::{Copying, Request, Response, Worker, worker};
use crate::shape_edit;
use crate::{
    AppWindow, DrawTool, EditAction, EditTarget, Events, GripPoint, State, announce,
    apply_folder_change, editing, scanned_too_early, select, turned,
};
use editing::Edit;
use slint::ComponentHandle;
use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::atomic::Ordering, time::Duration};

struct CropGesture {
    start: Point,
    bounds: Rect,
    corner: Option<usize>,
    drawing: bool,
}

/// The panel shows sizes in thousandths of the longer side of the picture.
const PANEL: f32 = 1000.;
/// A shorter drag is a click that went astray.
const SHORTEST_DRAG: f32 = 0.008;
/// The same in pixels on screen, so that zooming in allows smaller ones.
const SHORTEST_DRAG_SHOWN: f32 = 8.;

/// Less than this many pixels on screen is a click.
const CLICK: f32 = 4.;
/// How near on screen a shape or its grip is picked up.
const REACH: f32 = 8.;

/// How far on screen a copied shape lies from the first one.
const BESIDE: f32 = 16.;

/// A drag in the Annotate tab, with its start in pixels of the picture.
#[derive(Clone)]
enum Drag {
    /// Draws a new shape, unless it stays a click.
    New {
        start: Point,
        /// Where a brush went, as fractions of the picture.
        points: Vec<Point>,
        /// Stays set when the drag returns to where it began.
        moved: bool,
    },
    /// Moves the selected shape, or one of its grips.
    Change {
        start: Point,
        shape: Shape,
        grip: Option<usize>,
        moved: bool,
    },
    /// Takes away every shape it touches, from the place it was at last on the photo.
    Erase { last: Option<Point> },
}

/// Text being typed on the photo. It becomes an operation once finished.
struct Typing {
    /// The operation it changes, whose text is hidden meanwhile.
    index: Option<usize>,
    /// The size of the picture it is drawn on, and its upper left corner there.
    picture: Point,
    corner: Point,
    /// The height of its letters, as a fraction of the longer side of that picture.
    size: f32,
}

#[derive(Default)]
struct Session {
    worker: Option<Worker>,
    path: PathBuf,
    document: Document,
    gesture: Option<CropGesture>,
    drawing: Option<Drag>,
    typing: Option<Typing>,
    /// The operation of the shape that was picked up.
    selected: Option<usize>,
    /// What the bar changed last, as `restyle` numbers it.
    restyled: i32,
    /// The full-resolution size of the photo.
    size: (u32, u32),
    /// Where the eraser is on the photo, as fractions of it.
    eraser: Option<Point>,
    /// The operations of the shapes that the last preview fades, because the eraser is on them.
    faded: Vec<usize>,
    /// Another preview is due once the one being rendered arrives.
    outdated: bool,
    generation: u64,
    exit_app: bool,
    saving: bool,
    /// The editor closes once the picture is saved.
    leaving: bool,
    displayed_geometry: Vec<Edit>,
    comparison: Option<std::sync::Arc<image::RgbaImage>>,
    /// The quarter turns the photo came with from the viewer.
    turns: usize,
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
        show_adjustment(ui, &adjustment);
        ui.set_straightening(self.document.straightening());
        let mut composition = self.document.effective();
        composition.retain(Edit::is_geometry);
        ui.set_recomposed(composition != vec![Edit::Rotate; self.turns]);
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
        self.outdated = false;
        self.faded = self.under_eraser(ui);
        ui.set_edit_locked(self.saving || geometry_operations(&ops) != self.displayed_geometry);
        if let Some(worker) = &self.worker {
            let _ = worker
                .tx
                .send(Request::Render(self.generation, ops, self.faded.clone()));
            ui.set_edit_busy(true);
        }
        self.sync(ui);
    }
    /// Renders at the pace of the worker, so that a long drag shows every frame it finishes.
    fn render_soon(&mut self, ui: &AppWindow) {
        if ui.get_edit_busy() {
            self.outdated = true;
            self.sync(ui);
        } else {
            self.render(ui);
        }
    }
    /// The size of the picture that a shape was drawn on, and where that picture is now.
    fn placement(&self, index: usize) -> (Point, geometry::Placement) {
        let ops = &self.document.ops;
        let size = editing::dimensions(self.size.0, self.size.1, &ops[..index]);
        let placement = editing::placement(size, &ops[index + 1..]);
        ((size.0 as f32, size.1 as f32), placement)
    }
    /// The operations of the shapes that a press of the eraser would remove.
    fn under_eraser(&self, ui: &AppWindow) -> Vec<usize> {
        let Some(place) = self.eraser else {
            return Vec::new();
        };
        let (width, height) = (ui.get_image_width() as f32, ui.get_image_height() as f32);
        let point = (place.0 * width, place.1 * height);
        let reach = on_screen(ui, ui.get_eraser_reach());
        (0..self.document.ops.len())
            .filter(|index| self.touched(*index, point, reach))
            .collect()
    }
    fn touched(&self, index: usize, point: Point, reach: f32) -> bool {
        self.document.shape(index).is_some_and(|shape| {
            let (size, placement) = self.placement(index);
            shape_edit::touches(shape, size, placement.back(point), reach)
        })
    }
    /// The topmost shape under a point.
    fn shape_at(&self, point: Point, reach: f32) -> Option<usize> {
        (0..self.document.ops.len())
            .rev()
            .find(|index| self.touched(*index, point, reach))
    }
    /// What a press picks up from the selected shape: a grip, or all of it.
    fn grab(&self, point: Point, reach: f32) -> Option<(Shape, Option<usize>)> {
        let index = self.selected?;
        let shape = self.document.shape(index)?;
        let (size, placement) = self.placement(index);
        let point = placement.back(point);
        let grip = shape_edit::grip(shape, size, point, reach);
        (grip.is_some() || shape_edit::touches(shape, size, point, reach))
            .then(|| (shape.clone(), grip))
    }
    /// Selects a shape and shows its style in the panel, or selects none.
    fn select(&mut self, ui: &AppWindow, index: Option<usize>) {
        self.finish_adjustment(ui);
        self.selected = index.filter(|index| self.document.shape(*index).is_some());
        self.show_selection(ui);
        let Some(shape) = self.selected.and_then(|index| self.document.shape(index)) else {
            return;
        };
        let (tool, size, color) = look(shape);
        ui.set_draw_tool(tool);
        ui.set_tool_size((size * PANEL).round());
        let [red, green, blue, alpha] = color;
        ui.set_draw_color(slint::Color::from_rgb_u8(red, green, blue));
        ui.set_draw_opacity((f32::from(alpha) / 2.55).round());
        match shape {
            Shape::Text { backing, .. } => ui.set_text_backing(*backing as i32),
            Shape::Mosaic { cover, .. } | Shape::Smear { cover, .. } => {
                ui.set_cover_style(cover.style as i32);
                ui.set_cover_grain((cover.grain * PANEL).round());
                ui.set_cover_brush(matches!(shape, Shape::Smear { .. }));
            }
            _ => {}
        }
    }
    /// Outlines the selected shape and puts its grips where they are on screen.
    fn show_selection(&self, ui: &AppWindow) {
        let mut path = String::new();
        let mut grips = Vec::new();
        if let Some((index, shape)) = self
            .selected
            .and_then(|index| Some((index, self.document.shape(index)?)))
        {
            let (size, placement) = self.placement(index);
            path = path_through(
                shape_edit::outline(shape, size)
                    .into_iter()
                    .map(|point| placement.forward(point)),
            );
            let (width, height) = (ui.get_image_width() as f32, ui.get_image_height() as f32);
            for point in shape_edit::grips(shape, size) {
                let (x, y) = placement.forward(point);
                grips.push(GripPoint {
                    x: x / width.max(1.),
                    y: y / height.max(1.),
                });
            }
        }
        ui.set_shape_selected(!grips.is_empty());
        ui.set_selected_path(path.into());
        ui.set_grips(Rc::new(slint::VecModel::from(grips)).into());
    }
    fn finish_adjustment(&mut self, ui: &AppWindow) {
        // Hiding the text that is being typed is not a change of its own.
        if self.typing.is_none() {
            self.document.finish_adjustment();
        }
        self.sync(ui);
    }
    /// One more than the highest number on the photo.
    fn next_number(&self) -> u32 {
        let values = self
            .document
            .ops
            .iter()
            .filter_map(|operation| match operation {
                Edit::Draw(Shape::Number { value, .. }) => Some(*value),
                _ => None,
            });
        values.max().unwrap_or(0) + 1
    }
    /// Starts typing at a point of the picture on screen.
    fn type_at(&mut self, ui: &AppWindow, point: Point) {
        let picture = (ui.get_image_width() as f32, ui.get_image_height() as f32);
        let size = ui.get_tool_size() / PANEL;
        let line = annotate::text_extent(" ").1 * size * picture.0.max(picture.1);
        let corner = (point.0, point.1 - line / 2.);
        ui.set_draw_text("".into());
        self.type_from(ui, corner, size);
        self.typing = Some(Typing {
            index: None,
            picture,
            corner,
            size,
        });
        self.sync(ui);
    }
    /// Starts changing text that is already drawn. It is typed upright, even if it was turned.
    fn retype(&mut self, ui: &AppWindow, index: usize) {
        let Some(Shape::Text { at, size, text, .. }) = self.document.shape(index).cloned() else {
            return;
        };
        self.select(ui, Some(index));
        let (picture, placement) = self.placement(index);
        let unit = size * picture.0.max(picture.1);
        let extent = annotate::text_extent(&text);
        let half = (extent.0 * unit / 2., extent.1 * unit / 2.);
        let middle = (at.0 * picture.0, at.1 * picture.1);
        let shown = placement.forward(middle);
        ui.set_draw_text((&text).into());
        let longer = ui.get_image_width().max(ui.get_image_height()) as f32;
        let corner = (shown.0 - half.0, shown.1 - half.1);
        self.type_from(ui, corner, unit / longer.max(1.));
        self.typing = Some(Typing {
            index: Some(index),
            picture,
            corner: (middle.0 - half.0, middle.1 - half.1),
            size,
        });
        self.selected = None;
        self.show_selection(ui);
        if let Some(mut hidden) = self.document.shape(index).cloned() {
            if let Shape::Text { text, .. } = &mut hidden {
                text.clear();
            }
            self.document.set_shape(index, hidden);
        }
        self.render(ui);
    }
    /// Opens the field with its upper left corner at a point of the picture on screen.
    fn type_from(&self, ui: &AppWindow, corner: Point, size: f32) {
        ui.set_typed_x(corner.0 / (ui.get_image_width() as f32).max(1.));
        ui.set_typed_y(corner.1 / (ui.get_image_height() as f32).max(1.));
        ui.set_typed_size(size);
        // The saved text has this font whatever the language of the window.
        crate::fonts::use_chinese();
        ui.set_typing(true);
    }
    /// Draws what was typed. Nothing is left of an empty text.
    fn finish_typing(&mut self, ui: &AppWindow) {
        let Some(typing) = self.typing.take() else {
            return;
        };
        ui.set_typing(false);
        let text = ui.get_draw_text().trim_end().to_owned();
        let before = typing.index.and_then(|index| {
            self.document.cancel_adjustment();
            Some((index, self.document.shape(index)?.clone()))
        });
        if text.trim().is_empty() {
            if let Some((index, _)) = before {
                self.document.remove_shape(index);
                self.render(ui);
            }
            self.sync(ui);
            return;
        }
        let color = chosen(ui);
        let size = typing.size.min(shape_edit::largest_text(&text));
        let extent = annotate::text_extent(&text);
        let unit = size * typing.picture.0.max(typing.picture.1);
        let middle = (
            typing.corner.0 + extent.0 * unit / 2.,
            typing.corner.1 + extent.1 * unit / 2.,
        );
        // The words stay on screen, upright, until a preview has them.
        let current = (ui.get_image_width() as f32, ui.get_image_height() as f32);
        let shown = typing
            .index
            .map_or(middle, |index| self.placement(index).1.forward(middle));
        ui.set_draw_text((&text).into());
        show_shape(
            ui,
            Some(&Shape::Text {
                at: (shown.0 / current.0.max(1.), shown.1 / current.1.max(1.)),
                size: unit / current.0.max(current.1).max(1.),
                color,
                text: String::new(),
                backing: Backing::None,
            }),
        );
        let drawn = Shape::Text {
            at: (middle.0 / typing.picture.0, middle.1 / typing.picture.1),
            size,
            color,
            text,
            backing: backing(ui),
        };
        match before {
            None => self.push(ui, Edit::Draw(drawn)),
            Some((index, before)) => {
                if !same_text(&before, &drawn) {
                    self.document.set_shape(index, drawn);
                    self.document.finish_adjustment();
                }
                self.render(ui);
            }
        }
    }
    /// Puts a copy of a shape beside it, and selects the copy.
    fn duplicate(&mut self, ui: &AppWindow, index: usize) {
        let Some(shape) = self.document.shape(index).cloned() else {
            return;
        };
        let (size, placement) = self.placement(index);
        let outline = shape_edit::outline(&shape, size).into_iter();
        let end = outline
            .map(|point| placement.forward(point))
            .fold((0., 0.), |end: Point, point| {
                (end.0.max(point.0), end.1.max(point.1))
            });
        // To the lower right, unless that would leave the picture.
        let step = on_screen(ui, BESIDE);
        let by = |end: f32, side: i32| {
            if end + step <= side as f32 {
                step
            } else {
                -step
            }
        };
        let by = (
            by(end.0, ui.get_image_width()),
            by(end.1, ui.get_image_height()),
        );
        let ends = (placement.back((0., 0.)), placement.back(by));
        if let Some(copy) = shape_edit::dragged(&shape, size, None, ends, 0.) {
            let copy = self.document.add_beside(index, copy);
            self.select(ui, Some(copy));
            self.render(ui);
        }
    }
    fn push(&mut self, ui: &AppWindow, operation: Edit) {
        self.document.push(operation);
        self.render(ui);
    }
}

fn show_adjustment(ui: &AppWindow, adjustment: &Adjustment) {
    ui.set_brightness(adjustment.brightness as f32);
    ui.set_contrast(adjustment.contrast);
    // Shown around zero, like the other sliders.
    ui.set_saturation(adjustment.saturation - 100.);
    ui.set_warmth(adjustment.warmth);
    ui.set_highlights(adjustment.highlights);
    ui.set_shadows(adjustment.shadows);
    ui.set_sharpness(adjustment.sharpness);
}

pub(crate) fn shown_adjustment(ui: &AppWindow) -> Adjustment {
    Adjustment {
        brightness: ui.get_brightness().round() as i32,
        contrast: ui.get_contrast(),
        saturation: ui.get_saturation() + 100.,
        warmth: ui.get_warmth(),
        highlights: ui.get_highlights(),
        shadows: ui.get_shadows(),
        sharpness: ui.get_sharpness(),
    }
}

/// The tool that draws a shape, with its size and color.
fn look(shape: &Shape) -> (DrawTool, f32, [u8; 4]) {
    let opaque = |cover: &Cover| [cover.color[0], cover.color[1], cover.color[2], 255];
    match shape {
        Shape::Arrow { size, color, .. } => (DrawTool::Arrow, *size, *color),
        Shape::Text { size, color, .. } => (DrawTool::Text, *size, *color),
        // A box is not drawn with a brush, so it leaves the usual one.
        Shape::Mosaic { cover, .. } => (DrawTool::Cover, 0.06, opaque(cover)),
        Shape::Smear { cover, width, .. } => (DrawTool::Cover, *width, opaque(cover)),
        Shape::Stroke {
            width, color, nib, ..
        } => {
            let tool = match nib {
                Nib::Pen => DrawTool::Pen,
                Nib::Highlighter => DrawTool::Highlighter,
                Nib::Marker => DrawTool::Marker,
                Nib::Pencil => DrawTool::Pencil,
            };
            (tool, *width, *color)
        }
        Shape::Frame {
            width,
            color,
            round,
            ..
        } => {
            let tool = if *round {
                DrawTool::Ellipse
            } else {
                DrawTool::Rectangle
            };
            (tool, *width, *color)
        }
        Shape::Number { size, color, .. } => (DrawTool::Number, *size, *color),
    }
}

fn backing(ui: &AppWindow) -> Backing {
    match ui.get_text_backing() {
        1 => Backing::Fill,
        2 => Backing::Outline,
        _ => Backing::None,
    }
}

/// Whether typing left the text as it was. Its place is computed again, so it may be off a little.
fn same_text(before: &Shape, after: &Shape) -> bool {
    match (before, after) {
        (
            Shape::Text {
                size,
                color,
                text,
                backing,
                ..
            },
            Shape::Text {
                size: new_size,
                color: new_color,
                text: new_text,
                backing: new_backing,
                ..
            },
        ) => (size, color, text, backing) == (new_size, new_color, new_text, new_backing),
        _ => false,
    }
}

/// The color to draw with, and how opaque it is.
fn chosen(ui: &AppWindow) -> [u8; 4] {
    let color = ui.get_draw_color();
    let alpha = (ui.get_draw_opacity() * 2.55).round() as u8;
    [color.red(), color.green(), color.blue(), alpha]
}

/// How the panel is set to cover things up.
fn cover(ui: &AppWindow) -> Cover {
    let color = ui.get_draw_color();
    Cover {
        style: match ui.get_cover_style() {
            0 => Style::Tiles,
            1 => Style::Blur,
            _ => Style::Solid,
        },
        grain: ui.get_cover_grain() / PANEL,
        color: [color.red(), color.green(), color.blue()],
    }
}

fn path_through(points: impl Iterator<Item = Point>) -> String {
    let mut path = open_path(points);
    path.push('Z');
    path
}

/// The points of a line without those that are at most `off` beside it, because every pointer move
/// draws all of it again.
fn thinned(points: &[Point], off: f32) -> Vec<Point> {
    // Enough to skip at once, and few enough to look at again for every point.
    const RUN: usize = 32;
    let mut kept: Vec<Point> = points.first().copied().into_iter().collect();
    let mut start = 0;
    for end in 2..points.len() {
        let side = [points[start], points[end]];
        let skipped = &points[start + 1..end];
        let beside = |point: &Point| annotate::off_path(&side, *point) > off;
        if skipped.len() > RUN || skipped.iter().any(beside) {
            start = end - 1;
            kept.push(points[start]);
        }
    }
    kept.extend(points.last().filter(|_| points.len() > 1));
    kept
}

fn open_path(points: impl Iterator<Item = Point>) -> String {
    let mut path = String::new();
    for (index, (x, y)) in points.enumerate() {
        let command = if index == 0 { 'M' } else { 'L' };
        path.push_str(&format!("{command} {x} {y} "));
    }
    path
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

/// Pixels of the picture under this many on screen.
fn on_screen(ui: &AppWindow, pixels: f32) -> f32 {
    pixels / ui.get_display_scale().max(0.001)
}

/// How far from a point of the picture the chosen tool picks up shapes.
fn tool_reach(ui: &AppWindow) -> f32 {
    let erasing = ui.get_draw_tool() == DrawTool::Eraser;
    let reach = if erasing {
        ui.get_eraser_reach()
    } else {
        REACH
    };
    on_screen(ui, reach)
}

fn shortest_drag(ui: &AppWindow) -> f32 {
    let longer = ui.get_image_width().max(ui.get_image_height()) as f32;
    (longer * SHORTEST_DRAG).min(on_screen(ui, SHORTEST_DRAG_SHOWN))
}

/// The shape that a drag from `start` to `point` makes with the chosen tool.
fn shape(ui: &AppWindow, start: Point, point: Point, points: &[Point]) -> Option<Shape> {
    let (width, height) = (ui.get_image_width() as f32, ui.get_image_height() as f32);
    let across = (point.0 - start.0) * width;
    let down = (point.1 - start.1) * height;
    let shortest = shortest_drag(ui);
    match ui.get_draw_tool() {
        DrawTool::Arrow => (across.hypot(down) >= shortest).then_some(Shape::Arrow {
            from: start,
            to: point,
            size: ui.get_tool_size() / PANEL,
            color: chosen(ui),
        }),
        // Typed or numbered once the button is let go.
        DrawTool::Text | DrawTool::Number => None,
        tool @ (DrawTool::Pen | DrawTool::Highlighter | DrawTool::Marker | DrawTool::Pencil) => {
            Some(Shape::Stroke {
                points: points.to_vec(),
                width: ui.get_tool_size() / PANEL,
                color: chosen(ui),
                nib: match tool {
                    DrawTool::Pen => Nib::Pen,
                    DrawTool::Highlighter => Nib::Highlighter,
                    DrawTool::Marker => Nib::Marker,
                    _ => Nib::Pencil,
                },
            })
        }
        tool @ (DrawTool::Rectangle | DrawTool::Ellipse) => {
            (across.abs() >= shortest && down.abs() >= shortest).then_some(Shape::Frame {
                from: start,
                to: point,
                width: ui.get_tool_size() / PANEL,
                color: chosen(ui),
                round: tool == DrawTool::Ellipse,
            })
        }
        DrawTool::Eraser => None,
        DrawTool::Cover if ui.get_cover_brush() => Some(Shape::Smear {
            points: points.to_vec(),
            width: ui.get_tool_size() / PANEL,
            cover: cover(ui),
        }),
        DrawTool::Cover => {
            (across.abs() >= shortest && down.abs() >= shortest).then_some(Shape::Mosaic {
                from: start,
                to: point,
                cover: cover(ui),
            })
        }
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
            ui.set_drawn_alpha(1.);
            let place = |point: &Point| (point.0 * width, point.1 * height);
            let outline = annotate::arrow(place(from), place(to), size * width.max(height));
            path = path_through(outline.into_iter());
        }
        Some(Shape::Text { at, size, .. }) => {
            shown = 2;
            ui.set_drawn_x(at.0);
            ui.set_drawn_y(at.1);
            ui.set_drawn_size(*size);
        }
        Some(Shape::Smear {
            points,
            width: across,
            ..
        }) => {
            shown = 4;
            // A dab has no length to draw, so it gets a little.
            let place = |point: &Point| (point.0 * width, point.1 * height);
            let end = points
                .last()
                .map(|point| (place(point).0 + 0.1, place(point).1));
            path = open_path(points.iter().map(place).chain(end));
            ui.set_drawn_size(*across);
        }
        Some(Shape::Stroke {
            points,
            width: across,
            nib,
            ..
        }) => {
            ui.set_drawn_alpha(nib.strength());
            let place = |point: &Point| (point.0 * width, point.1 * height);
            if matches!(nib, Nib::Pen | Nib::Marker) {
                let radius = across * width.max(height) / 2.;
                let points: Vec<Point> = points.iter().map(place).collect();
                let points = thinned(&points, on_screen(ui, 0.25));
                for part in annotate::swept(&points, radius, *nib, 12) {
                    // Slint tells holes from their direction, for which it needs the last side too.
                    let around = part.iter().rev().chain(part.last()).copied();
                    path.push_str(&path_through(around));
                }
                ui.set_drawn_path(path.into());
                ui.set_drawn(1);
                return;
            }
            shown = 5;
            let end = points
                .last()
                .map(|point| (place(point).0 + 0.1, place(point).1));
            path = open_path(points.iter().map(place).chain(end));
            ui.set_drawn_size(across * nib.share());
        }
        Some(Shape::Frame {
            from,
            to,
            width: across,
            round,
            ..
        }) => {
            shown = 5;
            ui.set_drawn_alpha(1.);
            let place = |point: &Point| (point.0 * width, point.1 * height);
            path = open_path(annotate::frame(place(from), place(to), *round).into_iter());
            ui.set_drawn_size(*across);
        }
        Some(Shape::Number { .. }) => {}
        Some(Shape::Mosaic { from, to, .. }) => {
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

/// `outside` tells that the pointer left the photo, and `place` is the closest one on it.
fn draw_pointer(session: &mut Session, ui: &AppWindow, kind: i32, place: Point, outside: bool) {
    if kind == 3 {
        if matches!(session.drawing.take(), Some(Drag::Change { .. })) {
            session.document.cancel_adjustment();
            session.show_selection(ui);
            session.render(ui);
        }
        show_shape(ui, None);
        session.sync(ui);
        return;
    }
    let (width, height) = (ui.get_image_width() as f32, ui.get_image_height() as f32);
    let point = (place.0 * width, place.1 * height);
    let erasing = ui.get_draw_tool() == DrawTool::Eraser;
    let reach = tool_reach(ui);
    if kind == 0 {
        if session.typing.is_some() {
            // This press only ends the typing.
            session.finish_typing(ui);
            return;
        }
        session.finish_adjustment(ui);
        let grabbed = session.grab(point, reach);
        session.drawing = Some(match grabbed {
            _ if erasing => Drag::Erase { last: Some(point) },
            Some((shape, grip)) => Drag::Change {
                start: point,
                shape,
                grip,
                moved: false,
            },
            None => Drag::New {
                start: point,
                points: vec![place],
                moved: false,
            },
        });
    }
    let Some(mut drag) = session.drawing.take() else {
        return;
    };
    let clicked =
        |start: Point| (point.0 - start.0).hypot(point.1 - start.1) < on_screen(ui, CLICK);
    match &mut drag {
        Drag::Erase { last } => {
            if outside {
                *last = None;
            } else {
                // A quick drag skips places, so look along the way.
                let from = last.unwrap_or(point);
                let way = (point.0 - from.0, point.1 - from.1);
                let steps = (way.0.hypot(way.1) / reach.max(0.001)).ceil().max(1.);
                let mut erased = false;
                for step in 0..=steps as usize {
                    let part = step as f32 / steps;
                    let place = (from.0 + way.0 * part, from.1 + way.1 * part);
                    while let Some(index) = session.shape_at(place, reach) {
                        session.document.remove_shape(index);
                        erased = true;
                    }
                }
                *last = Some(point);
                if erased {
                    session.render_soon(ui);
                }
            }
        }
        Drag::New {
            start,
            points,
            moved,
        } => {
            *moved |= !clicked(*start);
            // Closer points would not change what a round brush covers.
            let spacing =
                (ui.get_tool_size() / PANEL * width.max(height) / 8.).max(on_screen(ui, 2.));
            // The end always counts, or a cover would stop short of it.
            if points.last().is_none_or(|last| {
                (kind == 2 && *last != place)
                    || ((place.0 - last.0) * width).hypot((place.1 - last.1) * height) >= spacing
            }) {
                points.push(place);
            }
            let picks = !*moved
                && (session.selected.is_some() || session.shape_at(*start, reach).is_some());
            let from = (start.0 / width.max(1.), start.1 / height.max(1.));
            let shape = (!picks).then(|| shape(ui, from, place, points)).flatten();
            show_shape(ui, shape.as_ref());
            if kind == 2 {
                if picks {
                    session.select(ui, session.shape_at(*start, reach));
                } else {
                    session.select(ui, None);
                    if let Some(shape) = shape {
                        session.push(ui, Edit::Draw(shape));
                    } else if ui.get_draw_tool() == DrawTool::Text {
                        session.type_at(ui, *start);
                    } else if ui.get_draw_tool() == DrawTool::Number {
                        let color = chosen(ui);
                        let value = session.next_number();
                        let size = ui.get_tool_size() / PANEL;
                        session.push(
                            ui,
                            Edit::Draw(Shape::Number {
                                at: place,
                                size,
                                color,
                                value,
                            }),
                        );
                    }
                }
            }
        }
        Drag::Change {
            start,
            shape,
            grip,
            moved,
        } => {
            *moved |= !clicked(*start);
            if let Some(index) = session.selected.filter(|_| *moved) {
                let (size, placement) = session.placement(index);
                let ends = (placement.back(*start), placement.back(point));
                let shortest = shortest_drag(ui);
                if let Some(shape) = shape_edit::dragged(shape, size, *grip, ends, shortest) {
                    session.document.set_shape(index, shape);
                    session.show_selection(ui);
                    session.render_soon(ui);
                }
            }
            if kind == 2 {
                session.finish_adjustment(ui);
                if let Some(shape) = session.selected.and_then(|at| session.document.shape(at))
                    && *moved
                    && grip.is_some()
                    && !matches!(shape, Shape::Mosaic { .. })
                {
                    ui.set_tool_size((look(shape).1 * PANEL).round());
                }
                if !*moved && grip.is_none() {
                    // Another shape may lie on top of the selected one.
                    let top = session.shape_at(*start, reach);
                    let text = top.filter(|top| {
                        let shape = session.document.shape(*top);
                        session.selected == Some(*top) && matches!(shape, Some(Shape::Text { .. }))
                    });
                    match text {
                        Some(text) => session.retype(ui, text),
                        None => session.select(ui, top),
                    }
                }
            }
        }
    }
    if kind != 2 {
        session.drawing = Some(drag);
    }
    session.sync(ui);
}

/// Gives the selected shape what was changed in the bar: 0 its color, 1 its size, 2 its cover,
/// 3 what is behind its text, and 4 its color while it still changes. Sliders say when they are
/// done, so only a color that was picked is a finished step at once.
fn restyle(session: &mut Session, ui: &AppWindow, part: i32) {
    if let Some(typing) = &mut session.typing {
        if part == 1 {
            typing.size = ui.get_tool_size() / PANEL;
            let longer = ui.get_image_width().max(ui.get_image_height()) as f32;
            let scale = typing.picture.0.max(typing.picture.1) / longer.max(1.);
            ui.set_typed_size(typing.size * scale);
        }
        return;
    }
    let Some(index) = session.selected else {
        return;
    };
    let Some(mut shape) = session.document.shape(index).cloned() else {
        return;
    };
    // A change of something else is a step of its own.
    if part == 0 || session.restyled != part {
        session.finish_adjustment(ui);
        session.restyled = part;
    }
    match (&mut shape, part) {
        (
            Shape::Arrow { color, .. }
            | Shape::Text { color, .. }
            | Shape::Stroke { color, .. }
            | Shape::Frame { color, .. }
            | Shape::Number { color, .. },
            0 | 4,
        ) => *color = chosen(ui),
        (Shape::Text { size, text, .. }, 1) => {
            *size = (ui.get_tool_size() / PANEL).min(shape_edit::largest_text(text));
        }
        (
            Shape::Arrow { size, .. }
            | Shape::Number { size, .. }
            | Shape::Smear { width: size, .. }
            | Shape::Stroke { width: size, .. }
            | Shape::Frame { width: size, .. },
            1,
        ) => *size = ui.get_tool_size() / PANEL,
        (Shape::Text { backing: old, .. }, 3) => *old = backing(ui),
        (Shape::Mosaic { cover: old, .. } | Shape::Smear { cover: old, .. }, 0 | 2 | 4) => {
            *old = cover(ui);
        }
        _ => return,
    }
    session.document.set_shape(index, shape);
    if part == 0 {
        session.finish_adjustment(ui);
    }
    session.show_selection(ui);
    session.render_soon(ui);
}

/// Fades what the eraser would remove now.
fn eraser_moved(session: &mut Session, ui: &AppWindow, place: Point) {
    session.eraser = (place.0 >= 0.).then_some(place);
    if session.worker.is_some() && session.under_eraser(ui) != session.faded {
        session.render_soon(ui);
    }
}

/// 0 draws, 1 selects, 2 moves, 3 and 4 resize along either diagonal, and 5 types.
fn draw_cursor(session: &Session, ui: &AppWindow, place: Point) -> i32 {
    let (width, height) = (ui.get_image_width() as f32, ui.get_image_height() as f32);
    let point = (place.0 * width, place.1 * height);
    let reach = on_screen(ui, REACH);
    match session.grab(point, reach) {
        Some((_, None)) => 2,
        Some((shape, Some(grip))) => {
            let (size, placement) = session.placement(session.selected.unwrap_or_default());
            let grips = shape_edit::grips(&shape, size);
            let opposite = placement.forward(grips[grips.len() - 1 - grip]);
            let held = placement.forward(grips[grip]);
            if (held.0 > opposite.0) == (held.1 > opposite.1) {
                3
            } else {
                4
            }
        }
        None if session.shape_at(point, reach).is_some() => 1,
        None if ui.get_draw_tool() == DrawTool::Text => 5,
        None => 0,
    }
}

/// Whether the picture can be edited now.
fn ready(ui: &AppWindow) -> bool {
    ui.get_editing() && !ui.get_edit_locked() && !ui.get_confirm_discard()
}

/// Opens the shown photo in the editor, and shows what the worker answers until it is left.
fn enter(
    ui: &AppWindow,
    viewer: &RefCell<State>,
    session: &Rc<RefCell<Session>>,
    timer: &slint::Timer,
) {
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
        turns: ui.get_quarter_turns().max(0) as usize,
        ..Default::default()
    };
    let _ = s.worker.as_ref().unwrap().tx.send(Request::Load(path));
    crate::compare::end(ui);
    ui.set_info_open(false);
    ui.set_batch_note("".into());
    ui.set_editing(true);
    // Deleted photos cannot come back while editing.
    ui.invoke_hide_undo();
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
    show_adjustment(ui, &Adjustment::default());
    ui.set_straightening(0.);
    ui.set_leveling(false);
    ui.set_recomposed(false);
    ui.set_drawn(0);
    ui.set_typing(false);
    s.show_selection(ui);
    ui.set_can_undo(false);
    ui.set_can_redo(false);
    ui.invoke_reset_view();
    ui.set_status(crate::lang::tr("正在準備編輯預覽…", "Preparing the editing preview…").into());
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
                received(&ui, &mut s, event);
            }
        },
    );
}

/// Shows what the worker answered.
fn received(ui: &AppWindow, s: &mut Session, event: Response) {
    match event {
        Response::Loaded(Err(error)) => {
            ui.set_edit_locked(false);
            ui.set_edit_busy(false);
            announce(ui, error);
            s.worker = None;
        }
        Response::Rendered(id, Err(error)) if id == s.generation => {
            ui.set_edit_locked(s.saving);
            ui.set_edit_busy(s.saving);
            ui.set_drawn(0);
            ui.set_batch_note("".into());
            announce(ui, error);
            if s.outdated {
                s.render(ui);
            }
        }
        Response::Loaded(Ok((image, dims))) => {
            ui.set_edit_locked(false);
            let image = image.into_image();
            ui.set_comparison_photo(image.clone());
            ui.set_original_photo(image.clone());
            ui.set_original_width(dims.0 as i32);
            ui.set_original_height(dims.1 as i32);
            ui.set_original_turns(ui.get_quarter_turns());
            ui.set_photo(image);
            // The viewer's turns stay on screen until a preview has them.
            s.size = dims;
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
                s.render(ui);
            }
        }
        Response::Rendered(id, Ok(preview)) if id == s.generation => {
            let dims = preview.dimensions;
            if s.comparison
                .as_ref()
                .is_none_or(|previous| !std::sync::Arc::ptr_eq(previous, &preview.comparison))
            {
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
            if !matches!(s.drawing, Some(Drag::New { .. })) {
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
            if s.outdated {
                s.render(ui);
            }
        }
        Response::Saved(result) => {
            s.saving = false;
            let leaving = std::mem::take(&mut s.leaving);
            ui.set_edit_locked(false);
            ui.set_edit_busy(false);
            // The eraser may have left a mark while the worker was saving.
            if s.outdated && !(leaving && matches!(result, Ok(Some(_)))) {
                s.render(ui);
            }
            match result {
                Ok(Some((path, exif_kept))) => {
                    s.document.mark_saved();
                    s.sync(ui);
                    let saved = if exif_kept {
                        crate::lang::tr("已儲存", "Saved")
                    } else {
                        crate::lang::tr("已儲存，但無法保留 EXIF", "Saved, but without its EXIF")
                    };
                    announce(
                        ui,
                        crate::say!("{saved}：{}", "{saved}: {}", path.display()),
                    );
                    if leaving {
                        // The session is in use until this returns.
                        let weak = ui.as_weak();
                        slint::Timer::single_shot(Duration::ZERO, move || {
                            if let Some(ui) = weak.upgrade() {
                                ui.invoke_confirm_leave(true);
                            }
                        });
                    }
                }
                Ok(None) => {
                    ui.set_restarting(false);
                    announce(
                        ui,
                        crate::lang::tr(
                            "已取消另存，編輯內容仍保留",
                            "Not saved. Your edits are still here",
                        ),
                    );
                }
                Err(error) => {
                    ui.set_restarting(false);
                    announce(ui, error);
                }
            }
            // A batch may have ended meanwhile, and both results matter.
            let note = ui.get_batch_note();
            if !note.is_empty() {
                let both = format!("{note} · {}", ui.get_status());
                ui.set_batch_note(both.into());
            }
        }
        _ => {}
    }
}

fn run_action(ui: &AppWindow, session: &RefCell<Session>, action: EditAction) {
    if !ready(ui) {
        return;
    }
    let mut s = session.borrow_mut();
    if s.worker.is_none() || s.gesture.is_some() || s.drawing.is_some() {
        return;
    }
    ui.set_batch_note("".into());
    ui.set_sampling(false);
    s.finish_typing(ui);
    s.document.finish_adjustment();
    if ui.get_crop_active() && !matches!(action, EditAction::ApplyCrop | EditAction::CancelCrop) {
        return;
    }
    let selected = matches!(
        action,
        EditAction::DeleteShape | EditAction::DuplicateShape | EditAction::RetypeShape
    );
    if !selected {
        s.select(ui, None);
    }
    match action {
        EditAction::Rotate => s.push(ui, Edit::Rotate),
        EditAction::FlipHorizontal => s.push(ui, Edit::FlipH),
        EditAction::FlipVertical => s.push(ui, Edit::FlipV),
        EditAction::Undo => {
            s.document.undo();
            s.render(ui);
        }
        EditAction::Redo => {
            s.document.redo();
            s.render(ui);
        }
        EditAction::RestorePhoto => {
            s.document.reset();
            s.render(ui);
        }
        EditAction::StartCrop => {
            ui.set_crop_active(true);
            set_crop(
                ui,
                Rect {
                    x: 0.1,
                    y: 0.1,
                    w: 0.8,
                    h: 0.8,
                },
            );
            reset_crop_ratio(ui);
            s.sync(ui);
        }
        EditAction::ApplyCrop => {
            let bounds = crop(ui);
            if bounds.w * (ui.get_image_width() as f32) < 1.
                || bounds.h * (ui.get_image_height() as f32) < 1.
            {
                return;
            }
            ui.set_crop_active(false);
            s.push(
                ui,
                Edit::Crop {
                    x: bounds.x,
                    y: bounds.y,
                    w: bounds.w,
                    h: bounds.h,
                },
            );
        }
        EditAction::CancelCrop => {
            ui.set_crop_active(false);
            s.sync(ui);
        }
        EditAction::AutoTone => {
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
            s.render(ui);
        }
        EditAction::DeleteShape => {
            if let Some(index) = s.selected {
                s.document.remove_shape(index);
                s.select(ui, None);
                s.render(ui);
            }
        }
        EditAction::ResetAdjustments => {
            s.document.set_adjustment(Adjustment::default());
            s.document.finish_adjustment();
            s.render(ui);
        }
        EditAction::StartText => {
            ui.set_status(crate::lang::tr("點一下照片就能打字", "Click the photo to type").into())
        }
        EditAction::DuplicateShape => {
            if let Some(index) = s.selected {
                s.duplicate(ui, index);
            }
        }
        EditAction::RetypeShape => {
            if let Some(index) = s.selected {
                s.retype(ui, index);
            }
        }
        // The selection was dropped above.
        EditAction::Deselect => {}
    }
}

/// Shows the sliders of the open tab in the picture.
fn preview_adjustment(ui: &AppWindow, session: &RefCell<Session>) {
    if !ready(ui) {
        return;
    }
    let mut s = session.borrow_mut();
    if s.worker.is_none() || s.gesture.is_some() || ui.get_crop_active() {
        return;
    }
    if ui.get_edit_tab() == 0 {
        s.document.set_straightening(ui.get_straightening());
    } else {
        s.document.set_adjustment(shown_adjustment(ui));
    }
    s.render(ui);
}

/// Selects what the menu is opened on. Shapes can be picked up only in the tab that draws them.
fn menu_target(ui: &AppWindow, session: &RefCell<Session>, (x, y): Point) -> EditTarget {
    let mut s = session.borrow_mut();
    let busy = s.worker.is_none() || s.gesture.is_some() || s.drawing.is_some();
    if !ready(ui) || busy {
        return EditTarget::Nothing;
    }
    ui.set_sampling(false);
    s.finish_typing(ui);
    let point = (
        x.clamp(0., 1.) * ui.get_image_width() as f32,
        y.clamp(0., 1.) * ui.get_image_height() as f32,
    );
    let found = (ui.get_edit_tab() == 2)
        .then(|| s.shape_at(point, tool_reach(ui)))
        .flatten();
    s.select(ui, found);
    match found.and_then(|index| s.document.shape(index)) {
        None => EditTarget::Photo,
        Some(Shape::Text { .. }) => EditTarget::Text,
        Some(_) => EditTarget::Mark,
    }
}

/// A press, move or release on the picture, at a share of its size.
fn picture_pointer(ui: &AppWindow, session: &RefCell<Session>, kind: i32, x: f32, y: f32) {
    if !ready(ui) {
        return;
    }
    let point = (x.clamp(0., 1.), y.clamp(0., 1.));
    if ui.get_sampling() && kind == 0 {
        // It styles what is selected, which borrows the session.
        match crate::palette::color_at(&ui.get_photo(), point) {
            Some(color) => ui.invoke_color_sampled(color),
            None => ui.set_sampling(false),
        }
        return;
    }
    let mut session = session.borrow_mut();
    if session.worker.is_none() {
        return;
    }
    if kind == 0 {
        // The next step has its own messages.
        ui.set_batch_note("".into());
    }
    if ui.get_edit_tab() == 2 {
        let outside = kind != 0 && point != (x, y);
        draw_pointer(&mut session, ui, kind, point, outside);
    } else {
        pointer(&mut session, ui, kind, point);
    }
}

fn select_tab(ui: &AppWindow, session: &RefCell<Session>, tab: i32) {
    if ui.get_edit_locked() || ui.get_confirm_discard() {
        return;
    }
    let mut session = session.borrow_mut();
    if session.gesture.is_some() || session.drawing.is_some() {
        return;
    }
    session.finish_typing(ui);
    session.select(ui, None);
    ui.set_crop_active(false);
    ui.set_edit_tab(tab.clamp(0, 2));
    session.sync(ui);
}

fn save(ui: &AppWindow, session: &RefCell<Session>) {
    if !ready(ui) {
        return;
    }
    let mut s = session.borrow_mut();
    if s.worker.is_none() || s.gesture.is_some() || s.drawing.is_some() || ui.get_crop_active() {
        return;
    }
    start_saving(ui, &mut s);
}

/// Copies the picture with the edits so far, in full size. A crop that is still being chosen is
/// one of them, as it is when saving before leaving.
fn copy(ui: &AppWindow, viewer: &RefCell<State>, session: &RefCell<Session>, tx: &Events) {
    if !ui.get_editing() || ui.get_confirm_discard() {
        return;
    }
    let mut s = session.borrow_mut();
    // The full picture is there once its size is known.
    let busy = s.saving || s.gesture.is_some() || s.drawing.is_some() || s.size == (0, 0);
    if busy {
        return;
    }
    s.finish_typing(ui);
    let mut ops = s.document.effective();
    if ui.get_crop_active() {
        let Rect { x, y, w, h } = crop(ui);
        ops.push(Edit::Crop { x, y, w, h });
    }
    let Some(worker) = &s.worker else {
        return;
    };
    let mut viewer = viewer.borrow_mut();
    // It replaces a copy of the viewer that is still in progress.
    viewer.copying = None;
    let copying = Copying {
        id: viewer.copy_request.fetch_add(1, Ordering::Relaxed) + 1,
        latest: viewer.copy_request.clone(),
        generation: viewer.generation.load(Ordering::Relaxed),
        tx: tx.clone(),
    };
    ui.set_copying(true);
    let _ = worker.tx.send(Request::Copy(ops, copying));
}

fn start_saving(ui: &AppWindow, s: &mut Session) {
    ui.set_sampling(false);
    ui.set_batch_note("".into());
    s.finish_typing(ui);
    s.select(ui, None);
    s.saving = true;
    if let Some(worker) = &s.worker {
        let _ = worker
            .tx
            .send(Request::Save(s.document.effective(), s.path.clone()));
        ui.set_edit_busy(true);
        ui.set_edit_locked(true);
    }
}

/// Leaves, or asks first when there are unsaved edits.
fn leave(ui: &AppWindow, session: &RefCell<Session>) {
    if ui.get_edit_locked() || ui.get_gesture_active() {
        return;
    }
    session.borrow_mut().finish_typing(ui);
    // An earlier wish to close Glint ended when it stayed open.
    session.borrow_mut().exit_app = false;
    if ui.get_edit_dirty() {
        ui.set_confirm_discard(true);
    } else {
        ui.invoke_confirm_leave(true);
    }
}

/// Saves the edits, and leaves once they are safe.
fn save_and_leave(ui: &AppWindow, session: &RefCell<Session>) {
    ui.set_confirm_discard(false);
    if ui.get_crop_active() {
        // The chosen part of the picture is one of the unsaved edits.
        run_action(ui, session, EditAction::ApplyCrop);
    }
    let mut s = session.borrow_mut();
    if s.worker.is_none() || s.saving || ui.get_crop_active() {
        if !s.saving {
            ui.set_restarting(false);
        }
        return;
    }
    s.leaving = true;
    // The preview of the crop may still be on its way, and saving does not need it.
    start_saving(ui, &mut s);
}

/// Answers the question about unsaved edits.
fn confirm_leave(
    ui: &AppWindow,
    viewer: &Rc<RefCell<State>>,
    session: &RefCell<Session>,
    timer: &slint::Timer,
    discard: bool,
) {
    ui.set_confirm_discard(false);
    if !discard {
        ui.set_restarting(false);
        return;
    }
    let exit_app = session.borrow().exit_app;
    *session.borrow_mut() = Session::default();
    session.borrow().show_selection(ui);
    timer.stop();
    ui.set_typing(false);
    ui.set_leveling(false);
    ui.set_comparison_photo(slint::Image::default());
    ui.set_original_photo(slint::Image::default());
    ui.set_editing(false);
    ui.set_batch_note("".into());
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
        let held =
            held.filter(|(folder, files)| !scanned_too_early(&viewer.borrow(), folder, files));
        if held.is_none_or(|(folder, files)| apply_folder_change(ui, viewer, folder, files)) {
            let index = viewer.borrow().index;
            select(ui, viewer, index);
        }
    }
}

/// Keeps the window open while a picture is being saved or has unsaved edits.
fn close_requested(ui: &AppWindow, session: &RefCell<Session>) -> slint::CloseRequestResponse {
    if ui.get_editing() && (ui.get_edit_locked() || ui.get_gesture_active()) {
        // Unless the save that is under way closes Glint by itself.
        let s = session.borrow();
        if !(s.leaving && s.exit_app) {
            ui.set_restarting(false);
        }
        return slint::CloseRequestResponse::KeepWindowShown;
    }
    if ui.get_editing() {
        session.borrow_mut().finish_typing(ui);
    }
    if ui.get_editing() && ui.get_edit_dirty() {
        session.borrow_mut().exit_app = true;
        ui.set_confirm_discard(true);
        return slint::CloseRequestResponse::KeepWindowShown;
    }
    slint::CloseRequestResponse::HideWindow
}

pub struct EditorController {
    _timer: Rc<slint::Timer>,
}
pub(crate) fn install(ui: &AppWindow, viewer: Rc<RefCell<State>>, tx: &Events) -> EditorController {
    let session = Rc::new(RefCell::new(Session::default()));
    let timer = Rc::new(slint::Timer::default());

    {
        let (weak, viewer, session, timer) =
            (ui.as_weak(), viewer.clone(), session.clone(), timer.clone());
        ui.on_enter_editor(move || {
            if let Some(ui) = weak.upgrade() {
                enter(&ui, &viewer, &session, &timer);
            }
        });
    }
    {
        let (weak, viewer, session) = (ui.as_weak(), viewer.clone(), session.clone());
        let tx = tx.clone();
        ui.on_copy_edited(move || {
            if let Some(ui) = weak.upgrade() {
                copy(&ui, &viewer, &session, &tx);
            }
        });
    }
    {
        let (weak, session) = (ui.as_weak(), session.clone());
        ui.on_edit_action(move |action| {
            if let Some(ui) = weak.upgrade() {
                run_action(&ui, &session, action);
            }
        });
    }
    {
        let (weak, session) = (ui.as_weak(), session.clone());
        ui.on_adjust_preview(move || {
            if let Some(ui) = weak.upgrade() {
                preview_adjustment(&ui, &session);
            }
        });
    }
    {
        let (weak, session) = (ui.as_weak(), session.clone());
        ui.on_adjust_finished(move || {
            if let Some(ui) = weak.upgrade() {
                session.borrow_mut().finish_adjustment(&ui);
            }
        });
    }
    {
        let (weak, session) = (ui.as_weak(), session.clone());
        ui.on_edit_pointer(move |kind, x, y| {
            if let Some(ui) = weak.upgrade() {
                picture_pointer(&ui, &session, kind, x, y);
            }
        });
    }
    {
        let (weak, session) = (ui.as_weak(), session.clone());
        ui.on_menu_target(move |x, y| {
            weak.upgrade()
                .map_or(EditTarget::Nothing, |ui| menu_target(&ui, &session, (x, y)))
        });
    }
    {
        let (weak, session) = (ui.as_weak(), session.clone());
        ui.on_eraser_moved(move |x, y| {
            if let Some(ui) = weak.upgrade() {
                eraser_moved(&mut session.borrow_mut(), &ui, (x, y));
            }
        });
    }
    crate::palette::install(ui);
    {
        let weak = ui.as_weak();
        let session = session.clone();
        ui.on_draw_styled(move |part| {
            if let Some(ui) = weak.upgrade()
                && !ui.get_edit_locked()
                && !ui.get_gesture_active()
            {
                restyle(&mut session.borrow_mut(), &ui, part);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let session = session.clone();
        // The path only tells the caller to ask again once the selection changes.
        ui.on_draw_cursor_at(
            move |x, y, _path| match (weak.upgrade(), session.try_borrow()) {
                (Some(ui), Ok(session)) => draw_cursor(&session, &ui, (x, y)),
                _ => 0,
            },
        );
    }
    {
        let (weak, session) = (ui.as_weak(), session.clone());
        ui.on_select_edit_tab(move |tab| {
            if let Some(ui) = weak.upgrade() {
                select_tab(&ui, &session, tab);
            }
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
        let (weak, session) = (ui.as_weak(), session.clone());
        ui.on_save_edit(move || {
            if let Some(ui) = weak.upgrade() {
                save(&ui, &session);
            }
        });
    }
    {
        let (weak, session) = (ui.as_weak(), session.clone());
        ui.on_save_and_leave(move || {
            if let Some(ui) = weak.upgrade() {
                save_and_leave(&ui, &session);
            }
        });
    }
    {
        let (weak, session) = (ui.as_weak(), session.clone());
        ui.on_leave_editor(move || {
            if let Some(ui) = weak.upgrade() {
                leave(&ui, &session);
            }
        });
    }
    {
        let (weak, viewer, session, timer) =
            (ui.as_weak(), viewer.clone(), session.clone(), timer.clone());
        ui.on_confirm_leave(move |discard| {
            if let Some(ui) = weak.upgrade() {
                confirm_leave(&ui, &viewer, &session, &timer, discard);
            }
        });
    }
    {
        let (weak, session) = (ui.as_weak(), session.clone());
        ui.window()
            .on_close_requested(move || match weak.upgrade() {
                Some(ui) => close_requested(&ui, &session),
                None => slint::CloseRequestResponse::HideWindow,
            });
    }
    EditorController { _timer: timer }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thinned_line_keeps_its_shape() {
        let wave: Vec<Point> = (0..500)
            .map(|x| (x as f32, (x as f32 / 30.).sin() * 40.))
            .collect();
        let kept = thinned(&wave, 0.25);
        assert!(kept.len() < 120, "{}", kept.len());
        assert_eq!((kept[0], kept[kept.len() - 1]), (wave[0], wave[499]));
        for point in &wave {
            assert!(annotate::off_path(&kept, *point) <= 0.25, "{point:?}");
        }
        // Back over itself, the farthest point stays.
        let back = [(0., 0.), (5., 0.), (9., 0.), (5., 0.), (1., 0.)];
        assert_eq!(thinned(&back, 0.25), [(0., 0.), (9., 0.), (1., 0.)]);
        for few in [&back[..0], &back[..1], &back[..2]] {
            assert_eq!(thinned(few, 0.25), few);
        }
    }
}
