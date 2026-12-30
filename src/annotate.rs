//! Arrows, lines, frames, text, numbers and covers drawn into the edited picture. Positions are fractions of its width
//! and height and sizes are fractions of its longer side, so preview and export look the same.
use crate::editing::nearest;
use image::{Rgba, RgbaImage, imageops};
#[cfg(windows)]
use std::{ffi::c_void, ptr};

/// Colors end with how opaque the whole shape is.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Arrow {
        from: (f32, f32),
        to: (f32, f32),
        size: f32,
        color: [u8; 4],
    },
    /// `at` is the middle of the text.
    Text {
        at: (f32, f32),
        size: f32,
        color: [u8; 4],
        text: String,
        backing: Backing,
    },
    /// A line drawn by hand.
    Stroke {
        points: Vec<(f32, f32)>,
        width: f32,
        color: [u8; 4],
        nib: Nib,
    },
    /// A rectangle or an ellipse that fills it.
    Frame {
        from: (f32, f32),
        to: (f32, f32),
        width: f32,
        color: [u8; 4],
        round: bool,
    },
    /// A number in a filled circle. `size` is its diameter.
    Number {
        at: (f32, f32),
        size: f32,
        color: [u8; 4],
        value: u32,
    },
    /// Covers a rectangle.
    Mosaic {
        from: (f32, f32),
        to: (f32, f32),
        cover: Cover,
    },
    /// Covers what a round brush passed over.
    Smear {
        points: Vec<(f32, f32)>,
        width: f32,
        cover: Cover,
    },
}

/// What a line is drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Nib {
    Pen,
    /// Covers most of what is under it.
    Marker,
    /// Colors light paper and leaves dark lines readable.
    Highlighter,
    /// Leaves out grains, like on rough paper.
    Pencil,
}

impl Nib {
    /// How much of its color stays, for a line that is shown before it is rendered.
    pub fn strength(self) -> f32 {
        match self {
            Nib::Pen => 1.,
            Nib::Marker => MARKER,
            Nib::Highlighter => 0.5,
            Nib::Pencil => 0.6,
        }
    }

    /// How much of the chosen thickness the line has.
    pub fn share(self) -> f32 {
        match self {
            Nib::Pencil => 0.6,
            _ => 1.,
        }
    }
}

const MARKER: f32 = 0.62;
/// How much is left of a shape that the eraser is on.
const FADED: f32 = 0.35;

/// What keeps text readable over a busy photo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Backing {
    None,
    Fill,
    Outline,
}

/// How far a filled backing reaches beyond the text, for letters one unit high.
pub const PADDING: Point = (0.3, 0.06);

/// Black or white, whichever is readable on a color.
pub fn ink([red, green, blue]: [u8; 3]) -> [u8; 3] {
    let luma = f32::from(red) * 0.2126 + f32::from(green) * 0.7152 + f32::from(blue) * 0.0722;
    if luma > 160. {
        [0x1b, 0x1f, 0x27]
    } else {
        [255; 3]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    Tiles,
    Blur,
    Solid,
}

/// What hides the part under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cover {
    pub style: Style,
    /// The side of a tile, or how far the blur spreads.
    pub grain: f32,
    /// Of a solid cover.
    pub color: [u8; 3],
}

type Point = (f32, f32);

pub fn draw(image: &mut RgbaImage, shape: &Shape) -> Result<(), String> {
    let alpha = match shape {
        Shape::Arrow { color, .. }
        | Shape::Stroke { color, .. }
        | Shape::Frame { color, .. }
        | Shape::Number { color, .. }
        | Shape::Text { color, .. } => color[3],
        Shape::Mosaic { .. } | Shape::Smear { .. } => 255,
    };
    if alpha == 255 {
        return draw_solid(image, shape);
    }
    // Drawn as a whole and then faded, so that parts on top of each other do not show through.
    let (width, height) = (image.width() as f32, image.height() as f32);
    let (points, reach) = match shape {
        Shape::Arrow { from, to, size, .. } => (vec![*from, *to], size * 4.),
        Shape::Frame {
            from, to, width, ..
        } => (vec![*from, *to], *width),
        Shape::Stroke { points, width, .. } => (points.clone(), *width),
        Shape::Number { at, size, .. } => (vec![*at], *size),
        Shape::Text { at, size, text, .. } if !text.trim().is_empty() => {
            let (across, down) = text_extent(text);
            (vec![*at], (across.max(down) + 1.) * size)
        }
        _ => return Ok(()),
    };
    let points: Vec<Point> = points
        .iter()
        .map(|(x, y)| (x * width, y * height))
        .collect();
    let reach = reach * width.max(height) + 2.;
    let Some(area) = Area::of(image, around(&points, reach)) else {
        return Ok(());
    };
    let before = imageops::crop_imm(image, area.left, area.top, area.across, area.down).to_image();
    draw_solid(image, shape)?;
    let share = f32::from(alpha) / 255.;
    for (x, y, old) in before.enumerate_pixels() {
        let pixel = image.get_pixel_mut(area.left + x, area.top + y);
        if pixel != old {
            fade(pixel, old, share);
        }
    }
    Ok(())
}

/// Takes a changed pixel part of the way back to what it was.
fn fade(pixel: &mut Rgba<u8>, old: &Rgba<u8>, share: f32) {
    let (new, below) = (
        f32::from(pixel[3]) * share,
        f32::from(old[3]) * (1. - share),
    );
    let alpha = new + below;
    for channel in 0..3 {
        let mixed = f32::from(pixel[channel]) * new + f32::from(old[channel]) * below;
        pixel[channel] = nearest(mixed / alpha.max(0.001));
    }
    pixel[3] = nearest(alpha);
}

/// Draws a shape so faintly that it looks about to go.
pub fn draw_faded(image: &mut RgbaImage, shape: &Shape) -> Result<(), String> {
    let before = image.clone();
    draw(image, shape)?;
    for (pixel, old) in image.pixels_mut().zip(before.pixels()) {
        if pixel != old {
            fade(pixel, old, FADED);
        }
    }
    Ok(())
}

fn solid([red, green, blue, _]: &[u8; 4]) -> [u8; 3] {
    [*red, *green, *blue]
}

fn draw_solid(image: &mut RgbaImage, shape: &Shape) -> Result<(), String> {
    let (width, height) = (image.width() as f32, image.height() as f32);
    let longer = width.max(height);
    let place = |point: &Point| (point.0 * width, point.1 * height);
    match shape {
        Shape::Arrow {
            from,
            to,
            size,
            color,
        } => {
            let outline = arrow(place(from), place(to), size * longer);
            fill(image, &outline, 0., solid(color));
        }
        Shape::Text {
            at,
            size,
            color,
            text,
            backing,
        } => {
            if text.trim().is_empty() {
                return Ok(());
            }
            let letter = (size * longer).round().max(1.);
            let glyphs = Glyphs::render(text, letter as i32)?;
            let middle = place(at);
            match backing {
                Backing::None => glyphs.draw(image, middle, solid(color)),
                Backing::Fill => {
                    let (width, height) = text_extent(text);
                    let half = (
                        (width / 2. + PADDING.0) * letter,
                        (height / 2. + PADDING.1) * letter,
                    );
                    let corner = (letter * 0.25).min(half.1);
                    let (across, down) = (half.0 - corner, half.1 - corner);
                    let inner = [
                        (-across, -down),
                        (across, -down),
                        (across, down),
                        (-across, down),
                    ]
                    .map(|(x, y)| (middle.0 + x, middle.1 + y));
                    fill(image, &inner, corner, solid(color));
                    glyphs.draw(image, middle, ink(solid(color)));
                }
                Backing::Outline => {
                    let around = (letter * 0.05).ceil().max(1.) as usize;
                    glyphs
                        .widened(around)
                        .draw(image, middle, ink(solid(color)));
                    glyphs.draw(image, middle, solid(color));
                }
            }
        }
        Shape::Stroke {
            points,
            width: across,
            color,
            nib,
        } => {
            let path: Vec<Point> = points.iter().map(place).collect();
            let radius = across * nib.share() * longer / 2.;
            match nib {
                Nib::Pen | Nib::Marker => {
                    let strength = nib.strength();
                    paint_parts(image, &swept(&path, radius, *nib, 32), |pixel, coverage| {
                        blend(pixel, solid(color), coverage * strength);
                    });
                }
                Nib::Highlighter => paint(image, &path, radius, |pixel, coverage, _| {
                    mark(pixel, solid(color), coverage);
                }),
                Nib::Pencil => paint(image, &path, radius, |pixel, coverage, at| {
                    blend(pixel, solid(color), coverage * grain(at.0, at.1, longer));
                }),
            }
        }
        Shape::Frame {
            from,
            to,
            width: across,
            color,
            round,
        } => {
            let path = frame(place(from), place(to), *round);
            paint(image, &path, across * longer / 2., |pixel, coverage, _| {
                blend(pixel, solid(color), coverage);
            });
        }
        Shape::Number {
            at,
            size,
            color,
            value,
        } => {
            let middle = place(at);
            let diameter = size * longer;
            fill(
                image,
                &[middle, middle, middle],
                diameter / 2.,
                solid(color),
            );
            let text = value.to_string();
            // Longer numbers get smaller digits, to stay inside.
            let share = [0.62, 0.52, 0.4][(text.len() - 1).min(2)];
            let digits = Glyphs::render(&text, (diameter * share).round().max(1.) as i32)?;
            digits.draw(image, middle, ink(solid(color)));
        }
        Shape::Mosaic { from, to, cover } => {
            let ((ax, ay), (bx, by)) = (place(from), place(to));
            let bounds = ((ax.min(bx), ay.min(by)), (ax.max(bx), ay.max(by)));
            hide(image, bounds, *cover, None);
        }
        Shape::Smear {
            points,
            width: across,
            cover,
        } => {
            let path: Vec<Point> = points.iter().map(place).collect();
            let radius = across * longer / 2.;
            hide(image, around(&path, radius), *cover, Some((&path, radius)));
        }
    }
    Ok(())
}

/// The outline of an arrow whose shaft is `thickness` wide.
pub fn arrow(from: Point, to: Point, thickness: f32) -> Vec<Point> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy);
    if length < 0.001 {
        return Vec::new();
    }
    let (dx, dy) = (dx / length, dy / length);
    // A short arrow is all head, in proportion.
    let head = (thickness * 4.).min(length);
    let (wing, half) = (head * 0.5, (thickness / 2.).min(head / 8.));
    let neck = length - head * 0.85;
    [
        (0., -half),
        (neck, -half),
        (length - head, -wing),
        (length, 0.),
        (length - head, wing),
        (neck, half),
        (0., half),
    ]
    .map(|(along, across)| {
        (
            from.0 + dx * along - dy * across,
            from.1 + dy * along + dx * across,
        )
    })
    .into()
}

fn blend(pixel: &mut Rgba<u8>, color: [u8; 3], coverage: f32) {
    if coverage <= 0. {
        return;
    }
    let below = f32::from(pixel[3]) / 255. * (1. - coverage);
    let alpha = coverage + below;
    for (channel, value) in color.iter().enumerate() {
        let mixed = f32::from(*value) * coverage + f32::from(pixel[channel]) * below;
        pixel[channel] = nearest(mixed / alpha);
    }
    pixel[3] = nearest(alpha * 255.);
}

/// Colors a pixel like a highlighter: dark lines stay, and light paper takes the color.
fn mark(pixel: &mut Rgba<u8>, color: [u8; 3], coverage: f32) {
    let under = [0, 1, 2].map(|channel| {
        let (old, ink) = (f32::from(pixel[channel]), f32::from(color[channel]));
        nearest(old * ink / 255. * 0.8 + ink * 0.2)
    });
    blend(pixel, under, coverage * 0.85);
}

/// How much of a pencil line sticks to the paper at a pixel. The grains are parts of the longer
/// side, so that every size of the picture has the same.
fn grain(x: f32, y: f32, longer: f32) -> f32 {
    const GRAINS: f32 = 1200.;
    const AVERAGE: f32 = 0.66;
    let (x, y) = (x / longer * GRAINS, y / longer * GRAINS);
    let (column, row) = (x.floor(), y.floor());
    let ease = |part: f32| part * part * (3. - 2. * part);
    let (across, down) = (ease(x - column), ease(y - row));
    let value = |right: u32, below: u32| {
        let seed = (column as u32 + right).wrapping_mul(0x9e37_79b1)
            ^ (row as u32 + below).wrapping_mul(0x85eb_ca77);
        let mixed = (seed ^ (seed >> 15)).wrapping_mul(0x2c1b_3c6d);
        ((mixed ^ (mixed >> 13)) & 0xffff) as f32 / 65_535.
    };
    let between = |from: f32, to: f32, part: f32| from + (to - from) * part;
    let upper = between(value(0, 0), value(1, 0), across);
    let lower = between(value(0, 1), value(1, 1), across);
    let grain = (between(upper, lower, down) * 1.9 - 0.27).clamp(0.15, 1.);
    // In a small picture a pixel covers several grains, which even out.
    between(AVERAGE, grain, (longer / GRAINS).min(1.))
}

/// The outline of a rectangle, or of the ellipse that fills it, back to its start.
pub fn frame(from: Point, to: Point, round: bool) -> Vec<Point> {
    if !round {
        return vec![from, (to.0, from.1), to, (from.0, to.1), from];
    }
    const PARTS: usize = 96;
    let middle = ((from.0 + to.0) / 2., (from.1 + to.1) / 2.);
    let half = ((to.0 - from.0) / 2., (to.1 - from.1) / 2.);
    (0..=PARTS)
        .map(|part| {
            let angle = part as f32 / PARTS as f32 * std::f32::consts::TAU;
            let (sin, cos) = angle.sin_cos();
            (middle.0 + half.0 * cos, middle.1 + half.1 * sin)
        })
        .collect()
}

/// The area a pen or a marker passes over, as shapes without dents that overlap. The pen is round
/// and lighter where a line starts and ends. The marker has a flat, slanted tip, so its lines are
/// as wide as their direction makes them.
pub fn swept(path: &[Point], radius: f32, nib: Nib, sides: usize) -> Vec<Vec<Point>> {
    let radius = radius.max(0.5);
    let tip: Vec<Point> = if nib == Nib::Marker {
        let (long, flat) = (0.95, 0.3);
        let turned = |x: f32, y: f32| ((x - y) * 0.707, (x + y) * -0.707);
        vec![
            turned(-long, -flat),
            turned(long, -flat),
            turned(long, flat),
            turned(-long, flat),
        ]
    } else {
        (0..sides)
            .map(|side| {
                let (sin, cos) = (side as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
                (cos, sin)
            })
            .collect()
    };
    let path = if nib == Nib::Marker {
        path.iter().map(|point| (*point, radius)).collect()
    } else {
        tapered(path, radius)
    };
    let last = path.len().saturating_sub(1).max(1);
    (0..last.min(path.len()))
        .map(|index| {
            let (from, to) = (path[index], path[(index + 1).min(path.len() - 1)]);
            let corners = [from, to].into_iter().flat_map(|((x, y), radius)| {
                tip.iter()
                    .map(move |corner| (x + corner.0 * radius, y + corner.1 * radius))
            });
            hull(corners.collect())
        })
        .collect()
}

/// A path with how wide a pen is along it. Dots and short lines have no room to get thinner.
fn tapered(path: &[Point], radius: f32) -> Vec<(Point, f32)> {
    const STEPS: usize = 8;
    let length: f32 = segments(path)
        .map(|(from, to)| (to.0 - from.0).hypot(to.1 - from.1))
        .sum();
    let reach = (radius * 9.).min(length * 0.4);
    let end = 1. - 0.75 * (length / (radius * 9.)).min(1.);
    let wide = |along: f32| {
        let part = (along.min(length - along) / reach.max(1e-6)).clamp(0., 1.);
        radius * (end + (1. - end) * part * (2. - part))
    };
    let steps = (1..=STEPS).map(|step| reach * step as f32 / STEPS as f32);
    let mut stops: Vec<f32> = steps.clone().chain(steps.map(|at| length - at)).collect();
    stops.sort_by(f32::total_cmp);
    let mut stops = stops.into_iter().peekable();
    let mut along = 0.;
    let mut points: Vec<(Point, f32)> =
        path.first().map(|at| (*at, wide(0.))).into_iter().collect();
    for (from, to) in segments(path) {
        let across = (to.0 - from.0).hypot(to.1 - from.1);
        while let Some(stop) = stops.next_if(|stop| *stop < along + across) {
            let part = ((stop - along) / across).clamp(0., 1.);
            let place = (
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
            );
            points.push((place, wide(stop)));
        }
        along += across;
        points.push((to, wide(along)));
    }
    points
}

/// The smallest outline without dents around some points.
fn hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut outline: Vec<Point> = Vec::new();
    let mut side = |points: &mut dyn Iterator<Item = Point>| {
        let start = outline.len();
        for point in points {
            while let [.., a, b] = outline[start..]
                && (b.0 - a.0) * (point.1 - a.1) <= (b.1 - a.1) * (point.0 - a.0)
            {
                outline.pop();
            }
            outline.push(point);
        }
        outline.pop();
    };
    side(&mut points.iter().copied());
    side(&mut points.iter().rev().copied());
    outline
}

/// Changes each pixel that any of the shapes covers, once.
fn paint_parts(
    image: &mut RgbaImage,
    parts: &[Vec<Point>],
    change: impl Fn(&mut Rgba<u8>, f32) + Sync,
) {
    // Every row of pixels is looked at along this many lines.
    const LINES: usize = 8;
    let corners: Vec<Point> = parts.iter().flatten().copied().collect();
    if corners.is_empty() {
        return;
    }
    let Some(area) = Area::of(image, around(&corners, 1.)) else {
        return;
    };
    let rows: Vec<(f32, f32)> = parts
        .iter()
        .map(|part| {
            let rows = part.iter().map(|point| point.1);
            (
                rows.clone().fold(f32::MAX, f32::min),
                rows.fold(f32::MIN, f32::max),
            )
        })
        .collect();
    let (left, across) = (area.left as f32, area.across as usize);
    let paint = |first: usize, lines: &mut [u8], stride: usize| {
        let mut covered = vec![0_f32; across];
        let mut spans: Vec<(f32, f32)> = Vec::new();
        for (row, pixels) in lines.chunks_exact_mut(stride).enumerate() {
            covered.fill(0.);
            let (upper, lower) = ((first + row) as f32, (first + row) as f32 + 1.);
            let near: Vec<&Vec<Point>> = parts
                .iter()
                .zip(&rows)
                .filter(|(_, (from, to))| *from < lower && *to > upper)
                .map(|(part, _)| part)
                .collect();
            for line in 0..LINES {
                let y = upper + (line as f32 + 0.5) / LINES as f32;
                spans.clear();
                spans.extend(near.iter().filter_map(|part| crossed(part, y)));
                spans.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut done = 0.;
                for (from, to) in &spans {
                    let (from, to) = ((from - left).max(done), (to - left).min(across as f32));
                    if from >= to {
                        continue;
                    }
                    done = to;
                    let last = (to.ceil() as usize).min(across);
                    for (offset, share) in covered[from as usize..last].iter_mut().enumerate() {
                        let edge = (from as usize + offset) as f32;
                        *share += (to.min(edge + 1.) - from.max(edge)).max(0.) / LINES as f32;
                    }
                }
            }
            let pixels = pixels[area.left as usize * 4..].chunks_exact_mut(4);
            for (pixel, share) in pixels.zip(&covered).filter(|(_, share)| **share > 0.) {
                change(image::Pixel::from_slice_mut(pixel), share.min(1.));
            }
        }
    };
    let stride = image.width() as usize * 4;
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get());
    let each = (area.down as usize).div_ceil(threads);
    let (top, bottom) = (area.top as usize, (area.top + area.down) as usize);
    let lines = &mut image.as_mut()[top * stride..bottom * stride];
    std::thread::scope(|scope| {
        for (part, lines) in lines.chunks_mut(each * stride).enumerate() {
            let paint = &paint;
            scope.spawn(move || paint(top + part * each, lines, stride));
        }
    });
}

/// From where to where a row runs through an outline without dents.
fn crossed(outline: &[Point], y: f32) -> Option<(f32, f32)> {
    let mut span = (f32::MAX, f32::MIN);
    let mut previous = outline[outline.len() - 1];
    for &point in outline {
        let (from, to) = (previous, point);
        if (from.1 > y) != (to.1 > y) {
            let x = from.0 + (to.0 - from.0) * (y - from.1) / (to.1 - from.1);
            span = (span.0.min(x), span.1.max(x));
        }
        previous = point;
    }
    (span.0 < span.1).then_some(span)
}

/// Changes each pixel that a round brush of this radius touches, once.
fn paint(
    image: &mut RgbaImage,
    path: &[Point],
    radius: f32,
    change: impl Fn(&mut Rgba<u8>, f32, Point),
) {
    let Some(area) = Area::of(image, around(path, radius + 1.)) else {
        return;
    };
    let touched = area.touched(path, radius.max(0.5));
    for (index, coverage) in touched.iter().enumerate().filter(|(_, share)| **share > 0) {
        let (x, y) = (index as u32 % area.across, index as u32 / area.across);
        let pixel = image.get_pixel_mut(area.left + x, area.top + y);
        let at = ((area.left + x) as f32 + 0.5, (area.top + y) as f32 + 0.5);
        change(pixel, f32::from(*coverage) / 255., at);
    }
}

/// Whole pixels of a picture.
struct Area {
    left: u32,
    top: u32,
    across: u32,
    down: u32,
}

impl Area {
    fn of(image: &RgbaImage, (from, to): (Point, Point)) -> Option<Self> {
        let (width, height) = image.dimensions();
        let (left, top) = (from.0.max(0.) as u32, from.1.max(0.) as u32);
        let right = (to.0.ceil().max(0.) as u32).min(width);
        let bottom = (to.1.ceil().max(0.) as u32).min(height);
        (left < right && top < bottom).then(|| Self {
            left,
            top,
            across: right - left,
            down: bottom - top,
        })
    }

    /// How much of each pixel a round brush along a path covers.
    fn touched(&self, path: &[Point], radius: f32) -> Vec<u8> {
        let across = self.across as usize;
        let mut touched = vec![0_u8; across * self.down as usize];
        let segments: Vec<_> = segments(path).collect();
        // The pixels of a row whose middles are within some columns.
        let pixels = |(low, high): (f32, f32)| {
            let place = |value: f32| (value - self.left as f32 - 0.5).clamp(-1., across as f32);
            let low = place(low).ceil().max(0.) as usize;
            low..((place(high).floor() + 1.).max(0.) as usize).clamp(low, across.max(low))
        };
        let brush = |line: &mut [u8], y: f32| {
            for (start, end) in &segments {
                if (start.1.min(end.1) - y).max(y - start.1.max(end.1)) > radius + 0.5 {
                    continue;
                }
                let Some(reached) = across_row(*start, *end, radius + 0.5, y) else {
                    continue;
                };
                let reached = pixels(reached);
                // All but the edge is covered fully, which needs no distances.
                let full = across_row(*start, *end, radius - 0.5, y).map_or(0..0, pixels);
                let full = full.start.clamp(reached.start, reached.end)
                    ..full.end.clamp(reached.start, reached.end);
                line[full.clone()].fill(255);
                for x in (reached.start..full.start).chain(full.end.max(full.start)..reached.end) {
                    let middle = ((x + self.left as usize) as f32 + 0.5, y);
                    let coverage = radius + 0.5 - off_segment(*start, *end, middle);
                    line[x] = line[x].max((coverage.clamp(0., 1.) * 255.) as u8);
                }
            }
        };
        let threads = std::thread::available_parallelism().map_or(1, |count| count.get());
        let rows = (self.down as usize).div_ceil(threads);
        std::thread::scope(|scope| {
            for (part, lines) in touched.chunks_mut(rows * across).enumerate() {
                let brush = &brush;
                scope.spawn(move || {
                    for (row, line) in lines.chunks_exact_mut(across).enumerate() {
                        let y = self.top as usize + part * rows + row;
                        brush(line, y as f32 + 0.5);
                    }
                });
            }
        });
        touched
    }
}

/// Fills a polygon and what is up to `reach` around it, with edges smoothed over one pixel.
fn fill(image: &mut RgbaImage, outline: &[Point], reach: f32, color: [u8; 3]) {
    if outline.is_empty() {
        return;
    }
    let range = |values: &dyn Fn(&Point) -> f32, limit: u32| {
        let low = outline.iter().map(values).fold(f32::MAX, f32::min);
        let high = outline.iter().map(values).fold(f32::MIN, f32::max);
        let clamp = |value: f32| value.clamp(0., limit as f32) as u32;
        clamp(low - reach - 1.)..clamp(high + reach + 2.)
    };
    let columns = range(&|point| point.0, image.width());
    for y in range(&|point| point.1, image.height()) {
        for x in columns.clone() {
            let point = (x as f32 + 0.5, y as f32 + 0.5);
            let coverage = (0.5 + reach - distance(outline, point)).clamp(0., 1.);
            blend(image.get_pixel_mut(x, y), color, coverage);
        }
    }
}

/// How far a point is from the edge of a polygon, below zero inside.
pub fn distance(outline: &[Point], (x, y): Point) -> f32 {
    let mut nearest = f32::MAX;
    let mut inside = false;
    let mut previous = outline[outline.len() - 1];
    for &(bx, by) in outline {
        let (ax, ay) = previous;
        let (ex, ey) = (bx - ax, by - ay);
        let along = ((x - ax) * ex + (y - ay) * ey) / (ex * ex + ey * ey).max(1e-9);
        let along = along.clamp(0., 1.);
        let (dx, dy) = (x - ax - ex * along, y - ay - ey * along);
        nearest = nearest.min(dx * dx + dy * dy);
        if (ay > y) != (by > y) && x < ax + ex * (y - ay) / ey {
            inside = !inside;
        }
        previous = (bx, by);
    }
    let nearest = nearest.sqrt();
    if inside { -nearest } else { nearest }
}

/// The upper left and lower right corner of all that a round brush of this radius touches.
pub fn around(path: &[Point], radius: f32) -> (Point, Point) {
    let mut bounds = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    for (x, y) in path {
        bounds.0 = (bounds.0.0.min(x - radius), bounds.0.1.min(y - radius));
        bounds.1 = (bounds.1.0.max(x + radius), bounds.1.1.max(y + radius));
    }
    bounds
}

/// How far a point is from the line through a path.
pub fn off_path(path: &[Point], point: Point) -> f32 {
    segments(path)
        .map(|(from, to)| off_segment(from, to, point))
        .fold(f32::MAX, f32::min)
}

/// The lines of a path. A single point counts as one without length.
fn segments(path: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    let last = path.len().saturating_sub(1).max(1);
    path.iter()
        .take(last)
        .enumerate()
        .map(|(index, from)| (*from, *path.get(index + 1).unwrap_or(from)))
}

/// From where to where a row is within `radius` of a line.
fn across_row((ax, ay): Point, (bx, by): Point, radius: f32, y: f32) -> Option<(f32, f32)> {
    let mut span = (f32::MAX, f32::MIN);
    let mut include = |x: f32| span = (span.0.min(x), span.1.max(x));
    if radius < 0. {
        return None;
    }
    // The round ends, then the two straight sides between them.
    for (x, middle) in [(ax, ay), (bx, by)] {
        let square = radius * radius - (y - middle) * (y - middle);
        if square >= 0. {
            include(x - square.sqrt());
            include(x + square.sqrt());
        }
    }
    let (ex, ey) = (bx - ax, by - ay);
    let length = ex.hypot(ey);
    if ey != 0. {
        for side in [-radius, radius] {
            let along = (y - ay - ex / length * side) / ey;
            if (0. ..=1.).contains(&along) {
                include(ax - ey / length * side + ex * along);
            }
        }
    }
    (span.0 <= span.1).then_some(span)
}

fn off_segment((ax, ay): Point, (bx, by): Point, (x, y): Point) -> f32 {
    let (ex, ey) = (bx - ax, by - ay);
    let along = ((x - ax) * ex + (y - ay) * ey) / (ex * ex + ey * ey).max(1e-9);
    let along = along.clamp(0., 1.);
    (x - ax - ex * along).hypot(y - ay - ey * along)
}

/// Covers all of the bounds, or only what a brush of a radius passed over within them.
fn hide(
    image: &mut RgbaImage,
    (from, to): (Point, Point),
    cover: Cover,
    brush: Option<(&[Point], f32)>,
) {
    let (width, height) = (image.width() as f32, image.height() as f32);
    let from = (from.0.max(0.), from.1.max(0.));
    let to = (to.0.min(width), to.1.min(height));
    if from.0 >= to.0 || from.1 >= to.1 {
        return;
    }
    let Some(area) = Area::of(image, (from, to)) else {
        return;
    };
    let (left, top, across, down) = (area.left, area.top, area.across, area.down);
    let grain = cover.grain * width.max(height);
    let patch = match cover.style {
        Style::Solid => {
            let [red, green, blue] = cover.color;
            RgbaImage::from_pixel(across, down, Rgba([red, green, blue, 255]))
        }
        Style::Tiles => {
            let mut patch = imageops::crop_imm(image, left, top, across, down).to_image();
            pixelate(&mut patch, (to.0 - from.0, to.1 - from.1), grain);
            patch
        }
        Style::Blur => {
            let mut patch = imageops::crop_imm(image, left, top, across, down).to_image();
            blur(&mut patch, grain.round().max(1.) as usize);
            patch
        }
    };
    let Some((path, radius)) = brush else {
        imageops::replace(image, &patch, i64::from(left), i64::from(top));
        return;
    };
    let touched = area.touched(path, radius);
    for ((x, y, covered), coverage) in patch.enumerate_pixels().zip(&touched) {
        if *coverage > 0 {
            let pixel = image.get_pixel_mut(x + left, y + top);
            let share = f32::from(*coverage) / 255.;
            for channel in 0..4 {
                let (old, new) = (f32::from(pixel[channel]), f32::from(covered[channel]));
                pixel[channel] = nearest(old + (new - old) * share);
            }
        }
    }
}

/// Smooths by averaging three times within `radius`, which is close to a Gaussian blur.
pub(crate) fn blur(image: &mut RgbaImage, radius: usize) {
    let (width, height) = (image.width() as usize, image.height() as usize);
    // Transparent pixels must not add their color.
    for pixel in image.pixels_mut() {
        let alpha = u32::from(pixel[3]);
        for channel in 0..3 {
            pixel[channel] = (u32::from(pixel[channel]) * alpha / 255) as u8;
        }
    }
    let pixels: &mut [u8] = image;
    let mut smooth = |first: usize, step: usize, count: usize| {
        let mut line: Vec<[u32; 4]> = (0..count)
            .map(|index| {
                let at = (first + index * step) * 4;
                [0, 1, 2, 3].map(|channel| u32::from(pixels[at + channel]) << 8)
            })
            .collect();
        for _ in 0..3 {
            line = averaged(&line, radius);
        }
        for (index, value) in line.iter().enumerate() {
            let at = (first + index * step) * 4;
            for channel in 0..4 {
                pixels[at + channel] = ((value[channel] + 128) >> 8).min(255) as u8;
            }
        }
    };
    for row in 0..height {
        smooth(row * width, 1, width);
    }
    for column in 0..width {
        smooth(column, width, height);
    }
    for pixel in image.pixels_mut() {
        let alpha = u32::from(pixel[3]).max(1);
        for channel in 0..3 {
            pixel[channel] = (u32::from(pixel[channel]) * 255 / alpha).min(255) as u8;
        }
    }
}

/// Each value with those up to `radius` away, as far as there are any.
fn averaged(line: &[[u32; 4]], radius: usize) -> Vec<[u32; 4]> {
    let mut sum = [0_u64; 4];
    let (mut start, mut end) = (0, 0);
    (0..line.len())
        .map(|index| {
            while end < line.len() && end <= index + radius {
                (0..4).for_each(|channel| sum[channel] += u64::from(line[end][channel]));
                end += 1;
            }
            while start + radius < index {
                (0..4).for_each(|channel| sum[channel] -= u64::from(line[start][channel]));
                start += 1;
            }
            sum.map(|sum| (sum / (end - start) as u64) as u32)
        })
        .collect()
}

/// Averages tiles of about `tile` pixels that fill the picture exactly. `covered` is its size
/// before rounding to pixels.
fn pixelate(image: &mut RgbaImage, covered: Point, tile: f32) {
    let (width, height) = image.dimensions();
    let tile = tile.max(1.);
    // What does not fill a tile is spread over the others, as a narrow one would show detail.
    // Counted before rounding to pixels, so preview and export have the same tiles.
    let count = |covered: f32, pixels: u32| ((covered / tile + 0.01) as u32).min(pixels / 2).max(1);
    let (across, down) = (count(covered.0, width), count(covered.1, height));
    let part = |length: u32, index: u32, count: u32| {
        let edge = |index: u32| (u64::from(length) * u64::from(index) / u64::from(count)) as u32;
        edge(index)..edge(index + 1)
    };
    for row in 0..down {
        for column in 0..across {
            let columns = part(width, column, across);
            let rows = part(height, row, down);
            let mut sum = [0_u64; 4];
            for y in rows.clone() {
                for x in columns.clone() {
                    let pixel = image.get_pixel(x, y);
                    let alpha = u64::from(pixel[3]);
                    for channel in 0..3 {
                        sum[channel] += u64::from(pixel[channel]) * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            let count = (columns.len() * rows.len()) as u64;
            let color = |channel: usize| (sum[channel] / sum[3].max(1)) as u8;
            let average = Rgba([color(0), color(1), color(2), (sum[3] / count) as u8]);
            for y in rows {
                for x in columns.clone() {
                    image.put_pixel(x, y, average);
                }
            }
        }
    }
}

/// TEXTMETRICW. Only the height is of interest.
#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct TextMetrics {
    height: i32,
    ascent: i32,
    descent: i32,
    widths_and_spacing: [i32; 8],
    characters: [u16; 4],
    kind: [u8; 5],
}

#[cfg(windows)]
#[repr(C)]
struct BitmapInfo {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    compression: u32,
    image_size: u32,
    x_per_meter: i32,
    y_per_meter: i32,
    colors_used: u32,
    colors_important: u32,
    colors: [u32; 1],
}

#[cfg(windows)]
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(device: isize) -> isize;
    fn DeleteDC(device: isize) -> i32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike_out: u32,
        char_set: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> isize;
    fn CreateDIBSection(
        device: isize,
        info: *const BitmapInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: isize,
        offset: u32,
    ) -> isize;
    fn SelectObject(device: isize, object: isize) -> isize;
    fn DeleteObject(object: isize) -> i32;
    fn SetTextColor(device: isize, color: u32) -> u32;
    fn SetBkMode(device: isize, mode: i32) -> i32;
    fn SetTextAlign(device: isize, align: u32) -> u32;
    fn GetTextMetricsW(device: isize, metrics: *mut TextMetrics) -> i32;
    fn GetGlyphIndicesW(
        device: isize,
        text: *const u16,
        length: i32,
        glyphs: *mut u16,
        flags: u32,
    ) -> u32;
    fn GetTextExtentPoint32W(
        device: isize,
        text: *const u16,
        length: i32,
        size: *mut [i32; 2],
    ) -> i32;
    fn TextOutW(device: isize, x: i32, y: i32, text: *const u16, length: i32) -> i32;
    fn GdiFlush() -> i32;
}

/// The Semibold of Segoe UI, which has a name of its own here.
#[cfg(windows)]
const LATIN: &str = "Segoe UI Semibold";
#[cfg(windows)]
const CHINESE: &str = crate::fonts::CHINESE;
#[cfg(windows)]
const SEMIBOLD: i32 = 600;
#[cfg(windows)]
const DEFAULT_CHARSET: u32 = 1;
#[cfg(windows)]
const ANTIALIASED_QUALITY: u32 = 4;
#[cfg(windows)]
const TRANSPARENT: i32 = 1;
#[cfg(windows)]
const TA_BASELINE: u32 = 24;
#[cfg(windows)]
const GGI_MARK_NONEXISTING_GLYPHS: u32 = 1;
/// Marks a letter that the font does not have.
#[cfg(windows)]
const MISSING: u16 = 0xFFFF;
/// Wider text would run far outside any picture.
#[cfg(windows)]
const WIDEST: i32 = 32_767;

/// Deletes a GDI object or device context on every way out.
#[cfg(windows)]
struct Gdi(isize, unsafe extern "system" fn(isize) -> i32);

#[cfg(windows)]
impl Gdi {
    fn new(handle: isize, delete: unsafe extern "system" fn(isize) -> i32) -> Result<Self, String> {
        if handle == 0 {
            return Err(crate::lang::tr("無法繪製文字", "Unable to draw the text").into());
        }
        Ok(Self(handle, delete))
    }
}

#[cfg(windows)]
impl Drop for Gdi {
    fn drop(&mut self) {
        // SAFETY: made by the matching create call, and owned by this value only.
        unsafe { (self.1)(self.0) };
    }
}

/// The width and height of text for letters one unit high.
pub fn text_extent(text: &str) -> Point {
    // Windows cannot draw lines that are too wide, so long ones are measured with small letters.
    for measured in [64, 24, 8] {
        if let Ok(glyphs) = Glyphs::render(text, measured as i32) {
            let units = |pixels: usize| pixels as f32 / measured as f32;
            let side = measured / 4 * 2;
            return (
                units(glyphs.width.saturating_sub(side)),
                units(glyphs.height),
            );
        }
    }
    (1., 1.)
}

/// How much of each pixel text covers.
pub(crate) struct Glyphs {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) coverage: Vec<u8>,
    /// The colors of pixels that have their own, as those of emoji do on Linux. Empty without any.
    pub(crate) colors: Vec<Option<[u8; 3]>>,
}

impl Glyphs {
    fn draw(&self, image: &mut RgbaImage, middle: Point, color: [u8; 3]) {
        let left = (middle.0 - self.width as f32 / 2.).round() as i32;
        let top = (middle.1 - self.height as f32 / 2.).round() as i32;
        for (index, coverage) in self.coverage.iter().enumerate() {
            let (column, row) = (index % self.width, index / self.width);
            let (x, y) = (left + column as i32, top + row as i32);
            if x >= 0 && y >= 0 && (x as u32) < image.width() && (y as u32) < image.height() {
                let pixel = image.get_pixel_mut(x as u32, y as u32);
                let color = self.colors.get(index).copied().flatten().unwrap_or(color);
                blend(pixel, color, f32::from(*coverage) / 255.);
            }
        }
    }

    /// Adds to what covers a pixel, if there is one.
    #[cfg(target_os = "linux")]
    pub(crate) fn cover(&mut self, (x, y): (i32, i32), coverage: u8, color: Option<[u8; 3]>) {
        let inside = |at: i32, length| usize::try_from(at).ok().filter(|at| *at < length);
        let (Some(x), Some(y)) = (inside(x, self.width), inside(y, self.height)) else {
            return;
        };
        let index = y * self.width + x;
        let covered = &mut self.coverage[index];
        *covered = (*covered).max(coverage);
        if color.is_some() && coverage > 0 {
            self.colors.resize(self.width * self.height, None);
            self.colors[index] = color;
        }
    }

    /// The same letters, thicker by about `by` pixels on every side.
    fn widened(&self, by: usize) -> Self {
        let margin = by * 3;
        let (width, height) = (self.width + margin * 2, self.height + margin * 2);
        let mut wide = RgbaImage::from_pixel(width as u32, height as u32, Rgba([0, 0, 0, 255]));
        for (index, coverage) in self.coverage.iter().enumerate() {
            let (x, y) = (index % self.width + margin, index / self.width + margin);
            wide.get_pixel_mut(x as u32, y as u32)[0] = *coverage;
        }
        blur(&mut wide, by);
        let coverage = wide.pixels();
        Self {
            width,
            height,
            // A little of the blur is enough to count as covered.
            coverage: coverage
                .map(|p| u32::from(p[0]).saturating_mul(6).min(255) as u8)
                .collect(),
            colors: Vec::new(),
        }
    }

    #[cfg(target_os = "linux")]
    fn render(text: &str, pixels: i32) -> Result<Self, String> {
        crate::linux::text::render(text, pixels)
    }

    /// Windows draws it, because it finds a font for every script the text may use.
    #[cfg(windows)]
    fn render(text: &str, pixels: i32) -> Result<Self, String> {
        // SAFETY: the pointers outlive the calls. Dropping in reverse order deletes the device
        // before the objects selected into it.
        unsafe {
            let fonts = [font(LATIN, pixels)?, font(CHINESE, pixels)?];
            let measuring = Gdi::new(CreateCompatibleDC(0), DeleteDC)?;
            let lines: Vec<Line> = text
                .replace("\r\n", "\n")
                .split(['\n', '\r'])
                .map(|line| Line::measure(measuring.0, &fonts, line))
                .collect();
            drop(measuring);
            // Slanted ends of letters may reach past the measured width.
            let side = pixels / 4;
            let widest = lines.iter().map(Line::width).max().unwrap_or(0);
            let width = widest.max(1).saturating_add(side * 2);
            let height: i32 = lines.iter().map(|line| line.height).sum();
            if height <= 0 || width > WIDEST || height > WIDEST {
                return Err(crate::lang::tr("文字太長", "The text is too long").into());
            }
            let info = BitmapInfo {
                size: 40,
                width,
                height: -height,
                planes: 1,
                bits: 32,
                compression: 0,
                image_size: 0,
                x_per_meter: 0,
                y_per_meter: 0,
                colors_used: 0,
                colors_important: 0,
                colors: [0],
            };
            let mut bits = ptr::null_mut();
            let bitmap = Gdi::new(CreateDIBSection(0, &info, 0, &mut bits, 0, 0), DeleteObject)?;
            let device = Gdi::new(CreateCompatibleDC(0), DeleteDC)?;
            SelectObject(device.0, bitmap.0);
            SetBkMode(device.0, TRANSPARENT);
            SetTextColor(device.0, 0x00FF_FFFF);
            SetTextAlign(device.0, TA_BASELINE);
            let mut top = 0;
            for line in &lines {
                let mut x = side;
                for run in &line.runs {
                    SelectObject(device.0, fonts[run.font].0);
                    let length = run.text.len() as i32;
                    TextOutW(device.0, x, top + line.baseline, run.text.as_ptr(), length);
                    x += run.width;
                }
                top += line.height;
            }
            GdiFlush();
            let (width, height) = (width as usize, height as usize);
            // White on black, so any channel is the coverage.
            let drawn = std::slice::from_raw_parts(bits.cast::<[u8; 4]>(), width * height);
            Ok(Self {
                width,
                height,
                coverage: drawn.iter().map(|pixel| pixel[1]).collect(),
                colors: Vec::new(),
            })
        }
    }
}

#[cfg(windows)]
fn font(face: &str, pixels: i32) -> Result<Gdi, String> {
    let face: Vec<u16> = face.encode_utf16().chain([0]).collect();
    // SAFETY: the name ends with a zero and outlives the call.
    let font = unsafe {
        CreateFontW(
            -pixels,
            0,
            0,
            0,
            SEMIBOLD,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            0,
            0,
            ANTIALIASED_QUALITY,
            0,
            face.as_ptr(),
        )
    };
    Gdi::new(font, DeleteObject)
}

/// Neighboring letters in the same font.
#[cfg(windows)]
struct Run {
    font: usize,
    text: Vec<u16>,
    width: i32,
}

#[cfg(windows)]
struct Line {
    runs: Vec<Run>,
    height: i32,
    baseline: i32,
}

#[cfg(windows)]
impl Line {
    /// The first font draws what it has and the second one the rest, as while typing. Every line
    /// is as high as the first font, whichever draws it, also as while typing.
    ///
    /// # Safety
    /// The device and the fonts must be valid.
    unsafe fn measure(device: isize, fonts: &[Gdi; 2], line: &str) -> Self {
        let text: Vec<u16> = line.encode_utf16().collect();
        // SAFETY: the caller's promise.
        let (mut ascent, mut descent) = unsafe { select(device, &fonts[0]) };
        let height = ascent + descent;
        let mut glyphs = vec![MISSING; text.len()];
        if !text.is_empty() {
            // SAFETY: the caller's promise, and there is a place for the glyph of every unit.
            unsafe {
                GetGlyphIndicesW(
                    device,
                    text.as_ptr(),
                    text.len() as i32,
                    glyphs.as_mut_ptr(),
                    GGI_MARK_NONEXISTING_GLYPHS,
                );
            }
        }
        // Windows puts what is written from right to left in order, but only within one run.
        if glyphs.contains(&MISSING) && text.iter().any(|&unit| from_the_right(unit)) {
            glyphs.fill(MISSING);
        }
        let mut runs: Vec<Run> = Vec::new();
        for (&unit, &glyph) in text.iter().zip(&glyphs) {
            // What changes the letter before it stays with it.
            let joined =
                matches!(unit, 0x0300..=0x036F | 0x200D | 0x20D0..=0x20FF | 0xFE00..=0xFE0F);
            let font = match runs.last() {
                Some(run) if joined => run.font,
                _ => usize::from(glyph == MISSING),
            };
            match runs.last_mut() {
                Some(run) if run.font == font => run.text.push(unit),
                _ => runs.push(Run {
                    font,
                    text: vec![unit],
                    width: 0,
                }),
            }
        }
        // Spaces at the end have a width, but do not move the letters.
        let blank = |run: &Run| {
            char::decode_utf16(run.text.iter().copied())
                .all(|letter| letter.is_ok_and(char::is_whitespace))
        };
        let lettered = runs.iter().rposition(|run| !blank(run));
        if lettered.is_some() {
            (ascent, descent) = (0, 0);
        }
        for (index, run) in runs.iter_mut().enumerate() {
            let mut size = [0; 2];
            // SAFETY: the caller's promise, and the text outlives the call.
            let room = unsafe {
                let room = select(device, &fonts[run.font]);
                let length = run.text.len() as i32;
                GetTextExtentPoint32W(device, run.text.as_ptr(), length, &mut size);
                room
            };
            run.width = size[0];
            if lettered.is_some_and(|last| index <= last) {
                (ascent, descent) = (ascent.max(room.0), descent.max(room.1));
            }
        }
        Self {
            runs,
            height,
            baseline: ascent + (height - ascent - descent) / 2,
        }
    }

    fn width(&self) -> i32 {
        self.runs
            .iter()
            .fold(0, |sum, run| sum.saturating_add(run.width))
    }
}

/// Selects a font and returns how far it reaches above and below the baseline.
///
/// # Safety
/// The device and the font must be valid.
#[cfg(windows)]
unsafe fn select(device: isize, font: &Gdi) -> (i32, i32) {
    let mut metrics = TextMetrics::default();
    // SAFETY: the caller's promise.
    unsafe {
        SelectObject(device, font.0);
        GetTextMetricsW(device, &mut metrics);
    }
    (metrics.ascent, metrics.descent)
}

/// Hebrew, Arabic and what is written like them.
#[cfg(windows)]
fn from_the_right(unit: u16) -> bool {
    matches!(unit, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFC)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
    const RED: [u8; 4] = [230, 30, 30, 255];

    fn tiles(grain: f32) -> Cover {
        Cover {
            style: Style::Tiles,
            grain,
            color: solid(&RED),
        }
    }

    #[test]
    fn a_brush_covers_exactly_what_is_within_its_reach() {
        let area = Area {
            left: 3,
            top: 5,
            across: 90,
            down: 70,
        };
        let paths: [&[Point]; 6] = [
            &[(40., 40.)],
            &[(20., 30.), (70., 30.)],
            &[(20., 20.), (20., 60.), (20., 60.)],
            &[(10., 10.), (80., 65.), (50., 12.)],
            &[(-30., 40.), (130., 44.)],
            &[(30.2, 30.7), (30.3, 30.9), (33.1, 29.4)],
        ];
        for path in paths {
            for radius in [0.5, 1.3, 7.8, 30.] {
                let touched = area.touched(path, radius);
                for (index, value) in touched.iter().enumerate() {
                    let middle = ((index % 90) as f32 + 3.5, (index / 90) as f32 + 5.5);
                    let coverage = (radius + 0.5 - off_path(path, middle)).clamp(0., 1.);
                    let wanted = (coverage * 255.) as u8;
                    assert!(value.abs_diff(wanted) < 2, "{path:?} {radius} {middle:?}");
                }
            }
        }
    }

    #[test]
    fn the_tile_size_is_the_chosen_one() {
        let runs = |grain| {
            let mut image = RgbaImage::from_fn(1000, 500, |x, _| Rgba([(x / 4) as u8, 0, 0, 255]));
            let shape = Shape::Mosaic {
                from: (0., 0.),
                to: (1., 1.),
                cover: tiles(grain),
            };
            draw(&mut image, &shape).unwrap();
            let mut row: Vec<_> = (0..1000).map(|x| image.get_pixel(x, 9)[0]).collect();
            row.dedup();
            row.len()
        };
        assert_eq!((runs(0.02), runs(0.1), runs(0.5)), (50, 10, 2));
    }

    #[test]
    fn a_blur_spreads_evenly_and_keeps_transparency_colorless() {
        let mut image = RgbaImage::from_fn(300, 100, |x, _| {
            let value = if x / 5 % 2 == 0 { 0 } else { 255 };
            Rgba([value, value, value, 255])
        });
        let shape = Shape::Mosaic {
            from: (0.2, 0.),
            to: (0.8, 1.),
            cover: Cover {
                style: Style::Blur,
                ..tiles(0.05)
            },
        };
        draw(&mut image, &shape).unwrap();
        assert!((100..200).all(|x| (115..=140).contains(&image.get_pixel(x, 50)[0])));
        assert_eq!(image.get_pixel(57, 50)[0], 255);
        let mut half = RgbaImage::from_fn(40, 1, |x, _| {
            Rgba(if x < 20 {
                [0, 0, 0, 0]
            } else {
                [200, 100, 50, 255]
            })
        });
        blur(&mut half, 4);
        let edge = half.get_pixel(19, 0);
        assert!(edge[3] < 200 && edge[0].abs_diff(200) < 6, "{edge:?}");
    }

    #[test]
    fn a_brush_covers_its_path_only() {
        let mut image = RgbaImage::from_pixel(400, 200, WHITE);
        let mut shape = Shape::Smear {
            points: vec![(0.25, 0.5), (0.5, 0.5), (0.5, 0.9)],
            width: 0.05,
            cover: Cover {
                style: Style::Solid,
                ..tiles(0.05)
            },
        };
        draw(&mut image, &shape).unwrap();
        for (x, y) in [(100, 100), (150, 108), (200, 170), (92, 100)] {
            assert_eq!(image.get_pixel(x, y).0, [230, 30, 30, 255], "{x} {y}");
        }
        for (x, y) in [(150, 112), (150, 150), (88, 100), (212, 130)] {
            assert_eq!(*image.get_pixel(x, y), WHITE, "{x} {y}");
        }
        // One dab, and one outside the picture.
        if let Shape::Smear { points, .. } = &mut shape {
            *points = vec![(0.9, 0.2)];
        }
        draw(&mut image, &shape).unwrap();
        assert_eq!(image.get_pixel(360, 40).0, [230, 30, 30, 255]);
        if let Shape::Smear { points, .. } = &mut shape {
            *points = vec![(1.4, 0.2)];
        }
        draw(&mut image, &shape).unwrap();
    }

    #[test]
    fn a_highlighter_keeps_what_it_marks_readable() {
        let mut image = RgbaImage::from_fn(300, 100, |x, _| {
            let value = if x < 150 { 255 } else { 0 };
            Rgba([value, value, value, 255])
        });
        let line = |nib, width| Shape::Stroke {
            points: vec![(0.1, 0.5), (0.9, 0.5), (0.1, 0.5)],
            width,
            color: [255, 194, 26, 255],
            nib,
        };
        draw(&mut image, &line(Nib::Highlighter, 0.2)).unwrap();
        let (paper, print) = (image.get_pixel(80, 50), image.get_pixel(220, 50));
        assert!(paper[0] > 240 && paper[2] < 100, "{paper:?}");
        assert!(print.0[..3].iter().all(|value| *value < 60), "{print:?}");
        assert_eq!(*image.get_pixel(80, 90), WHITE);
        draw(&mut image, &line(Nib::Pen, 0.02)).unwrap();
        assert_eq!(image.get_pixel(220, 50).0, [255, 194, 26, 255]);
    }

    #[test]
    fn a_marker_covers_evenly_and_a_pencil_leaves_grains_of_the_same_size() {
        let line = |nib, side: u32| {
            let mut image = RgbaImage::from_pixel(side, side / 4, WHITE);
            let shape = Shape::Stroke {
                points: vec![(0.1, 0.5), (0.9, 0.5), (0.1, 0.5)],
                width: 0.05,
                color: [0, 0, 0, 255],
                nib,
            };
            draw(&mut image, &shape).unwrap();
            image
        };
        let marker = line(Nib::Marker, 900);
        assert_eq!(marker.get_pixel(300, 112).0, [97, 97, 97, 255]);
        assert_eq!(marker.get_pixel(300, 112), marker.get_pixel(600, 115));
        let (small, large) = (line(Nib::Pencil, 1200), line(Nib::Pencil, 3600));
        let shades: Vec<_> = (200..700).map(|x| small.get_pixel(x, 150)[0]).collect();
        assert!(shades.iter().any(|shade| *shade < 60) && shades.iter().any(|shade| *shade > 120));
        // The export is larger than the preview, but looks the same.
        let part = imageops::resize(&large, 1200, 300, imageops::FilterType::Triangle);
        let off: u32 = (200..700)
            .map(|x| u32::from(part.get_pixel(x, 150)[0].abs_diff(small.get_pixel(x, 150)[0])))
            .sum();
        assert!(off / 500 < 25, "{off}");
    }

    #[test]
    fn a_pen_gets_thinner_at_its_ends_and_a_marker_follows_its_direction() {
        let line = |nib, points: Vec<Point>| {
            let mut image = RgbaImage::from_pixel(400, 400, WHITE);
            let shape = Shape::Stroke {
                points,
                width: 0.05,
                color: RED,
                nib,
            };
            draw(&mut image, &shape).unwrap();
            image
        };
        let down =
            |image: &RgbaImage, x| (0..400).filter(|y| image.get_pixel(x, *y)[1] < 200).count();
        let pen = line(Nib::Pen, vec![(0.1, 0.5), (0.9, 0.5)]);
        assert!((19..=21).contains(&down(&pen, 200)), "{}", down(&pen, 200));
        assert!((3..=9).contains(&down(&pen, 42)), "{}", down(&pen, 42));
        assert!(down(&pen, 42).abs_diff(down(&pen, 358)) <= 1);
        // A dot is as large as the pen.
        let dot = line(Nib::Pen, vec![(0.5, 0.5)]);
        assert!((19..=21).contains(&down(&dot, 200)));
        // Along the slant of its tip a marker is thin, and across it is wide.
        let across = |image: &RgbaImage| colored(image).len();
        let rising = across(&line(Nib::Marker, vec![(0.3, 0.7), (0.7, 0.3)]));
        let falling = across(&line(Nib::Marker, vec![(0.3, 0.3), (0.7, 0.7)]));
        assert!(falling > rising * 2, "{falling} {rising}");
        let dab = colored(&line(Nib::Marker, vec![(0.5, 0.5)]));
        let far = |(x, y): &(u32, u32)| (*x as f32 - 199.5).hypot(*y as f32 - 199.5);
        assert!(!dab.is_empty() && dab.iter().all(|pixel| far(pixel) < 11.5));
    }

    #[test]
    fn frames_are_hollow() {
        for round in [false, true] {
            let mut image = RgbaImage::from_pixel(200, 200, WHITE);
            let shape = Shape::Frame {
                from: (0.8, 0.8),
                to: (0.2, 0.2),
                width: 0.04,
                color: RED,
                round,
            };
            draw(&mut image, &shape).unwrap();
            assert_eq!(*image.get_pixel(100, 100), WHITE);
            for (x, y) in [(40, 100), (100, 40), (160, 100), (100, 160)] {
                assert_eq!(image.get_pixel(x, y).0, [230, 30, 30, 255], "{x} {y}");
            }
            assert_eq!(*image.get_pixel(41, 41) == WHITE, round);
        }
    }

    #[test]
    fn numbers_and_backings_stand_out() {
        let mut image = RgbaImage::from_pixel(400, 400, WHITE);
        for (x, value) in [(0.2, 7), (0.5, 42), (0.8, 128)] {
            let shape = Shape::Number {
                at: (x, 0.2),
                size: 0.2,
                color: RED,
                value,
            };
            draw(&mut image, &shape).unwrap();
            let x = (x * 400.) as u32;
            assert_eq!(image.get_pixel(x - 37, 80).0, [230, 30, 30, 255]);
            let inside = (x - 28..x + 28).flat_map(|x| (55..105).map(move |y| (x, y)));
            let white = inside
                .filter(|(x, y)| *image.get_pixel(*x, *y) == WHITE)
                .count();
            assert!(white > 60, "{value}: {white}");
        }
        let text = |y, backing| Shape::Text {
            at: (0.5, y),
            size: 0.1,
            color: RED,
            text: "微光".into(),
            backing,
        };
        draw(&mut image, &text(0.5, Backing::Fill)).unwrap();
        assert_eq!(image.get_pixel(152, 200).0, [230, 30, 30, 255]);
        let mut dark = RgbaImage::from_pixel(400, 400, Rgba([0, 0, 0, 255]));
        draw(&mut dark, &text(0.5, Backing::Outline)).unwrap();
        let count = |color: Rgba<u8>| dark.pixels().filter(|pixel| **pixel == color).count();
        assert!(count(WHITE) > 200 && count(Rgba([230, 30, 30, 255])) > 200);
    }

    #[test]
    fn text_keeps_its_lines() {
        let (one, two) = (text_extent("微光"), text_extent("微光\nGlint 1"));
        // Every line is equally high, whichever font draws it.
        assert_eq!(text_extent("Glint 1").1, one.1);
        for lines in [
            "微光\nGlint 1",
            "微光\n微光",
            "Glint 1\n",
            "\n",
            "微\r光",
            "微\r\n光",
        ] {
            let height = text_extent(lines).1;
            // On Linux a line does not end on a whole pixel, only the text does.
            let off = if cfg!(windows) { 0. } else { 1. / 64. };
            assert!((height - one.1 * 2.).abs() <= off, "{lines:?} {height}");
        }
        assert!(two.0 > one.0 && two.0 < text_extent("微光Glint 1").0);
        let long = "微光".repeat(600);
        assert!(
            (text_extent(&long).0 / 1200. - 1.).abs() < 0.1,
            "{:?}",
            text_extent(&long)
        );
        let mut image = RgbaImage::from_pixel(9, 9, WHITE);
        for alpha in [255, 100] {
            let empty = Shape::Text {
                at: (0.5, 0.5),
                size: 0.5,
                color: [230, 30, 30, alpha],
                text: String::new(),
                backing: Backing::None,
            };
            draw(&mut image, &empty).unwrap();
        }
        assert!(colored(&image).is_empty());
    }

    #[test]
    fn each_script_keeps_its_font_beside_the_other() {
        let (latin, chinese) = (text_extent("Glint 1"), text_extent("微光，"));
        // Segoe UI Semibold is this wide. Microsoft JhengHei UI would be wider by a tenth. On Linux
        // it is Inter, and Noto Sans CJK TC would be 3.21 wide.
        let (width, off) = if cfg!(windows) {
            (2.84, 0.08)
        } else {
            (3.14, 0.03)
        };
        assert!((latin.0 - width).abs() < off, "{latin:?}");
        for mixed in ["微光，Glint 1", "Glint 1微光，"] {
            let mixed = text_extent(mixed);
            assert!((mixed.0 - latin.0 - chinese.0).abs() < 0.01, "{mixed:?}");
        }
        // Half of a letter alone has no meaning, and a mark belongs to the letter before it.
        assert!(text_extent("𠮷e\u{301}").0 > text_extent("e").0);
        // Spaces at the end leave the letters where they are.
        let ink = |text: &str| Glyphs::render(text, 40).unwrap();
        let top = |text| {
            let glyphs = ink(text);
            let first = glyphs.coverage.iter().position(|&part| part > 128);
            first.unwrap() / glyphs.width
        };
        assert_eq!(top("微光 "), top("微光"));
        // Words around a sign that only the other font has are not swapped: gimel is the last
        // letter, so it is on the left, where bet would be if each word was drawn alone.
        let left = |glyphs: &Glyphs| {
            let column = |x: usize| (0..glyphs.height).map(move |y| y * glyphs.width + x);
            let first = (0..glyphs.width).find(|&x| column(x).any(|i| glyphs.coverage[i] > 128));
            let first = first.unwrap();
            (first..glyphs.width)
                .take_while(|&x| column(x).any(|i| glyphs.coverage[i] > 128))
                .count()
        };
        // Linux also puts the sign after a lone gimel on its left.
        let gimel = if cfg!(windows) { "ג，" } else { "ג" };
        assert_eq!(left(&ink("אב，ג")), left(&ink(gimel)));
        assert_ne!(left(&ink("אב，ג")), left(&ink("ב")));
    }

    fn colored(image: &RgbaImage) -> Vec<(u32, u32)> {
        let changed = image.enumerate_pixels().filter(|(_, _, p)| **p != WHITE);
        changed.map(|(x, y, _)| (x, y)).collect()
    }

    #[test]
    fn an_arrow_runs_from_start_to_tip_and_widens_at_its_head() {
        let mut image = RgbaImage::from_pixel(200, 100, WHITE);
        let shape = Shape::Arrow {
            from: (0.1, 0.5),
            to: (0.9, 0.5),
            size: 0.02,
            color: RED,
        };
        draw(&mut image, &shape).unwrap();
        assert_eq!(image.get_pixel(40, 50).0, [230, 30, 30, 255]);
        let thickness = |x| {
            (0..100)
                .filter(|y| *image.get_pixel(x, *y) != WHITE)
                .count()
        };
        assert!(thickness(60) <= 6 && thickness(166) >= 10);
        let changed = colored(&image);
        assert!(changed.iter().all(|(x, _)| (18..=181).contains(x)));
        // Nothing to point at, and points outside, must not panic.
        assert!(arrow((5., 5.), (5., 5.), 3.).is_empty());
        let outside = Shape::Arrow {
            from: (-3., -2.),
            to: (4., 5.),
            size: 0.1,
            color: RED,
        };
        draw(&mut image, &outside).unwrap();
    }

    #[test]
    fn text_is_centered_in_any_script_and_clipped() {
        let mut image = RgbaImage::from_pixel(400, 200, WHITE);
        let mut text = Shape::Text {
            at: (0.5, 0.5),
            size: 0.1,
            color: RED,
            text: "微光 Glint &1".into(),
            backing: Backing::None,
        };
        draw(&mut image, &text).unwrap();
        let changed = colored(&image);
        let (left, right) = (
            changed.iter().map(|p| p.0).min().unwrap(),
            changed.iter().map(|p| p.0).max().unwrap(),
        );
        assert!(right - left > 120, "{left} {right}");
        assert!((left + right).abs_diff(400) < 24, "{left} {right}");
        if let Shape::Text { at, .. } = &mut text {
            *at = (1., 0.);
        }
        draw(&mut image, &text).unwrap();
    }

    #[test]
    fn mosaic_flattens_whole_tiles_and_leaves_the_rest() {
        let source = RgbaImage::from_fn(480, 240, |x, y| {
            Rgba([(x * 7 % 256) as u8, (y * 5 % 256) as u8, 90, 255])
        });
        let mut image = source.clone();
        // Dragged from the lower right to the upper left.
        let shape = Shape::Mosaic {
            from: (0.5, 0.5),
            to: (0.26, 0.26),
            cover: tiles(0.04),
        };
        draw(&mut image, &shape).unwrap();
        assert_eq!(image.get_pixel(124, 62), image.get_pixel(142, 80));
        assert_ne!(image.get_pixel(125, 63), source.get_pixel(125, 63));
        assert_eq!(image.get_pixel(123, 100), source.get_pixel(123, 100));
        assert_eq!(image.get_pixel(240, 100), source.get_pixel(240, 100));
    }

    #[test]
    fn larger_tiles_hide_text_that_fills_a_close_crop() {
        // Stripes as wide as the strokes of a letter as tall as the picture.
        let mut image = RgbaImage::from_fn(1200, 400, |x, _| {
            let value = if x / 30 % 2 == 0 { 0 } else { 255 };
            Rgba([value, value, value, 255])
        });
        let shape = Shape::Mosaic {
            from: (0., 0.),
            to: (1., 1.),
            cover: tiles(0.11),
        };
        draw(&mut image, &shape).unwrap();
        let mut row: Vec<u8> = (0..1200).map(|x| image.get_pixel(x, 200)[0]).collect();
        assert!(row.iter().all(|value| (90..=165).contains(value)));
        row.dedup();
        assert!(row.len() <= 9, "{}", row.len());
        // The small preview shows the tiles that the export gets.
        let seen = |width, height| {
            let mut image = RgbaImage::from_fn(width, height, |x, y| {
                Rgba([(x * 255 / width) as u8, (y * 255 / height) as u8, 0, 255])
            });
            let shape = Shape::Mosaic {
                from: (0.2, 0.5),
                to: (0.8, 0.556),
                cover: tiles(0.02),
            };
            draw(&mut image, &shape).unwrap();
            let mut row: Vec<_> = (width / 5..width * 4 / 5)
                .map(|x| *image.get_pixel(x, height * 53 / 100))
                .collect();
            row.dedup();
            row.len()
        };
        assert_eq!(seen(1400, 1050), seen(4000, 3000));
        // Outside the picture there is nothing to cover.
        let outside = Shape::Mosaic {
            from: (1.2, 0.),
            to: (1.5, 1.),
            cover: tiles(0.02),
        };
        draw(&mut image, &outside).unwrap();
    }

    #[test]
    fn a_faded_shape_shows_through_evenly() {
        let text = |alpha| Shape::Text {
            at: (0.5, 0.5),
            size: 0.2,
            color: [230, 30, 30, alpha],
            text: "字".into(),
            backing: Backing::Fill,
        };
        let line = |alpha| Shape::Stroke {
            points: vec![(0.1, 0.5), (0.9, 0.5), (0.1, 0.52)],
            width: 0.1,
            color: [230, 30, 30, alpha],
            nib: Nib::Marker,
        };
        for shape in [&text as &dyn Fn(u8) -> Shape, &line] {
            let paper = Rgba([40, 200, 120, 255]);
            let mut full = RgbaImage::from_pixel(400, 300, paper);
            let mut half = full.clone();
            draw(&mut full, &shape(255)).unwrap();
            draw(&mut half, &shape(128)).unwrap();
            for (full, half) in full.pixels().zip(half.pixels()) {
                for channel in 0..4 {
                    let share = 128. / 255.;
                    let middle =
                        f32::from(full[channel]) * share + f32::from(paper[channel]) * (1. - share);
                    assert!((middle - f32::from(half[channel])).abs() <= 1.);
                }
            }
        }
        let mut clear = RgbaImage::from_pixel(100, 100, Rgba([0, 0, 0, 0]));
        draw(&mut clear, &line(128)).unwrap();
        let pixel = clear.get_pixel(50, 50);
        assert_eq!((pixel[0], pixel[1]), (230, 30));
        assert!((75..=83).contains(&pixel[3]), "{pixel:?}");
    }

    #[test]
    fn drawing_on_transparency_keeps_the_color() {
        let mut pixel = Rgba([0, 0, 0, 0]);
        blend(&mut pixel, solid(&RED), 0.5);
        assert_eq!(pixel.0, [230, 30, 30, 128]);
        blend(&mut pixel, solid(&RED), 0.);
        assert_eq!(pixel.0, [230, 30, 30, 128]);
    }
}
