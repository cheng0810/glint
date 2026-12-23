//! Photo operations are used only after entering the editor. History stores commands,
//! not full-resolution image copies. Preview and export use the same operations.
use image::{ImageEncoder, RgbaImage};
use std::{
    io::{Cursor, Write},
    path::Path,
};

/// High enough that saving a copy does not visibly soften a photo.
const JPEG_QUALITY: u8 = 92;
/// A JPEG segment's 16-bit length also counts itself and the `Exif\0\0` header.
const JPEG_EXIF_LIMIT: usize = u16::MAX as usize - 8;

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
    let mut image = source.clone();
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
        }
    }
    Ok(image)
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
        .map_err(|e| format!("無法另存（請使用未存在的新檔名）：{e}"))?;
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
        _ => return Err("請使用 .png、.jpg 或 .jpeg 副檔名".into()),
    };
    create(destination, &bytes)?;
    Ok(exif_fits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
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
    fn adjusted_export_preserves_pixels_and_rejects_existing_files() {
        let source = RgbaImage::from_pixel(100, 80, Rgba([80, 100, 120, 128]));
        let output = render(
            &source,
            &[
                Edit::Rotate,
                Edit::Adjust {
                    brightness: 10,
                    contrast: 0.,
                    saturation: 100.,
                },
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
}
