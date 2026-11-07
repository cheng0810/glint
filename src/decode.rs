//! Decoding photos and thumbnails into display-ready pixels.
use crate::{THUMBNAIL_HEIGHT, THUMBNAIL_WIDTH, color, formats, heic, photo_info};
use image::{DynamicImage, ImageDecoder, ImageReader};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::path::Path;

/// Display-ready pixels, built on worker threads so the UI thread never copies them.
#[derive(Clone)]
pub(crate) struct Pixels {
    pub(crate) buffer: SharedPixelBuffer<Rgba8Pixel>,
    pub(crate) backdrop: Option<Box<Pixels>>,
}
impl Pixels {
    pub(crate) fn new(image: DynamicImage) -> Self {
        let (width, height) = (image.width(), image.height());
        let buffer = match image {
            DynamicImage::ImageRgb8(rgb) => {
                let mut buffer = SharedPixelBuffer::new(width, height);
                for (rgba, rgb) in buffer
                    .make_mut_bytes()
                    .chunks_exact_mut(4)
                    .zip(rgb.as_raw().chunks_exact(3))
                {
                    rgba[..3].copy_from_slice(rgb);
                    rgba[3] = 255;
                }
                buffer
            }
            other => {
                SharedPixelBuffer::clone_from_slice(other.into_rgba8().as_raw(), width, height)
            }
        };
        Self {
            buffer,
            backdrop: None,
        }
    }

    pub(crate) fn width(&self) -> u32 {
        self.buffer.width()
    }

    pub(crate) fn height(&self) -> u32 {
        self.buffer.height()
    }

    pub(crate) fn into_image(self) -> slint::Image {
        slint::Image::from_rgba8(self.buffer)
    }
}

/// Pixels as stored in the file, with the profile that says what they mean.
pub(crate) fn read_stored(
    path: &Path,
) -> Result<(DynamicImage, Option<moxcms::ColorProfile>), String> {
    if formats::is_heif(path) {
        return heic::read(path);
    }
    let mut reader = ImageReader::open(path).map_err(|e| e.to_string())?;
    reader.limits(decode_limits());
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    validate_rgba_dimensions(decoder.dimensions())?;
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let profile = decoder
        .icc_profile()
        .ok()
        .flatten()
        .and_then(|icc| color::parse(&icc));
    let mut img = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    img.apply_orientation(orientation);
    Ok((img, profile))
}

/// Bounds decoding, so a damaged file cannot ask for more memory than a photo may use.
pub(crate) fn decode_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(384 * 1024 * 1024);
    limits.max_image_width = Some(24000);
    limits.max_image_height = Some(24000);
    limits
}

pub(crate) fn read_image(path: &Path) -> Result<image::DynamicImage, String> {
    let (image, profile) = read_stored(path)?;
    Ok(color::to_srgb(image, profile.as_ref()))
}

pub(crate) fn validate_rgba_dimensions((width, height): (u32, u32)) -> Result<(), String> {
    // A grayscale/RGB decode may fit the decoder budget but expand beyond it in the UI.
    let bytes = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4));
    if bytes.is_none_or(|bytes| bytes > 384 * 1024 * 1024) {
        return Err("影像轉為 RGBA 後超過 384 MiB 上限".into());
    }
    Ok(())
}

pub(crate) fn decode(path: &Path, thumbnail: bool) -> Result<Pixels, String> {
    if thumbnail {
        if let Some(preview) = photo_info::embedded_thumbnail(path, THUMBNAIL_WIDTH) {
            return Ok(Pixels::new(
                preview.thumbnail(THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT),
            ));
        }
    }
    if thumbnail {
        // Shrink first: converting a tile costs almost nothing, unlike the whole photo.
        let (img, profile) = read_stored(path)?;
        let img = img.thumbnail(THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT);
        return Ok(Pixels::new(color::to_srgb(img, profile.as_ref())));
    }
    let img = read_image(path)?;
    // Blur only a small derivative, once per decoded photo, off the UI thread.
    let backdrop = Some(Box::new(Pixels::new(img.thumbnail(192, 128).blur(12.))));
    Ok(Pixels {
        backdrop,
        ..Pixels::new(img)
    })
}
