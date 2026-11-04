//! Pixel operations are used only after entering the editor. History stores commands,
//! not full-resolution image copies. Preview and export use the same operations.
use ab_glyph::{Font, FontArc, ScaleFont, point};
use image::{Rgba, RgbaImage};
use std::{
    io::{Cursor, Write},
    path::Path,
    sync::OnceLock,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextStyle {
    pub bold: bool,
    pub alignment: i32,
    pub background: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Rotate,
    FlipH,
    FlipV,
    Crop {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
    Adjust {
        brightness: i32,
        contrast: f32,
        saturation: f32,
    },
    Stroke {
        order: i32,
        points: Vec<(f32, f32)>,
        width: f32,
        color: [u8; 4],
    },
    Arrow {
        order: i32,
        head: f32,
        from: (f32, f32),
        to: (f32, f32),
        width: f32,
        color: [u8; 4],
    },
    Text {
        order: i32,
        style: TextStyle,
        at: (f32, f32),
        text: String,
        size: f32,
        color: [u8; 4],
    },
    Shape {
        order: i32,
        filled: bool,
        from: (f32, f32),
        to: (f32, f32),
        ellipse: bool,
        width: f32,
        color: [u8; 4],
    },
}

impl Edit {
    pub fn order(&self) -> Option<i32> {
        match self {
            Self::Text { order, .. }
            | Self::Arrow { order, .. }
            | Self::Shape { order, .. }
            | Self::Stroke { order, .. } => Some(*order),
            _ => None,
        }
    }
    pub fn set_order(&mut self, value: i32) {
        match self {
            Self::Text { order, .. }
            | Self::Arrow { order, .. }
            | Self::Shape { order, .. }
            | Self::Stroke { order, .. } => *order = value,
            _ => {}
        }
    }
}

pub fn annotation_indices(edits: &[Edit]) -> Vec<usize> {
    let mut indices: Vec<_> = edits
        .iter()
        .enumerate()
        .filter_map(|(index, edit)| edit.order().map(|_| index))
        .collect();
    indices.sort_by_key(|&index| (edits[index].order(), index));
    indices
}

pub fn dimensions(mut width: u32, mut height: u32, edits: &[Edit]) -> (u32, u32) {
    for edit in edits {
        match edit {
            Edit::Rotate => std::mem::swap(&mut width, &mut height),
            Edit::Crop { x, y, w, h } => {
                let (_, _, cw, ch) = crop_bounds(width, height, *x, *y, *w, *h);
                width = cw;
                height = ch;
            }
            _ => {}
        }
    }
    (width, height)
}

pub fn crop_bounds(
    width: u32,
    height: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> (u32, u32, u32, u32) {
    let left = ((x.clamp(0., 1.) * width as f32).round() as u32).min(width - 1);
    let top = ((y.clamp(0., 1.) * height as f32).round() as u32).min(height - 1);
    let cw = ((w.clamp(0., 1.) * width as f32).round() as u32).clamp(1, width - left);
    let ch = ((h.clamp(0., 1.) * height as f32).round() as u32).clamp(1, height - top);
    (left, top, cw, ch)
}

pub fn render(source: &RgbaImage, edits: &[Edit]) -> Result<RgbaImage, String> {
    let indices = annotation_indices(edits);
    if indices.windows(2).all(|pair| pair[0] < pair[1]) {
        return render_sequence(source.clone(), edits);
    }
    let photo: Vec<_> = edits
        .iter()
        .filter(|edit| edit.order().is_none())
        .cloned()
        .collect();
    let mut image = render_sequence(source.clone(), &photo)?;
    // Reordered annotations keep their original coordinate system and later clipping.
    // Only one temporary layer is retained at a time.
    for index in indices {
        let size = dimensions(source.width(), source.height(), &edits[..index]);
        let mut operations = vec![edits[index].clone()];
        operations.extend(
            edits[index + 1..]
                .iter()
                .filter(|edit| {
                    matches!(
                        edit,
                        Edit::Rotate | Edit::FlipH | Edit::FlipV | Edit::Crop { .. }
                    )
                })
                .cloned(),
        );
        let layer = render_sequence(RgbaImage::new(size.0, size.1), &operations)?;
        for (destination, pixel) in image.pixels_mut().zip(layer.pixels()) {
            blend(destination, pixel.0, 1.);
        }
    }
    Ok(image)
}

/// Pixel-space segments shared by rendering and pointer hit testing.
pub fn arrow_segments(
    dimensions: (u32, u32),
    from: (f32, f32),
    to: (f32, f32),
    width: f32,
    head: f32,
) -> Vec<((f32, f32), (f32, f32))> {
    let a = (from.0 * dimensions.0 as f32, from.1 * dimensions.1 as f32);
    let b = (to.0 * dimensions.0 as f32, to.1 * dimensions.1 as f32);
    let radius = width * dimensions.0.min(dimensions.1) as f32 / 2.;
    let length = (b.0 - a.0).hypot(b.1 - a.1);
    let mut segments = vec![(a, b)];
    if length > 1. {
        let head = ((radius * 8.).max(dimensions.0.min(dimensions.1) as f32 * 0.01)
            * head.clamp(0.5, 3.))
        .min(length * 0.45);
        let angle = (b.1 - a.1).atan2(b.0 - a.0);
        for offset in [-0.5_f32, 0.5] {
            segments.push((
                b,
                (
                    b.0 - head * (angle + offset).cos(),
                    b.1 - head * (angle + offset).sin(),
                ),
            ));
        }
    }
    segments
}

fn render_sequence(mut image: RgbaImage, edits: &[Edit]) -> Result<RgbaImage, String> {
    for edit in edits {
        match edit {
            Edit::Rotate => image = image::imageops::rotate90(&image),
            Edit::FlipH => image::imageops::flip_horizontal_in_place(&mut image),
            Edit::FlipV => image::imageops::flip_vertical_in_place(&mut image),
            Edit::Crop { x, y, w, h } => {
                let (x, y, w, h) = crop_bounds(image.width(), image.height(), *x, *y, *w, *h);
                image = image::imageops::crop_imm(&image, x, y, w, h).to_image();
            }
            Edit::Adjust {
                brightness,
                contrast,
                saturation,
            } => {
                let contrast = (1. + contrast.clamp(-100., 100.) / 100.).powi(2);
                let saturation = saturation.clamp(0., 200.) / 100.;
                for pixel in image.pixels_mut() {
                    let mut channels = [0.; 3];
                    for i in 0..3 {
                        channels[i] = (pixel[i] as f32 - 127.5) * contrast
                            + 127.5
                            + *brightness as f32 * 2.55;
                    }
                    let luma = channels[0] * 0.2126 + channels[1] * 0.7152 + channels[2] * 0.0722;
                    for i in 0..3 {
                        pixel[i] = (luma + (channels[i] - luma) * saturation)
                            .round()
                            .clamp(0., 255.) as u8;
                    }
                }
            }
            Edit::Stroke {
                points,
                width,
                color,
                ..
            } => {
                let radius = width * image.width().min(image.height()) as f32 / 2.;
                let absolute: Vec<_> = points
                    .iter()
                    .map(|p| (p.0 * image.width() as f32, p.1 * image.height() as f32))
                    .collect();
                let segments = if absolute.len() == 1 {
                    vec![(absolute[0], absolute[0])]
                } else {
                    absolute.windows(2).map(|pair| (pair[0], pair[1])).collect()
                };
                draw_segments(&mut image, &segments, radius, *color);
            }
            Edit::Arrow {
                head,
                from,
                to,
                width,
                color,
                ..
            } => {
                let radius = width * image.width().min(image.height()) as f32 / 2.;
                let segments =
                    arrow_segments((image.width(), image.height()), *from, *to, *width, *head);
                draw_segments(&mut image, &segments, radius, *color);
            }
            Edit::Text {
                style,
                at,
                text,
                size,
                color,
                ..
            } => draw_text(&mut image, *at, text, *size, *color, style)?,
            Edit::Shape {
                filled,
                from,
                to,
                ellipse,
                width,
                color,
                ..
            } => {
                let left = from.0.min(to.0) * image.width() as f32;
                let right = from.0.max(to.0) * image.width() as f32;
                let top = from.1.min(to.1) * image.height() as f32;
                let bottom = from.1.max(to.1) * image.height() as f32;
                if *filled {
                    draw_fill(&mut image, (left, top, right, bottom), *ellipse, *color);
                    continue;
                }
                let radius = width * image.width().min(image.height()) as f32 / 2.;
                let points = if *ellipse {
                    let center = ((left + right) / 2., (top + bottom) / 2.);
                    (0..=180)
                        .map(|i| {
                            let angle = i as f32 * std::f32::consts::TAU / 180.;
                            (
                                center.0 + (right - left) / 2. * angle.cos(),
                                center.1 + (bottom - top) / 2. * angle.sin(),
                            )
                        })
                        .collect::<Vec<_>>()
                } else {
                    vec![
                        (left, top),
                        (right, top),
                        (right, bottom),
                        (left, bottom),
                        (left, top),
                    ]
                };
                let segments = points
                    .windows(2)
                    .map(|pair| (pair[0], pair[1]))
                    .collect::<Vec<_>>();
                draw_segments(&mut image, &segments, radius, *color);
            }
        }
    }
    Ok(image)
}

fn blend(dst: &mut Rgba<u8>, color: [u8; 4], coverage: f32) {
    let a = coverage.clamp(0., 1.) * color[3] as f32 / 255.;
    let old_a = dst[3] as f32 / 255.;
    let new_a = a + old_a * (1. - a);
    if new_a > 0. {
        for i in 0..3 {
            dst[i] = ((color[i] as f32 * a + dst[i] as f32 * old_a * (1. - a)) / new_a)
                .round()
                .clamp(0., 255.) as u8;
        }
    }
    dst[3] = (new_a * 255.).round() as u8;
}

type Segment = ((f32, f32), (f32, f32));

/// Build one bounded coverage mask per object, then source-over composite once.
fn draw_segments(image: &mut RgbaImage, segments: &[Segment], radius: f32, color: [u8; 4]) {
    if segments.is_empty() {
        return;
    }
    let radius = radius.max(0.5);
    let mut minimum = (f32::INFINITY, f32::INFINITY);
    let mut maximum = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for point in segments.iter().flat_map(|&(a, b)| [a, b]) {
        minimum.0 = minimum.0.min(point.0);
        minimum.1 = minimum.1.min(point.1);
        maximum.0 = maximum.0.max(point.0);
        maximum.1 = maximum.1.max(point.1);
    }
    let left = ((minimum.0 - radius - 1.).max(0.) as u32).min(image.width());
    let top = ((minimum.1 - radius - 1.).max(0.) as u32).min(image.height());
    let right = ((maximum.0 + radius + 1.).ceil().max(0.) as u32).min(image.width());
    let bottom = ((maximum.1 + radius + 1.).ceil().max(0.) as u32).min(image.height());
    if right <= left || bottom <= top {
        return;
    }
    let stride = (right - left) as usize;
    let mut coverage = vec![0_u8; stride * (bottom - top) as usize];
    for &(a, b) in segments {
        let segment_left = ((a.0.min(b.0) - radius - 1.).max(0.) as u32).max(left);
        let segment_top = ((a.1.min(b.1) - radius - 1.).max(0.) as u32).max(top);
        let segment_right = ((a.0.max(b.0) + radius + 1.).ceil().max(0.) as u32).min(right);
        let segment_bottom = ((a.1.max(b.1) + radius + 1.).ceil().max(0.) as u32).min(bottom);
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let length = dx * dx + dy * dy;
        for y in segment_top..segment_bottom {
            for x in segment_left..segment_right {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let fraction = if length > 0. {
                    ((px - a.0) * dx + (py - a.1) * dy) / length
                } else {
                    0.
                };
                let fraction = fraction.clamp(0., 1.);
                let distance = (px - a.0 - fraction * dx).hypot(py - a.1 - fraction * dy);
                let alpha = ((radius + 0.5 - distance).clamp(0., 1.) * 255.).round() as u8;
                let index = (y - top) as usize * stride + (x - left) as usize;
                coverage[index] = coverage[index].max(alpha);
            }
        }
    }
    for y in top..bottom {
        for x in left..right {
            let alpha = coverage[(y - top) as usize * stride + (x - left) as usize];
            if alpha > 0 {
                blend(image.get_pixel_mut(x, y), color, alpha as f32 / 255.);
            }
        }
    }
}

fn text_font(bold: bool) -> Result<&'static FontArc, String> {
    static FONT: OnceLock<Result<FontArc, String>> = OnceLock::new();
    static BOLD: OnceLock<Result<FontArc, String>> = OnceLock::new();
    (if bold { &BOLD } else { &FONT })
        .get_or_init(|| {
            let windows = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
            let folder = std::path::PathBuf::from(windows).join("Fonts");
            for file in if bold {
                ["msjhbd.ttc", "msyhbd.ttc", "segoeuib.ttf"]
            } else {
                ["msjh.ttc", "msyh.ttc", "segoeui.ttf"]
            } {
                if let Ok(bytes) = std::fs::read(folder.join(file)) {
                    if let Ok(font) = FontArc::try_from_vec(bytes) {
                        return Ok(font);
                    }
                }
            }
            Err("找不到可用的系統字型".into())
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn draw_fill(image: &mut RgbaImage, bounds: (f32, f32, f32, f32), ellipse: bool, color: [u8; 4]) {
    let (left, top, right, bottom) = bounds;
    if right <= left || bottom <= top {
        return;
    }
    let center = ((left + right) / 2., (top + bottom) / 2.);
    let radii = ((right - left) / 2., (bottom - top) / 2.);
    for y in (top.max(0.) as u32)..(bottom.ceil().max(0.) as u32).min(image.height()) {
        for x in (left.max(0.) as u32)..(right.ceil().max(0.) as u32).min(image.width()) {
            let mut coverage = 0.;
            for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let point = (x as f32 + dx, y as f32 + dy);
                let inside = if ellipse {
                    ((point.0 - center.0) / radii.0).powi(2)
                        + ((point.1 - center.1) / radii.1).powi(2)
                        <= 1.
                } else {
                    point.0 >= left && point.0 <= right && point.1 >= top && point.1 <= bottom
                };
                if inside {
                    coverage += 0.25;
                }
            }
            blend(image.get_pixel_mut(x, y), color, coverage);
        }
    }
}

fn line_width(font: &FontArc, px: f32, text: &str) -> f32 {
    let scaled = font.as_scaled(px);
    let mut width = 0.;
    let mut previous = None;
    for character in text.chars() {
        let glyph = scaled.glyph_id(character);
        if let Some(previous) = previous {
            width += scaled.kern(previous, glyph);
        }
        width += scaled.h_advance(glyph);
        previous = Some(glyph);
    }
    width
}

fn draw_text(
    image: &mut RgbaImage,
    at: (f32, f32),
    text: &str,
    size: f32,
    color: [u8; 4],
    style: &TextStyle,
) -> Result<(), String> {
    let font = text_font(style.bold)?;
    let px = (size * image.width().min(image.height()) as f32).max(0.01);
    let scaled = font.as_scaled(px);
    let text: String = text.chars().take(500).collect();
    let lines: Vec<_> = text.split('\n').collect();
    let widths: Vec<_> = lines
        .iter()
        .map(|line| line_width(font, px, line))
        .collect();
    let widest = widths.iter().copied().fold(0., f32::max);
    let line_height = scaled.height() + scaled.line_gap();
    let start = (at.0 * image.width() as f32, at.1 * image.height() as f32);
    // Preserve the alignment origin while including all glyph ink bearings.
    let mut bounds = (
        start.0,
        start.1,
        start.0 + widest + px * 0.2,
        start.1 + line_height * lines.len() as f32,
    );
    let background_bounds = bounds;
    let mut outlines = Vec::new();
    for (line_index, line) in lines.iter().enumerate() {
        let offset = match style.alignment {
            1 => (widest - widths[line_index]) / 2.,
            2 => widest - widths[line_index],
            _ => 0.,
        };
        let mut cursor = point(
            start.0 + offset,
            start.1 + scaled.ascent() + line_index as f32 * line_height,
        );
        let mut previous = None;
        for character in line.chars() {
            let id = scaled.glyph_id(character);
            if let Some(previous) = previous {
                cursor.x += scaled.kern(previous, id);
            }
            if let Some(outline) = font.outline_glyph(id.with_scale_and_position(px, cursor)) {
                let ink = outline.px_bounds();
                bounds.0 = bounds.0.min(ink.min.x);
                bounds.1 = bounds.1.min(ink.min.y);
                bounds.2 = bounds.2.max(ink.max.x);
                bounds.3 = bounds.3.max(ink.max.y);
                outlines.push(outline);
            }
            cursor.x += scaled.h_advance(id);
            previous = Some(id);
        }
    }
    let left = (bounds.0.floor().max(0.) as u32).min(image.width());
    let top = (bounds.1.floor().max(0.) as u32).min(image.height());
    let right = (bounds.2.ceil().max(0.) as u32).min(image.width());
    let bottom = (bounds.3.ceil().max(0.) as u32).min(image.height());
    if right <= left || bottom <= top {
        return Ok(());
    }
    let mut layer = RgbaImage::new(right - left, bottom - top);
    let background = match style.background {
        1 => Rgba([255, 255, 255, 255]),
        2 => Rgba([20, 24, 32, 255]),
        _ => Rgba([0, 0, 0, 0]),
    };
    if background[3] > 0 {
        for y in (background_bounds.1.floor().max(top as f32) as u32)
            ..(background_bounds.3.ceil().min(bottom as f32).max(0.) as u32)
        {
            for x in (background_bounds.0.floor().max(left as f32) as u32)
                ..(background_bounds.2.ceil().min(right as f32).max(0.) as u32)
            {
                layer.put_pixel(x - left, y - top, background);
            }
        }
    }
    let ink = [color[0], color[1], color[2], 255];
    for outline in outlines {
        let bounds = outline.px_bounds();
        outline.draw(|x, y, coverage| {
            let x = bounds.min.x as i32 + x as i32 - left as i32;
            let y = bounds.min.y as i32 + y as i32 - top as i32;
            if x >= 0 && y >= 0 && x < layer.width() as i32 && y < layer.height() as i32 {
                blend(layer.get_pixel_mut(x as u32, y as u32), ink, coverage);
            }
        });
    }
    for (x, y, pixel) in layer.enumerate_pixels() {
        blend(
            image.get_pixel_mut(left + x, top + y),
            pixel.0,
            color[3] as f32 / 255.,
        );
    }
    Ok(())
}

/// Uses the same font and line metrics as rendering, loaded only by text editing.
pub fn text_extent(text: &str, size: f32, width: u32, height: u32, bold: bool) -> (f32, f32) {
    let Ok(font) = text_font(bold) else {
        return (0.1, 0.1);
    };
    let px = (size * width.min(height) as f32).max(0.01);
    let scaled = font.as_scaled(px);
    let text: String = text.chars().take(500).collect();
    let lines: Vec<_> = text.split('\n').collect();
    let widest = lines
        .iter()
        .map(|line| line_width(font, px, line))
        .fold(0., f32::max);
    (
        (widest + px * 0.2).max(0.01) / width as f32,
        (scaled.height() + scaled.line_gap()) * lines.len() as f32 / height as f32,
    )
}

/// Create a new file only: neither the source nor an existing destination can be overwritten.
pub fn save_copy(image: RgbaImage, destination: &Path) -> Result<(), String> {
    let extension = destination
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let (dynamic, format) = match extension.as_str() {
        "png" => (
            image::DynamicImage::ImageRgba8(image),
            image::ImageFormat::Png,
        ),
        "jpg" | "jpeg" => (
            image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(image).to_rgb8()),
            image::ImageFormat::Jpeg,
        ),
        _ => return Err("請使用 .png、.jpg 或 .jpeg 副檔名".into()),
    };
    let mut bytes = Cursor::new(Vec::new());
    dynamic
        .write_to(&mut bytes, format)
        .map_err(|e| e.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .map_err(|e| format!("無法另存（請使用未存在的新檔名）：{e}"))?;
    file.write_all(bytes.get_ref()).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn annotation_styles_render_fill_head_and_text_opacity() {
        let source = RgbaImage::new(300, 180);
        let filled = Edit::Shape {
            order: 0,
            from: (0.1, 0.1),
            to: (0.9, 0.9),
            ellipse: true,
            width: 0.01,
            color: [50, 100, 150, 128],
            filled: true,
        };
        let image = render(&source, &[filled]).unwrap();
        assert_eq!(image.get_pixel(150, 90).0, [50, 100, 150, 128]);
        assert_eq!(image.get_pixel(31, 19)[3], 0);
        let text = Edit::Text {
            order: 0,
            at: (0.1, 0.1),
            text: "Wide\nI".into(),
            size: 0.2,
            color: [220, 80, 30, 128],
            style: TextStyle {
                bold: true,
                alignment: 2,
                background: 2,
            },
        };
        let image = render(&source, &[text.clone()]).unwrap();
        assert!(image.pixels().any(|pixel| pixel[3] == 128));
        assert!(
            image.pixels().all(|pixel| pixel[3] <= 128),
            "one object must apply opacity once"
        );
        let mut left = text;
        if let Edit::Text { style, .. } = &mut left {
            style.alignment = 0;
        }
        assert_ne!(image, render(&source, &[left]).unwrap());
        let mut arrow = Edit::Arrow {
            order: 0,
            from: (0.1, 0.5),
            to: (0.9, 0.5),
            width: 0.02,
            color: [10, 20, 30, 255],
            head: 0.5,
        };
        let small = render(&source, &[arrow.clone()]).unwrap();
        if let Edit::Arrow { head, .. } = &mut arrow {
            *head = 3.;
        }
        let large = render(&source, &[arrow]).unwrap();
        assert!(
            large.pixels().filter(|p| p[3] > 0).count()
                > small.pixels().filter(|p| p[3] > 0).count()
        );
    }

    #[test]
    fn text_bounds_scale_with_preview_resolution() {
        for dimensions in [(6000, 4000), (6000, 200)] {
            let scale = 1400. / dimensions.0 as f32;
            let full = text_extent("照片 Test", 0.005, dimensions.0, dimensions.1, false);
            let preview = text_extent(
                "照片 Test",
                0.005,
                1400,
                (dimensions.1 as f32 * scale).round() as u32,
                false,
            );
            assert!(
                (full.0 - preview.0).abs() < 0.0001,
                "{dimensions:?}: {full:?} versus {preview:?}"
            );
            assert!(
                (full.1 - preview.1).abs() < 0.0001,
                "{dimensions:?}: {full:?} versus {preview:?}"
            );
        }
    }
    #[test]
    fn each_annotation_composites_its_opacity_once() {
        let source = RgbaImage::new(1000, 1000);
        let paint = [255, 0, 0, 128];
        let edits = [
            Edit::Shape {
                order: 0,
                filled: false,
                from: (0.2, 0.2),
                to: (0.22, 0.22),
                ellipse: true,
                width: 0.006,
                color: paint,
            },
            Edit::Shape {
                order: 0,
                filled: false,
                from: (0.2, 0.2),
                to: (0.4, 0.4),
                ellipse: false,
                width: 0.006,
                color: paint,
            },
            Edit::Stroke {
                order: 0,
                points: vec![(0.2, 0.2), (0.4, 0.4), (0.2, 0.2)],
                width: 0.006,
                color: paint,
            },
            Edit::Arrow {
                order: 0,
                head: 1.,
                from: (0.2, 0.2),
                to: (0.4, 0.4),
                width: 0.006,
                color: paint,
            },
        ];
        for edit in edits {
            let single = render(&source, std::slice::from_ref(&edit)).unwrap();
            assert_eq!(single.pixels().map(|pixel| pixel[3]).max(), Some(128));
            let twice = render(&source, &[edit.clone(), edit]).unwrap();
            assert_eq!(twice.pixels().map(|pixel| pixel[3]).max(), Some(192));
        }
    }

    #[test]
    fn geometry_and_color_preserve_alpha() {
        let mut src = RgbaImage::new(4, 2);
        src.put_pixel(0, 0, Rgba([255, 0, 0, 128]));
        let rotated = render(&src, &[Edit::Rotate]).unwrap();
        assert_eq!(rotated.dimensions(), (2, 4));
        assert_eq!(rotated.get_pixel(1, 0), src.get_pixel(0, 0));
        let adjusted = render(
            &src,
            &[Edit::Adjust {
                brightness: 0,
                contrast: 0.,
                saturation: 0.,
            }],
        )
        .unwrap();
        assert_eq!(adjusted.get_pixel(0, 0)[0], adjusted.get_pixel(0, 0)[1]);
        assert_eq!(adjusted.get_pixel(0, 0)[3], 128);
        let ops = [
            Edit::FlipH,
            Edit::Crop {
                x: 0.5,
                y: 0.,
                w: 0.5,
                h: 1.,
            },
        ];
        assert_eq!(
            render(&src, &ops).unwrap().dimensions(),
            dimensions(4, 2, &ops)
        );
        assert_eq!(
            render(
                &src,
                &[Edit::Rotate, Edit::Rotate, Edit::Rotate, Edit::Rotate]
            )
            .unwrap(),
            src
        );
    }
    #[test]
    fn reordered_annotations_preserve_crop_rotation_and_alpha() {
        let source = RgbaImage::from_pixel(100, 80, Rgba([255, 255, 255, 255]));
        let shape = |order, color| Edit::Shape {
            order,
            filled: true,
            from: (0.1, 0.1),
            to: (0.9, 0.9),
            ellipse: false,
            width: 0.01,
            color,
        };
        let mut edits = vec![
            shape(0, [255, 0, 0, 128]),
            Edit::Crop {
                x: 0.25,
                y: 0.25,
                w: 0.5,
                h: 0.5,
            },
            Edit::Rotate,
            shape(1, [0, 0, 255, 255]),
        ];
        let front_blue = render(&source, &edits).unwrap();
        assert_eq!(front_blue.dimensions(), (40, 50));
        assert_eq!(front_blue.get_pixel(20, 25).0, [0, 0, 255, 255]);
        edits[0].set_order(2);
        let front_red = render(&source, &edits).unwrap();
        assert_eq!(front_red.get_pixel(20, 25).0, [128, 0, 127, 255]);
        assert_eq!(front_red.get_pixel(1, 1).0, [255, 127, 127, 255]);
        edits[0].set_order(0);
        assert_eq!(render(&source, &edits).unwrap(), front_blue);
    }

    #[test]
    fn annotations_and_export_are_real_pixels() {
        let src = RgbaImage::from_pixel(100, 100, Rgba([255, 255, 255, 255]));
        let out = render(
            &src,
            &[
                Edit::Stroke {
                    order: 0,
                    points: vec![(0.1, 0.5), (0.9, 0.5)],
                    width: 0.08,
                    color: [255, 0, 0, 255],
                },
                Edit::Arrow {
                    order: 0,
                    head: 1.,
                    from: (0.1, 0.2),
                    to: (0.8, 0.2),
                    width: 0.02,
                    color: [0, 0, 255, 255],
                },
            ],
        )
        .unwrap();
        assert_eq!(out.get_pixel(50, 50), &Rgba([255, 0, 0, 255]));
        assert!(out.get_pixel(50, 20)[2] > out.get_pixel(50, 20)[0]);
        let folder = std::path::PathBuf::from("test-output");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("export-{}.png", std::process::id()));
        save_copy(out.clone(), &path).unwrap();
        assert_eq!(image::open(&path).unwrap().to_rgba8(), out);
        assert!(save_copy(src, &path).is_err());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn text_layer_preserves_negative_glyph_bearings() {
        for bold in [false, true] {
            let font = text_font(bold).unwrap();
            let scaled = font.as_scaled(100.);
            let glyph = scaled
                .glyph_id('j')
                .with_scale_and_position(100., point(80., 40. + scaled.ascent()));
            let outline = font.outline_glyph(glyph).unwrap();
            let bounds = outline.px_bounds();
            let mut expected = RgbaImage::new(200, 200);
            outline.draw(|x, y, coverage| {
                blend(
                    expected.get_pixel_mut(bounds.min.x as u32 + x, bounds.min.y as u32 + y),
                    [20, 40, 60, 255],
                    coverage,
                );
            });
            let actual = render(
                &RgbaImage::new(200, 200),
                &[Edit::Text {
                    order: 0,
                    at: (0.4, 0.2),
                    text: "j".into(),
                    size: 0.5,
                    color: [20, 40, 60, 255],
                    style: TextStyle {
                        bold,
                        ..Default::default()
                    },
                }],
            )
            .unwrap();
            for (x, y, pixel) in expected.enumerate_pixels() {
                let rendered = actual.get_pixel(x, y);
                assert_eq!(
                    rendered[3], pixel[3],
                    "glyph coverage at {x},{y}, bold={bold}"
                );
                if pixel[3] > 0 {
                    assert_eq!(rendered, pixel, "glyph ink at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn text_supports_chinese_and_is_clipped() {
        let src = RgbaImage::new(240, 120);
        let out = render(
            &src,
            &[Edit::Text {
                order: 0,
                style: Default::default(),
                at: (0.05, 0.1),
                text: "照片 Test".into(),
                size: 0.3,
                color: [0, 0, 0, 255],
            }],
        )
        .unwrap();
        assert!(out.pixels().filter(|p| p[3] > 0).count() > 100);
    }
}
