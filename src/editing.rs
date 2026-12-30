//! Photo operations are used only after entering the editor. History stores commands,
//! not full-resolution image copies. Preview and export use the same operations.
use crate::annotate::{self, Shape};
use crate::editor_geometry::Placement;
use image::{ImageEncoder, RgbaImage};
use std::{
    io::{Cursor, Write},
    path::Path,
};

/// High enough that saving a copy does not visibly soften a photo.
pub(crate) const JPEG_QUALITY: u8 = 92;
/// A JPEG segment's 16-bit length also counts itself and the `Exif\0\0` header.
const JPEG_EXIF_LIMIT: usize = u16::MAX as usize - 8;

/// Changes to tones and colors that keep every pixel where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adjustment {
    pub brightness: i32,
    pub contrast: f32,
    pub saturation: f32,
    /// Above zero is warmer, below zero cooler.
    pub warmth: f32,
    /// Below zero brings back detail in bright areas.
    pub highlights: f32,
    /// Above zero brings out detail in dark areas.
    pub shadows: f32,
    pub sharpness: f32,
}

impl Default for Adjustment {
    fn default() -> Self {
        Self {
            brightness: 0,
            contrast: 0.,
            saturation: 100.,
            warmth: 0.,
            highlights: 0.,
            shadows: 0.,
            sharpness: 0.,
        }
    }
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
    Adjust(Adjustment),
    /// Turns clockwise and crops to the largest upright picture of the same proportions.
    Straighten {
        degrees: f32,
    },
    Draw(Shape),
}

impl Edit {
    /// Whether it changes where things are, rather than how they look.
    pub fn is_geometry(&self) -> bool {
        matches!(
            self,
            Edit::Rotate | Edit::FlipH | Edit::FlipV | Edit::Crop { .. } | Edit::Straighten { .. }
        )
    }
}

/// The size left after turning by `degrees` and cropping the slanted edges away.
fn straightened(width: u32, height: u32, degrees: f32) -> (u32, u32) {
    let (sin, cos) = degrees.abs().to_radians().sin_cos();
    let (w, h) = (width as f32, height as f32);
    let scale = (w / (w * cos + h * sin)).min(h / (w * sin + h * cos));
    let side = |length: f32| ((length * scale).floor() as u32).max(1);
    (side(w), side(h))
}

fn straighten(source: &RgbaImage, degrees: f32) -> RgbaImage {
    let (width, height) = straightened(source.width(), source.height(), degrees);
    let mut output = RgbaImage::new(width, height);
    let (sin, cos) = degrees.to_radians().sin_cos();
    let middle = |length: u32| length as f32 / 2.;
    let row = width as usize * 4;
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get());
    let rows = (height as usize).div_ceil(threads);
    std::thread::scope(|scope| {
        for (part, pixels) in output.chunks_mut(rows * row).enumerate() {
            scope.spawn(move || {
                for (index, pixel) in pixels.chunks_exact_mut(4).enumerate() {
                    let (column, line) = (index % width as usize, index / width as usize);
                    let x = column as f32 + 0.5 - middle(width);
                    let y = (part * rows + line) as f32 + 0.5 - middle(height);
                    let from_x = x * cos + y * sin + middle(source.width()) - 0.5;
                    let from_y = y * cos - x * sin + middle(source.height()) - 0.5;
                    pixel.copy_from_slice(&sample(source, from_x, from_y));
                }
            });
        }
    });
    output
}

/// Blends the four pixels around a point, so slanted lines stay smooth.
fn sample(source: &RgbaImage, x: f32, y: f32) -> [u8; 4] {
    let (right, bottom) = (source.width() - 1, source.height() - 1);
    let x = x.clamp(0., right as f32);
    let y = y.clamp(0., bottom as f32);
    let (left, top) = (x as u32, y as u32);
    let (fx, fy) = (x - left as f32, y - top as f32);
    let mut sum = [0.; 4];
    for (dx, dy, share) in [
        (0, 0, (1. - fx) * (1. - fy)),
        (1, 0, fx * (1. - fy)),
        (0, 1, (1. - fx) * fy),
        (1, 1, fx * fy),
    ] {
        let pixel = source.get_pixel((left + dx).min(right), (top + dy).min(bottom));
        // The hidden color of a transparent pixel must not bleed into its neighbors.
        let alpha = f32::from(pixel[3]) * share;
        for channel in 0..3 {
            sum[channel] += f32::from(pixel[channel]) * alpha;
        }
        sum[3] += alpha;
    }
    let color = |channel: usize| (sum[channel] / sum[3].max(0.001)).round() as u8;
    [color(0), color(1), color(2), sum[3].round() as u8]
}

/// Brightness and contrast that spread a picture over the tones a screen can show.
pub fn auto_tone(pixels: &[u8]) -> (i32, f32) {
    let mut histogram = [0_u32; 256];
    for pixel in pixels.chunks_exact(4).filter(|pixel| pixel[3] > 0) {
        let luma = f32::from(pixel[0]) * 0.2126
            + f32::from(pixel[1]) * 0.7152
            + f32::from(pixel[2]) * 0.0722;
        histogram[luma.round() as usize] += 1;
    }
    let total: u32 = histogram.iter().sum();
    // The tone that `share` of the pixels do not exceed.
    let tone = |share: f32| {
        let mut left = (total as f32 * share) as u32;
        let found = histogram.iter().position(|count| {
            let here = *count > left;
            left = left.saturating_sub(*count);
            here
        });
        found.unwrap_or(0) as f32
    };
    // A few specks and highlights should not decide.
    let (dark, middle, light) = (tone(0.005), tone(0.5), tone(0.995));
    if total == 0 || light - dark < 1. {
        return (0, 0.);
    }
    let gain = (240. / (light - dark)).clamp(1., 1.6);
    let stretched = |tone: f32| (tone - 127.5) * gain + 127.5;
    let (lowest, highest) = (5. - stretched(dark), 250. - stretched(light));
    let shift = if lowest <= highest {
        (middle - stretched(middle)).clamp(lowest, highest)
    } else {
        0.
    };
    let contrast = (gain.sqrt() - 1.) * 100.;
    ((shift / 2.55).round() as i32, contrast.round())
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
            Edit::Straighten { degrees } => {
                (width, height) = straightened(width, height, *degrees);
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
    render_fading(source, edits, &[])
}

/// The same with some shapes faded, given by their places among the edits.
pub fn render_fading(
    source: &RgbaImage,
    edits: &[Edit],
    faded: &[usize],
) -> Result<RgbaImage, String> {
    let mut image = source.clone();
    for (index, edit) in edits.iter().enumerate() {
        match edit {
            Edit::Rotate => image = image::imageops::rotate90(&image),
            Edit::FlipH => image::imageops::flip_horizontal_in_place(&mut image),
            Edit::FlipV => image::imageops::flip_vertical_in_place(&mut image),
            Edit::Crop { x, y, w, h } => {
                let (x, y, w, h) = crop_bounds(image.width(), image.height(), *x, *y, *w, *h);
                image = image::imageops::crop_imm(&image, x, y, w, h).to_image();
            }
            Edit::Adjust(adjustment) => adjust(&mut image, adjustment),
            Edit::Straighten { degrees } => image = straighten(&image, *degrees),
            Edit::Draw(shape) if faded.contains(&index) => {
                annotate::draw_faded(&mut image, shape)?;
            }
            Edit::Draw(shape) => annotate::draw(&mut image, shape)?,
        }
    }
    Ok(image)
}

fn luma(channels: [f32; 3]) -> f32 {
    channels[0] * 0.2126 + channels[1] * 0.7152 + channels[2] * 0.0722
}

/// Rounds like `round`, which is a slow function call for each value.
pub(crate) fn nearest(value: f32) -> u8 {
    (value + 0.5) as u8
}

pub fn adjust(image: &mut RgbaImage, adjustment: &Adjustment) {
    let part = |value: f32| value.clamp(-100., 100.) / 100.;
    let warmth = part(adjustment.warmth) * 0.3;
    // Shifts red against blue and keeps the brightness of gray.
    let gray = 1. + warmth * (0.2126 - 0.0722);
    let gains = [(1. + warmth) / gray, 1. / gray, (1. - warmth) / gray];
    let contrast = (1. + part(adjustment.contrast)).powi(2);
    let saturation = adjustment.saturation.clamp(0., 200.) / 100.;
    let brightness = adjustment.brightness as f32 * 2.55;
    // Opening up tones may go further than closing them, which would soon reverse them.
    let reach = |value: f32| value * if value > 0. { 1.6 } else { 0.9 };
    let shadows = reach(part(adjustment.shadows));
    let highlights = -reach(-part(adjustment.highlights));
    // Plain slices let the compiler work on several pixels at once.
    for pixel in image.chunks_exact_mut(4) {
        let channels = [0, 1, 2]
            .map(|i| (f32::from(pixel[i]) * gains[i] - 127.5) * contrast + 127.5 + brightness);
        let gray = luma(channels) * (1. - saturation);
        for i in 0..3 {
            let value = gray + channels[i] * saturation;
            // Acts most on tones near one end, and leaves both ends where they are. Each color
            // follows the curve by itself, so strong ones keep their detail. It comes last,
            // because mixing colors that a curve has bent could reverse their order.
            let tone = (value / 255.).clamp(0., 1.);
            let left = 1. - tone;
            pixel[i] = nearest(value * (1. + shadows * left * left + highlights * tone * left));
        }
    }
    if adjustment.sharpness > 0. {
        sharpen(image, part(adjustment.sharpness) * 1.5);
    }
}

/// Strengthens what is finer than a radius that grows with the photo, so the smaller preview
/// shows the same as the saved copy.
fn sharpen(image: &mut RgbaImage, amount: f32) {
    let longer = image.width().max(image.height()) as f32;
    let radius = (longer / PREVIEW as f32).max(1.);
    let width = image.width() as usize;
    let tone = |pixel: &[u8]| {
        luma([
            f32::from(pixel[0]),
            f32::from(pixel[1]),
            f32::from(pixel[2]),
        ])
    };
    let pixels = || image.chunks_exact(4);
    let soft = if pixels().all(|pixel| pixel[3] == 255) {
        let tones = pixels().map(|pixel| (tone(pixel) * FINE) as u16);
        smooth(tones.collect(), width, radius)
    } else {
        // The hidden color of transparent pixels must not count.
        let share = |pixel: &[u8]| f32::from(pixel[3]) / 255.;
        let tones = pixels().map(|pixel| (tone(pixel) * share(pixel) * FINE + 0.5) as u16);
        let shares = pixels().map(|pixel| (share(pixel) * 65535. + 0.5) as u16);
        let shares = smooth(shares.collect(), width, radius);
        let mut soft = smooth(tones.collect(), width, radius);
        for (tone, share) in soft.iter_mut().zip(shares) {
            *tone = (f32::from(*tone) * 65535. / f32::from(share.max(1)) + 0.5) as u16;
        }
        soft
    };
    for (pixel, soft) in image.chunks_exact_mut(4).zip(soft) {
        let detail = (tone(pixel) - f32::from(soft) / FINE) * amount;
        for i in 0..3 {
            pixel[i] = nearest(f32::from(pixel[i]) + detail);
        }
    }
}

/// The longest side of the picture that edits are previewed on.
pub const PREVIEW: u32 = 1400;

/// Fractions of a tone that a smoothed one keeps.
const FINE: f32 = 256.;

/// Averages one channel three times within `radius`, close to a Gaussian blur. The two values at
/// the ends count for the fraction of the radius. It goes through whole rows, which are together
/// in memory, so a camera photo takes a fraction of the time.
fn smooth(mut plane: Vec<u16>, width: usize, radius: f32) -> Vec<u16> {
    let height = plane.len() / width;
    let part = radius.fract();
    let radius = radius as usize;
    // One over how much counts around `at`.
    let share = |at: usize, length: usize| {
        let whole = (at + radius + 1).min(length) - at.saturating_sub(radius);
        let ends = usize::from(at > radius) + usize::from(at + radius + 1 < length);
        1. / (whole as f32 + ends as f32 * part)
    };
    let wide = |value: &u16| u32::from(*value);
    // Adding this leaves the rounded value in the lowest bits, quicker than converting it.
    let round = |value: f32| (value + 8_388_608.).to_bits() as u16;
    let shares: Vec<f32> = (0..width).map(|x| share(x, width)).collect();
    // The row between zeros, so that its ends need no checks.
    let edge = radius + 1;
    let mut line = vec![0_u16; width + 2 * edge];
    for row in plane.chunks_exact_mut(width) {
        for _ in 0..3 {
            line[edge..edge + width].copy_from_slice(row);
            let mut sum: u32 = line[edge..edge + radius].iter().map(wide).sum();
            let next = line[edge + radius..].iter().zip(&line[2 * edge..]);
            for (((value, share), before), (next, after)) in
                row.iter_mut().zip(&shares).zip(&line).zip(next)
            {
                sum = sum + wide(next) - wide(before);
                let ends = (wide(before) + wide(after)) as f32;
                *value = round((sum as f32 + ends * part) * share);
            }
        }
    }
    let empty = vec![0_u16; width];
    let mut sums = vec![0_u32; width];
    let mut result = vec![0_u16; plane.len()];
    for _ in 0..3 {
        let row = |y: usize| plane.get(y * width..(y + 1) * width).unwrap_or(&empty);
        sums.fill(0);
        for y in 0..radius {
            sums.iter_mut()
                .zip(row(y))
                .for_each(|(sum, value)| *sum += wide(value));
        }
        for (y, target) in result.chunks_exact_mut(width).enumerate() {
            let before = if y > radius {
                row(y - radius - 1)
            } else {
                &empty
            };
            for ((sum, next), last) in sums.iter_mut().zip(row(y + radius)).zip(before) {
                *sum = *sum + wide(next) - wide(last);
            }
            let share = share(y, height);
            let ends = before.iter().zip(row(y + radius + 1));
            for ((value, sum), (before, after)) in target.iter_mut().zip(&sums).zip(ends) {
                let ends = (wide(before) + wide(after)) as f32;
                *value = round((*sum as f32 + ends * part) * share);
            }
        }
        std::mem::swap(&mut plane, &mut result);
    }
    plane
}

/// Where `edits` take the pixels of a picture of this size.
pub fn placement((width, height): (u32, u32), edits: &[Edit]) -> Placement {
    Placement::new(|mut point| {
        let mut size = (width, height);
        for edit in edits {
            let (x, y) = point;
            let (w, h) = (size.0 as f32, size.1 as f32);
            let next = dimensions(size.0, size.1, std::slice::from_ref(edit));
            point = match edit {
                Edit::Rotate => (h - y, x),
                Edit::FlipH => (w - x, y),
                Edit::FlipV => (x, h - y),
                Edit::Crop {
                    x: left,
                    y: top,
                    w,
                    h,
                } => {
                    let (left, top, ..) = crop_bounds(size.0, size.1, *left, *top, *w, *h);
                    (x - left as f32, y - top as f32)
                }
                Edit::Straighten { degrees } => {
                    let (sin, cos) = degrees.to_radians().sin_cos();
                    let (x, y) = (x - w / 2., y - h / 2.);
                    (
                        x * cos - y * sin + next.0 as f32 / 2.,
                        x * sin + y * cos + next.1 as f32 / 2.,
                    )
                }
                Edit::Adjust(_) | Edit::Draw(_) => point,
            };
            size = next;
        }
        point
    })
}

/// A JPEG file, and whether `exif` fit in it.
pub fn jpeg(
    image: &image::RgbImage,
    quality: u8,
    exif: Option<&[u8]>,
) -> Result<(Vec<u8>, bool), String> {
    let mut bytes = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality);
    let fits = exif.is_none_or(|exif| exif.len() <= JPEG_EXIF_LIMIT);
    if let Some(exif) = exif.filter(|_| fits) {
        encoder
            .set_exif_metadata(exif.to_vec())
            .map_err(|e| e.to_string())?;
    }
    image
        .write_with_encoder(encoder)
        .map_err(|e| e.to_string())?;
    Ok((bytes, fits))
}

/// Writes a new file, and never over an existing one.
pub fn create(destination: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .map_err(|e| {
            crate::say!(
                "無法儲存（請使用未存在的新檔名）：{e}",
                "Unable to save (use a new file name): {e}"
            )
        })?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}

/// Returns whether `exif` fit in the file.
pub fn save_copy(
    image: RgbaImage,
    destination: &Path,
    exif: Option<&[u8]>,
) -> Result<bool, String> {
    let extension = destination
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let (bytes, exif_fits) = match extension.as_str() {
        "png" => {
            let mut bytes = Cursor::new(Vec::new());
            let mut encoder = image::codecs::png::PngEncoder::new(&mut bytes);
            if let Some(exif) = exif {
                encoder
                    .set_exif_metadata(exif.to_vec())
                    .map_err(|e| e.to_string())?;
            }
            image
                .write_with_encoder(encoder)
                .map_err(|e| e.to_string())?;
            (bytes.into_inner(), true)
        }
        "jpg" | "jpeg" => {
            let rgb = image::DynamicImage::ImageRgba8(image).to_rgb8();
            jpeg(&rgb, JPEG_QUALITY, exif)?
        }
        _ => {
            return Err(crate::lang::tr(
                "請使用 .png、.jpg 或 .jpeg 副檔名",
                "Use the extension .png, .jpg or .jpeg",
            )
            .into());
        }
    };
    create(destination, &bytes)?;
    Ok(exif_fits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    #[test]
    fn placement_follows_what_the_edits_do_to_a_mark() {
        let mut source = RgbaImage::from_pixel(400, 200, image::Rgba([255, 255, 255, 255]));
        for (x, y) in (0..10).flat_map(|x| (0..10).map(move |y| (x, y))) {
            source.put_pixel(120 + x, 80 + y, image::Rgba([0, 0, 0, 255]));
        }
        let edits = [
            Edit::Rotate,
            Edit::FlipH,
            Edit::Straighten { degrees: 7. },
            Edit::Crop {
                x: 0.1,
                y: 0.1,
                w: 0.8,
                h: 0.8,
            },
            Edit::FlipV,
        ];
        let result = render(&source, &edits).unwrap();
        let placement = placement((400, 200), &edits);
        let (mut sum, mut count) = ((0., 0.), 0.);
        for (x, y, pixel) in result.enumerate_pixels() {
            let ink = 255. - f32::from(pixel[0]);
            sum = (
                sum.0 + (x as f32 + 0.5) * ink,
                sum.1 + (y as f32 + 0.5) * ink,
            );
            count += ink;
        }
        let middle = placement.forward((125., 85.));
        assert!((sum.0 / count - middle.0).abs() < 1., "{middle:?}");
        assert!((sum.1 / count - middle.1).abs() < 1., "{middle:?}");
        let back = placement.back(middle);
        assert!((back.0 - 125.).abs() < 0.1 && (back.1 - 85.).abs() < 0.1);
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
            &[Edit::Adjust(Adjustment {
                saturation: 0.,
                ..Default::default()
            })],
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
    fn adjusted_export_preserves_pixels_and_rejects_existing_files() {
        let source = RgbaImage::from_pixel(100, 80, Rgba([80, 100, 120, 128]));
        let output = render(
            &source,
            &[
                Edit::Rotate,
                Edit::Adjust(Adjustment {
                    brightness: 10,
                    ..Default::default()
                }),
            ],
        )
        .unwrap();
        assert_eq!(output.dimensions(), (80, 100));
        assert_eq!(output.get_pixel(0, 0).0, [106, 126, 146, 128]);
        let folder = std::path::PathBuf::from("test-output");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("export-{}.png", std::process::id()));
        save_copy(output.clone(), &path, None).unwrap();
        assert_eq!(image::open(&path).unwrap().to_rgba8(), output);
        assert!(save_copy(source, &path, None).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn straightening_turns_clockwise_and_leaves_no_empty_corners() {
        // White above a level black line that a turned camera made fall to the right.
        let tilt = 5_f32.to_radians().tan();
        let source = RgbaImage::from_fn(600, 400, |x, y| {
            let above = (y as f32 - 200.) < (x as f32 - 300.) * tilt;
            Rgba(if above { [255; 4] } else { [0, 0, 0, 255] })
        });
        let edit = Edit::Straighten { degrees: -5. };
        let level = render(&source, std::slice::from_ref(&edit)).unwrap();
        assert_eq!(level.dimensions(), dimensions(600, 400, &[edit]));
        let (width, height) = level.dimensions();
        assert!(width < 600 && height < 400);
        assert!((width as f32 / height as f32 - 1.5).abs() < 0.01);
        for x in 0..width {
            assert_eq!(level.get_pixel(x, height / 2 - 3).0, [255; 4], "{x}");
            assert_eq!(level.get_pixel(x, height / 2 + 3).0, [0, 0, 0, 255], "{x}");
        }
        let kept = render(&source, &[Edit::Straighten { degrees: 0. }]).unwrap();
        assert_eq!(kept, source);
        let sliver = RgbaImage::new(1, 300);
        render(&sliver, &[Edit::Straighten { degrees: 15. }]).unwrap();
    }

    #[test]
    fn warmth_trades_blue_for_red_and_keeps_gray_brightness() {
        let source = RgbaImage::from_pixel(1, 1, Rgba([120, 120, 120, 200]));
        let shifted = |warmth| {
            let edit = Edit::Adjust(Adjustment {
                warmth,
                ..Default::default()
            });
            render(&source, &[edit]).unwrap().get_pixel(0, 0).0
        };
        assert_eq!(shifted(0.), [120, 120, 120, 200]);
        let (warm, cool) = (shifted(100.), shifted(-100.));
        assert!(warm[0] > 140 && warm[2] < 95, "{warm:?}");
        assert!(cool[0] < 95 && cool[2] > 140, "{cool:?}");
        for [red, green, blue, _] in [warm, cool] {
            let luma =
                f32::from(red) * 0.2126 + f32::from(green) * 0.7152 + f32::from(blue) * 0.0722;
            assert!((luma - 120.).abs() < 1.5, "{luma}");
        }
    }

    #[test]
    fn shadows_and_highlights_keep_the_order_of_tones() {
        let ramp = RgbaImage::from_fn(256, 1, |x, _| Rgba([x as u8, x as u8, x as u8, 255]));
        let toned = |shadows, highlights| {
            let edit = Edit::Adjust(Adjustment {
                shadows,
                highlights,
                ..Default::default()
            });
            let image = render(&ramp, &[edit]).unwrap();
            image.pixels().map(|pixel| pixel[0]).collect::<Vec<_>>()
        };
        for shadows in [-100., 0., 100.] {
            for highlights in [-100., 0., 100.] {
                let tones = toned(shadows, highlights);
                assert!(tones.is_sorted(), "{shadows} {highlights}: {tones:?}");
                assert_eq!((tones[0], tones[255]), (0, 255));
            }
        }
        let (open, kept) = (toned(100., 0.), toned(0., -100.));
        assert!(
            open[60] > 95 && open[230] < 236,
            "{} {}",
            open[60],
            open[230]
        );
        assert!(
            kept[200] < 170 && kept[25] > 18,
            "{} {}",
            kept[200],
            kept[25]
        );
    }

    #[test]
    fn strong_combinations_keep_order_and_color_detail() {
        let shown = |pixel: [u8; 3], adjustment: Adjustment| {
            let image = RgbaImage::from_pixel(1, 1, Rgba([pixel[0], pixel[1], pixel[2], 255]));
            let image = render(&image, &[Edit::Adjust(adjustment)]).unwrap();
            image.get_pixel(0, 0).0
        };
        for warmth in [-100., 0., 100.] {
            for (shadows, highlights) in [(100., -100.), (-100., 100.), (100., 100.)] {
                for (brightness, contrast, saturation) in [
                    (-80, 40., 200.),
                    (0, 0., 200.),
                    (0, 100., 0.),
                    (60, -50., 150.),
                ] {
                    let mut last = [0; 4];
                    for value in 0..=255 {
                        let now = shown(
                            [value; 3],
                            Adjustment {
                                brightness,
                                contrast,
                                saturation,
                                warmth,
                                shadows,
                                highlights,
                                ..Default::default()
                            },
                        );
                        assert!(
                            (0..3).all(|i| now[i] >= last[i]),
                            "{value}: {last:?} {now:?}"
                        );
                        last = now;
                    }
                }
            }
        }
        let open = Adjustment {
            shadows: 100.,
            ..Default::default()
        };
        let blues = [110, 150, 200, 255].map(|blue| shown([20, 60, blue], open)[2]);
        assert!(
            blues.windows(2).all(|pair| pair[0] + 10 < pair[1]),
            "{blues:?}"
        );
    }

    #[test]
    fn sharpening_leaves_flat_translucent_areas_alone() {
        for alpha in [10, 40, 128, 254] {
            let source = RgbaImage::from_pixel(30, 20, Rgba([201, 150, 99, alpha]));
            let edit = Edit::Adjust(Adjustment {
                sharpness: 100.,
                ..Default::default()
            });
            assert_eq!(render(&source, &[edit]).unwrap(), source, "{alpha}");
        }
    }

    #[test]
    fn sharpening_strengthens_edges_alone() {
        let source = RgbaImage::from_fn(60, 20, |x, _| {
            let value = if x < 30 { 90 } else { 160 };
            Rgba([value, value, value, 255])
        });
        let edit = Edit::Adjust(Adjustment {
            sharpness: 80.,
            ..Default::default()
        });
        let sharp = render(&source, &[edit]).unwrap();
        assert_eq!(sharp.get_pixel(5, 10), source.get_pixel(5, 10));
        assert!(sharp.get_pixel(29, 10)[0] < 80 && sharp.get_pixel(30, 10)[0] > 170);
    }

    #[test]
    fn the_quick_smoothing_matches_the_general_one() {
        for (width, height, radius) in [(40, 30, 1), (40, 30, 4), (3, 50, 6), (50, 2, 6)] {
            let source = RgbaImage::from_fn(width, height, |x, y| {
                let value = ((x * 37 + y * y * 11) % 256) as u8;
                Rgba([value, value, value, 255])
            });
            let plane = source.pixels().map(|pixel| u16::from(pixel[0]) * 256);
            let quick = smooth(plane.collect(), width as usize, radius as f32);
            let mut general = source.clone();
            annotate::blur(&mut general, radius);
            for (quick, general) in quick.iter().zip(general.pixels()) {
                let apart = f32::from(*quick) / 256. - f32::from(general[0]);
                assert!(apart.abs() < 1.5, "{width}x{height} {radius}: {apart}");
            }
        }
    }

    #[test]
    fn a_fraction_of_the_radius_smooths_in_between() {
        let mut plane = vec![0_u16; 21 * 21];
        plane[10 * 21 + 10] = 60000;
        let peak = |radius| smooth(plane.clone(), 21, radius)[10 * 21 + 10];
        let peaks = [1., 1.25, 1.5, 1.75, 2.].map(peak);
        assert!(
            peaks.windows(2).all(|pair| pair[0] > pair[1] + 100),
            "{peaks:?}"
        );
        let flat = smooth(vec![40000; 7 * 3], 7, 1.6);
        assert!(
            flat.iter().all(|value| value.abs_diff(40000) < 2),
            "{flat:?}"
        );
    }

    #[test]
    fn automatic_tone_stretches_flat_photos_and_leaves_full_ones() {
        let ramp = |low: u32, high: u32| {
            let image = RgbaImage::from_fn(256, 4, |x, _| {
                let value = (low + x * (high - low) / 255) as u8;
                Rgba([value, value, value, 255])
            });
            let (brightness, contrast) = auto_tone(image.as_raw());
            let edit = Edit::Adjust(Adjustment {
                brightness,
                contrast,
                ..Default::default()
            });
            let result = render(&image, &[edit]).unwrap();
            let ends = (result.get_pixel(2, 0)[0], result.get_pixel(253, 0)[0]);
            (brightness, contrast, ends)
        };
        assert_eq!(ramp(0, 255).0, 0);
        assert_eq!(ramp(0, 255).1, 0.);
        let (_, contrast, (dark, light)) = ramp(60, 220);
        assert!(contrast > 15. && dark < 15 && light > 240, "{dark} {light}");
        // A night photo stays dark rather than turning gray.
        let (_, _, (dark, light)) = ramp(0, 90);
        assert!(dark < 15 && light < 170, "{dark} {light}");
        assert_eq!(auto_tone(&[10, 10, 10, 255]), (0, 0.));
        assert_eq!(auto_tone(&[]), (0, 0.));
    }

    #[test]
    fn jpeg_copies_keep_fine_detail() {
        let detailed = RgbaImage::from_fn(256, 256, |x, y| {
            let value = ((x * 37 + y * 91) % 251) as u8;
            image::Rgba([value, value.wrapping_mul(3), 255 - value, 255])
        });
        let path = std::path::PathBuf::from("test-output")
            .join(format!("quality-{}.jpg", std::process::id()));
        std::fs::create_dir_all("test-output").unwrap();
        save_copy(detailed.clone(), &path, None).unwrap();
        let saved = image::open(&path).unwrap().to_rgb8();
        std::fs::remove_file(&path).unwrap();
        let mut standard = Vec::new();
        image::DynamicImage::ImageRgba8(detailed.clone())
            .to_rgb8()
            .write_to(&mut Cursor::new(&mut standard), image::ImageFormat::Jpeg)
            .unwrap();
        let standard = image::load_from_memory(&standard).unwrap().to_rgb8();
        let error = |image: &image::RgbImage| -> u64 {
            image
                .pixels()
                .zip(detailed.pixels())
                .flat_map(|(a, b)| (0..3).map(move |i| u64::from(a[i].abs_diff(b[i]))))
                .sum()
        };
        assert!(error(&saved) * 2 < error(&standard));
    }

    #[test]
    fn a_faded_shape_lets_the_photo_through_and_leaves_the_others() {
        let source = RgbaImage::from_pixel(100, 100, Rgba([255, 255, 255, 255]));
        let cover = |left: f32| {
            Edit::Draw(Shape::Mosaic {
                from: (left, 0.2),
                to: (left + 0.2, 0.8),
                cover: annotate::Cover {
                    style: annotate::Style::Solid,
                    grain: 0.03,
                    color: [0, 0, 0],
                },
            })
        };
        let edits = [cover(0.1), cover(0.6)];
        let faded = render_fading(&source, &edits, &[1]).unwrap();
        assert_eq!(faded.get_pixel(20, 50).0, [0, 0, 0, 255]);
        assert_eq!(faded.get_pixel(70, 50).0, [166, 166, 166, 255]);
        assert_eq!(faded.get_pixel(50, 50).0, [255, 255, 255, 255]);
        let saved = render(&source, &edits).unwrap();
        assert_eq!(saved.get_pixel(70, 50).0, [0, 0, 0, 255]);
    }
}
