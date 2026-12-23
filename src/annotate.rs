//! Arrows, text and mosaic drawn into the edited picture. Positions are fractions of its width
//! and height and sizes are fractions of its longer side, so preview and export look the same.
use image::{Rgba, RgbaImage};
use std::{ffi::c_void, ptr};

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Arrow {
        from: (f32, f32),
        to: (f32, f32),
        size: f32,
        color: [u8; 3],
    },
    /// `at` is the middle of the text.
    Text {
        at: (f32, f32),
        size: f32,
        color: [u8; 3],
        text: String,
    },
    Mosaic {
        from: (f32, f32),
        to: (f32, f32),
    },
}

/// The most tiles along the longer side of the picture. Fewer hide more.
const MOSAIC_TILES: f32 = 48.;
/// The most tiles across the shorter side of what is covered. A line of text that fills it keeps
/// too few to be read, however closely the picture was cropped.
const MOSAIC_ROWS: f32 = 3.;

type Point = (f32, f32);

pub fn draw(image: &mut RgbaImage, shape: &Shape) -> Result<(), String> {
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
            fill(image, &outline, *color);
        }
        Shape::Text {
            at,
            size,
            color,
            text,
        } => {
            let glyphs = Glyphs::render(text, (size * longer).round().max(1.) as i32)?;
            let (x, y) = place(at);
            let left = (x - glyphs.width as f32 / 2.).round() as i32;
            let top = (y - glyphs.height as f32 / 2.).round() as i32;
            for (index, coverage) in glyphs.coverage.iter().enumerate() {
                let (column, row) = (index % glyphs.width, index / glyphs.width);
                let (x, y) = (left + column as i32, top + row as i32);
                if x >= 0 && y >= 0 && (x as u32) < image.width() && (y as u32) < image.height() {
                    let pixel = image.get_pixel_mut(x as u32, y as u32);
                    blend(pixel, *color, f32::from(*coverage) / 255.);
                }
            }
        }
        Shape::Mosaic { from, to } => {
            let ((ax, ay), (bx, by)) = (place(from), place(to));
            let (left, right) = (ax.min(bx).max(0.), ax.max(bx).min(width));
            let (top, bottom) = (ay.min(by).max(0.), ay.max(by).min(height));
            if left < right && top < bottom {
                pixelate(image, (left, top), (right, bottom), longer / MOSAIC_TILES);
            }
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
        pixel[channel] = (mixed / alpha).round() as u8;
    }
    pixel[3] = (alpha * 255.).round() as u8;
}

/// Fills a polygon with edges smoothed over one pixel.
fn fill(image: &mut RgbaImage, outline: &[Point], color: [u8; 3]) {
    if outline.is_empty() {
        return;
    }
    let range = |values: &dyn Fn(&Point) -> f32, limit: u32| {
        let low = outline.iter().map(values).fold(f32::MAX, f32::min);
        let high = outline.iter().map(values).fold(f32::MIN, f32::max);
        let clamp = |value: f32| value.clamp(0., limit as f32) as u32;
        clamp(low - 1.)..clamp(high + 2.)
    };
    let columns = range(&|point| point.0, image.width());
    for y in range(&|point| point.1, image.height()) {
        for x in columns.clone() {
            let point = (x as f32 + 0.5, y as f32 + 0.5);
            let coverage = (0.5 - distance(outline, point)).clamp(0., 1.);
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

/// Averages tiles of at least `smallest` pixels that fill the covered part exactly.
fn pixelate(image: &mut RgbaImage, from: Point, to: Point, smallest: f32) {
    let (left, top) = (from.0 as u32, from.1 as u32);
    let right = (to.0.ceil() as u32).min(image.width());
    let bottom = (to.1.ceil() as u32).min(image.height());
    let (width, height) = (right - left, bottom - top);
    let covered = (to.0 - from.0, to.1 - from.1);
    let tile = smallest.max(covered.0.min(covered.1) / MOSAIC_ROWS);
    // What does not fill a tile is spread over the others, as a narrow one would show detail.
    // Counted before rounding to pixels, so preview and export have the same tiles.
    let count = |covered: f32, pixels: u32| ((covered / tile + 0.01) as u32).min(pixels / 2).max(1);
    let (across, down) = (count(covered.0, width), count(covered.1, height));
    let part = |start: u32, length: u32, index: u32, count: u32| {
        let edge =
            |index: u32| start + (u64::from(length) * u64::from(index) / u64::from(count)) as u32;
        edge(index)..edge(index + 1)
    };
    for row in 0..down {
        for column in 0..across {
            let columns = part(left, width, column, across);
            let rows = part(top, height, row, down);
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

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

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
    fn GdiFlush() -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn DrawTextW(
        device: isize,
        text: *const u16,
        length: i32,
        bounds: *mut Rect,
        format: u32,
    ) -> i32;
}

const FACE: &str = "Microsoft JhengHei UI";
const SEMIBOLD: i32 = 600;
const DEFAULT_CHARSET: u32 = 1;
const ANTIALIASED_QUALITY: u32 = 4;
const TRANSPARENT: i32 = 1;
/// One line, measured, with `&` as it is.
const DT_SINGLELINE: u32 = 0x20;
const DT_CALCRECT: u32 = 0x400;
const DT_NOCLIP: u32 = 0x100;
const DT_NOPREFIX: u32 = 0x800;
/// Wider text would run far outside any picture.
const WIDEST: i32 = 32_767;

/// Deletes a GDI object or device context on every way out.
struct Gdi(isize, unsafe extern "system" fn(isize) -> i32);

impl Gdi {
    fn new(handle: isize, delete: unsafe extern "system" fn(isize) -> i32) -> Result<Self, String> {
        if handle == 0 {
            return Err(crate::lang::tr("無法繪製文字", "Unable to draw the text").into());
        }
        Ok(Self(handle, delete))
    }
}

impl Drop for Gdi {
    fn drop(&mut self) {
        // SAFETY: made by the matching create call, and owned by this value only.
        unsafe { (self.1)(self.0) };
    }
}

/// The width and height of a line of text for letters one unit high.
pub fn text_extent(text: &str) -> Point {
    const MEASURED: usize = 64;
    Glyphs::render(text, MEASURED as i32).map_or((1., 1.), |glyphs| {
        let side = MEASURED / 4 * 2;
        let units = |pixels: usize| pixels as f32 / MEASURED as f32;
        (
            units(glyphs.width.saturating_sub(side)),
            units(glyphs.height),
        )
    })
}

/// How much of each pixel a line of text covers.
struct Glyphs {
    width: usize,
    height: usize,
    coverage: Vec<u8>,
}

impl Glyphs {
    /// Windows draws it, because it finds a font for every script the text may use.
    fn render(text: &str, pixels: i32) -> Result<Self, String> {
        let mut text: Vec<u16> = text.encode_utf16().collect();
        let face: Vec<u16> = FACE.encode_utf16().chain([0]).collect();
        // SAFETY: the pointers outlive the calls. Dropping in reverse order deletes the device
        // before the objects selected into it.
        unsafe {
            let font = Gdi::new(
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
                ),
                DeleteObject,
            )?;
            let measuring = Gdi::new(CreateCompatibleDC(0), DeleteDC)?;
            SelectObject(measuring.0, font.0);
            let mut bounds = Rect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            let format = DT_SINGLELINE | DT_NOCLIP | DT_NOPREFIX;
            let length = text.len() as i32;
            DrawTextW(
                measuring.0,
                text.as_mut_ptr(),
                length,
                &mut bounds,
                format | DT_CALCRECT,
            );
            drop(measuring);
            // Slanted ends of letters may reach past the measured width.
            let side = pixels / 4;
            let (width, height) = (bounds.right + side * 2, bounds.bottom);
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
            SelectObject(device.0, font.0);
            SetBkMode(device.0, TRANSPARENT);
            SetTextColor(device.0, 0x00FF_FFFF);
            bounds.left = side;
            bounds.right = width;
            DrawTextW(device.0, text.as_mut_ptr(), length, &mut bounds, format);
            GdiFlush();
            let (width, height) = (width as usize, height as usize);
            // White on black, so any channel is the coverage.
            let drawn = std::slice::from_raw_parts(bits.cast::<[u8; 4]>(), width * height);
            Ok(Self {
                width,
                height,
                coverage: drawn.iter().map(|pixel| pixel[1]).collect(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
    const RED: [u8; 3] = [230, 30, 30];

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
        };
        draw(&mut image, &shape).unwrap();
        assert_eq!(image.get_pixel(124, 62), image.get_pixel(142, 80));
        assert_ne!(image.get_pixel(125, 63), source.get_pixel(125, 63));
        assert_eq!(image.get_pixel(123, 100), source.get_pixel(123, 100));
        assert_eq!(image.get_pixel(240, 100), source.get_pixel(240, 100));
    }

    #[test]
    fn mosaic_hides_text_that_fills_a_close_crop() {
        // Stripes as wide as the strokes of a letter as tall as the picture.
        let mut image = RgbaImage::from_fn(1200, 400, |x, _| {
            let value = if x / 30 % 2 == 0 { 0 } else { 255 };
            Rgba([value, value, value, 255])
        });
        let shape = Shape::Mosaic {
            from: (0., 0.),
            to: (1., 1.),
        };
        draw(&mut image, &shape).unwrap();
        let mut row: Vec<u8> = (0..1200).map(|x| image.get_pixel(x, 200)[0]).collect();
        assert!(row.iter().all(|value| (90..=165).contains(value)));
        row.dedup();
        assert!(row.len() <= 9, "{}", row.len());
        // The small preview shows the tiles that the export gets.
        let tiles = |width, height| {
            let mut image = RgbaImage::from_fn(width, height, |x, y| {
                Rgba([(x * 255 / width) as u8, (y * 255 / height) as u8, 0, 255])
            });
            let shape = Shape::Mosaic {
                from: (0.2, 0.5),
                to: (0.8, 0.556),
            };
            draw(&mut image, &shape).unwrap();
            let mut row: Vec<_> = (width / 5..width * 4 / 5)
                .map(|x| *image.get_pixel(x, height * 53 / 100))
                .collect();
            row.dedup();
            row.len()
        };
        assert_eq!(tiles(1400, 1050), tiles(4000, 3000));
        // Outside the picture there is nothing to cover.
        let outside = Shape::Mosaic {
            from: (1.2, 0.),
            to: (1.5, 1.),
        };
        draw(&mut image, &outside).unwrap();
    }

    #[test]
    fn drawing_on_transparency_keeps_the_color() {
        let mut pixel = Rgba([0, 0, 0, 0]);
        blend(&mut pixel, RED, 0.5);
        assert_eq!(pixel.0, [230, 30, 30, 128]);
        blend(&mut pixel, RED, 0.);
        assert_eq!(pixel.0, [230, 30, 30, 128]);
    }
}
