//! Decoding photos and thumbnails into display-ready pixels.
use crate::{THUMBNAIL_HEIGHT, THUMBNAIL_WIDTH, color, formats, heic, photo_info};
use image::{DynamicImage, ImageDecoder, ImageReader, metadata::Orientation};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::{
    io::{self, BufRead, Read, Seek},
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use zune_jpeg::{
    JpegDecoder,
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
};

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

/// Pixels as stored in the file, with the profile that says what they mean and the turn they need.
type Stored = (DynamicImage, Option<moxcms::ColorProfile>, Orientation);

fn read_stored(path: &Path) -> Result<Stored, String> {
    if formats::is_heif(path) {
        let (image, profile) = heic::read(path)?;
        return Ok((image, profile, Orientation::NoTransforms));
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
    let img = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    Ok((img, profile, orientation))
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
    let (mut image, profile, orientation) = read_stored(path)?;
    image.apply_orientation(orientation);
    Ok(color::to_srgb(image, profile.as_ref()))
}

pub(crate) fn validate_rgba_dimensions((width, height): (u32, u32)) -> Result<(), String> {
    // A grayscale/RGB decode may fit the decoder budget but expand beyond it in the UI.
    let bytes = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4));
    if bytes.is_none_or(|bytes| bytes > 384 * 1024 * 1024) {
        return Err(crate::lang::tr(
            "影像轉為 RGBA 後超過 384 MiB 上限",
            "The image is over the 384 MiB limit once decoded",
        )
        .into());
    }
    Ok(())
}

/// Decodes a strip tile, or gives nothing once `stop` is set. Only JPEGs stop midway.
/// `turn` is held to read a whole file, because hard disks slow down when shared, and to decode
/// what cannot stop: such a decode could otherwise compete with the next photo several times over.
pub(crate) fn decode_thumbnail(
    path: &Path,
    stop: &AtomicBool,
    turn: &Mutex<()>,
) -> Option<Result<Pixels, String>> {
    if let Some((preview, _)) = photo_info::embedded_preview(path, THUMBNAIL_WIDTH) {
        let tile = preview.thumbnail(THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT);
        return Some(Ok(Pixels::new(tile)));
    }
    let stored = read_stored_in_turn(path, stop, turn)?;
    Some(stored.map(|(image, profile, orientation)| {
        // Shrink first: turning and converting a tile cost almost nothing, unlike the whole photo.
        let (width, height) = if orientation.to_exif() >= 5 {
            (THUMBNAIL_HEIGHT, THUMBNAIL_WIDTH)
        } else {
            (THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT)
        };
        let mut tile = image.thumbnail(width, height);
        tile.apply_orientation(orientation);
        Pixels::new(color::to_srgb(tile, profile.as_ref()))
    }))
}

/// The same as `read_image`, with `stop` and `turn` as for `decode_thumbnail`.
pub(crate) fn decode_whole(
    path: &Path,
    stop: &AtomicBool,
    turn: &Mutex<()>,
) -> Option<Result<DynamicImage, String>> {
    let stored = read_stored_in_turn(path, stop, turn)?;
    Some(stored.map(|(mut image, profile, orientation)| {
        image.apply_orientation(orientation);
        color::to_srgb(image, profile.as_ref())
    }))
}

fn read_stored_in_turn(
    path: &Path,
    stop: &AtomicBool,
    turn: &Mutex<()>,
) -> Option<Result<Stored, String>> {
    match read_stored_jpeg(path, stop, turn) {
        // A decode that was stopped midway may still give a partial image.
        Some(_) if stop.load(Ordering::Relaxed) => None,
        Some(stored) => Some(Ok(stored)),
        None => {
            let _alone = turn.lock().unwrap();
            (!stop.load(Ordering::Relaxed)).then(|| read_stored(path))
        }
    }
}

/// The same as `read_stored` for an ordinary JPEG, but able to stop. Gives nothing for the rest.
fn read_stored_jpeg(path: &Path, stop: &AtomicBool, turn: &Mutex<()>) -> Option<Stored> {
    if formats::name(path) != Some("JPEG") {
        return None;
    }
    let bytes = {
        let _alone = turn.lock().unwrap();
        read_file(path, stop)?
    };
    let (mut decoder, (width, height), orientation) = open_jpeg(&bytes, stop, ColorSpace::RGB)?;
    let mut image = image::RgbImage::new(width, height);
    decoder.decode_into(&mut image).ok()?;
    let profile = decoder.icc_profile().and_then(|icc| color::parse(&icc));
    Some((image.into(), profile, orientation))
}

/// Decodes a photo for display, or gives nothing once `stop` is set. Only JPEGs stop midway.
pub(crate) fn decode_photo(path: &Path, stop: &AtomicBool) -> Option<Result<Pixels, String>> {
    let direct = decode_jpeg(path, stop);
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    let pixels = match direct {
        Some(pixels) => Ok(pixels),
        None => read_image(path).map(Pixels::new),
    };
    Some(pixels.map(|mut pixels| {
        pixels.backdrop = Some(Box::new(backdrop(&pixels)));
        pixels
    }))
}

/// A file in memory whose reads fail once `stop` is set, which ends a decode that is under way.
struct Stoppable<'a> {
    bytes: ZCursor<&'a [u8]>,
    stop: &'a AtomicBool,
}
impl Stoppable<'_> {
    fn check(&self) -> io::Result<()> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Other.into());
        }
        Ok(())
    }
}
impl Read for Stoppable<'_> {
    #[inline(always)]
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.check()?;
        self.bytes.read(buffer)
    }
}
impl BufRead for Stoppable<'_> {
    #[inline(always)]
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.check()?;
        self.bytes.fill_buf()
    }
    #[inline(always)]
    fn consume(&mut self, count: usize) {
        self.bytes.consume(count);
    }
}
impl Seek for Stoppable<'_> {
    #[inline(always)]
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        self.bytes.seek(to)
    }
}

/// Reads a file in pieces, because a large photo on a hard disk takes longer than a key repeat.
fn read_file(path: &Path, stop: &AtomicBool) -> Option<Vec<u8>> {
    const PIECE: u64 = 1024 * 1024;
    let mut file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::with_capacity(usize::try_from(file.metadata().ok()?.len()).ok()? + 1);
    while !stop.load(Ordering::Relaxed) {
        if file.by_ref().take(PIECE).read_to_end(&mut bytes).ok()? == 0 {
            return Some(bytes);
        }
    }
    None
}

/// The camera's preview of a photo that takes long enough to decode, and the photo's size.
pub(crate) fn decode_preview(path: &Path) -> Option<(Pixels, (u32, u32))> {
    const LARGE_PHOTO: u32 = 4_000_000;
    let (preview, size) = photo_info::embedded_preview(path, THUMBNAIL_WIDTH)?;
    if size.0.saturating_mul(size.1) < LARGE_PHOTO {
        return None;
    }
    validate_rgba_dimensions(size).ok()?;
    let mut pixels = Pixels::new(preview);
    pixels.backdrop = Some(Box::new(backdrop(&pixels)));
    Some((pixels, size))
}

/// Reads the headers of an ordinary JPEG. Color models other than YCbCr are left to the image crate.
fn open_jpeg<'a>(
    bytes: &'a [u8],
    stop: &'a AtomicBool,
    output: ColorSpace,
) -> Option<(JpegDecoder<Stoppable<'a>>, (u32, u32), Orientation)> {
    let options = DecoderOptions::default()
        .set_strict_mode(false)
        .set_max_width(24000)
        .set_max_height(24000)
        .jpeg_set_out_colorspace(output);
    let bytes = ZCursor::new(bytes);
    let mut decoder = JpegDecoder::new_with_options(Stoppable { bytes, stop }, options);
    decoder.decode_headers().ok()?;
    if decoder.input_colorspace()? != ColorSpace::YCbCr {
        return None;
    }
    let (width, height) = decoder.dimensions()?;
    let size = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    validate_rgba_dimensions(size).ok()?;
    let orientation = decoder
        .exif()
        .and_then(|exif| Orientation::from_exif_chunk(exif))
        .unwrap_or(Orientation::NoTransforms);
    Some((decoder, size, orientation))
}

/// Decodes an ordinary JPEG straight into display pixels, with the same result as `read_image`.
/// Anything else, and what cannot be decoded at all, gives nothing and is left to `read_image`.
fn decode_jpeg(path: &Path, stop: &AtomicBool) -> Option<Pixels> {
    if formats::name(path) != Some("JPEG") {
        return None;
    }
    let bytes = read_file(path, stop)?;
    let (mut decoder, size, orientation) = open_jpeg(&bytes, stop, ColorSpace::RGBA)?;
    let width = size.0 as usize;
    let clockwise = match orientation {
        Orientation::NoTransforms | Orientation::Rotate180 => None,
        Orientation::Rotate90 => Some(true),
        Orientation::Rotate270 => Some(false),
        // Mirrored photos are rare.
        _ => return None,
    };
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(size.0, size.1);
    decoder.decode_into(buffer.make_mut_bytes()).ok()?;
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    // The rows missing from a cut-off file are filled without regard to alpha, or not at all.
    let pixels = buffer.make_mut_slice();
    if pixels.chunks(width).any(|row| row[width - 1].a != 255) {
        for pixel in pixels {
            pixel.a = 255;
        }
    }
    if let Some(profile) = decoder.icc_profile().and_then(|icc| color::parse(&icc)) {
        color::rgba_to_srgb(buffer.make_mut_bytes(), &profile);
    }
    if orientation == Orientation::Rotate180 {
        buffer.make_mut_slice().reverse();
    }
    if let Some(clockwise) = clockwise {
        let mut turned = SharedPixelBuffer::new(size.1, size.0);
        turn(buffer.as_slice(), turned.make_mut_slice(), width, clockwise);
        buffer = turned;
    }
    Some(Pixels {
        buffer,
        backdrop: None,
    })
}

/// Turns pixels a quarter, in tiles because walking whole columns misses the cache on every pixel.
fn turn<T: Copy>(from: &[T], to: &mut [T], width: usize, clockwise: bool) {
    const TILE: usize = 32;
    let height = from.len() / width;
    for top in (0..width).step_by(TILE) {
        for left in (0..height).step_by(TILE) {
            for y in top..(top + TILE).min(width) {
                let row = &mut to[y * height..(y + 1) * height];
                for (x, pixel) in row.iter_mut().enumerate().skip(left).take(TILE) {
                    *pixel = if clockwise {
                        from[(height - 1 - x) * width + y]
                    } else {
                        from[x * width + (width - 1 - y)]
                    };
                }
            }
        }
    }
}

/// A small blurred copy. It is sampled first, because the blur hides what averaging every pixel
/// of a large photo would add.
fn backdrop(pixels: &Pixels) -> Pixels {
    let (width, height) = (pixels.width(), pixels.height());
    let step = (width / 768).min(height / 512).max(1);
    let source = pixels.buffer.as_slice();
    let sampled = image::RgbaImage::from_fn(width / step, height / step, |x, y| {
        let pixel = source[(y * step * width + x * step) as usize];
        image::Rgba([pixel.r, pixel.g, pixel.b, pixel.a])
    });
    Pixels::new(DynamicImage::from(sampled).thumbnail(192, 128).blur(12.))
}

/// Decodes to the end, for tests.
#[cfg(test)]
pub(crate) fn decode(path: &Path, thumbnail: bool) -> Result<Pixels, String> {
    let stop = AtomicBool::new(false);
    let pixels = if thumbnail {
        decode_thumbnail(path, &stop, &Mutex::new(()))
    } else {
        decode_photo(path, &stop)
    };
    pixels.expect("nothing stops this decode")
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageEncoder, codecs::jpeg::JpegEncoder};

    fn photo(width: u32, height: u32) -> image::RgbImage {
        image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x * 5) as u8, (y * 7) as u8, (x * y) as u8])
        })
    }

    #[test]
    fn a_stopped_decode_ends_early() {
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, 90)
            .encode_image(&photo(640, 480))
            .unwrap();
        let stop = AtomicBool::new(false);
        let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
        let mut decoder = JpegDecoder::new_with_options(
            Stoppable {
                bytes: ZCursor::new(&bytes),
                stop: &stop,
            },
            options,
        );
        decoder.decode_headers().unwrap();
        stop.store(true, Ordering::Relaxed);
        let mut pixels = vec![0; 640 * 480 * 4];
        let _ = decoder.decode_into(&mut pixels);
        let last = &pixels[pixels.len() - 640 * 4..];
        assert!(
            last.chunks(4).all(|pixel| pixel == &last[..4]),
            "the rest of the photo must not be decoded"
        );
        assert!(decode_photo(Path::new("missing.jpg"), &stop).is_none());
    }

    #[test]
    fn direct_jpegs_match_the_general_decoder() {
        let folder = std::env::current_dir().unwrap().join("test-output");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("direct-{}.jpg", std::process::id()));
        let wide = moxcms::ColorProfile::new_display_p3().encode().unwrap();
        for orientation in 1..=8_u8 {
            for profile in [None, Some(&wide)] {
                let mut bytes = Vec::new();
                let mut encoder = JpegEncoder::new_with_quality(&mut bytes, 90);
                if let Some(profile) = profile {
                    encoder.set_icc_profile(profile.clone()).unwrap();
                }
                // One little-endian TIFF directory holding only the orientation.
                let mut exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
                exif.extend([orientation, 0, 0, 0, 0, 0, 0, 0]);
                encoder.set_exif_metadata(exif).unwrap();
                encoder.encode_image(&photo(101, 67)).unwrap();
                std::fs::write(&path, bytes).unwrap();
                let expected = read_image(&path).unwrap().into_rgba8();
                let direct = decode_jpeg(&path, &AtomicBool::new(false));
                assert_eq!(direct.is_some(), matches!(orientation, 1 | 3 | 6 | 8));
                let shown = direct.unwrap_or_else(|| decode(&path, false).unwrap());
                assert_eq!((shown.width(), shown.height()), expected.dimensions());
                assert!(
                    shown.buffer.as_bytes() == expected.as_raw().as_slice(),
                    "orientation {orientation}, profile {}",
                    profile.is_some()
                );
            }
        }
        for cut in [2, 3, 5] {
            let mut bytes = Vec::new();
            JpegEncoder::new_with_quality(&mut bytes, 90)
                .encode_image(&photo(101, 167))
                .unwrap();
            bytes.truncate(bytes.len() - bytes.len() / cut);
            std::fs::write(&path, bytes).unwrap();
            let expected = read_image(&path).unwrap().into_rgba8();
            let direct = decode_jpeg(&path, &AtomicBool::new(false)).unwrap();
            assert!(
                direct.buffer.as_bytes() == expected.as_raw().as_slice(),
                "cut {cut}"
            );
            assert!(expected.pixels().all(|pixel| pixel[3] == 255));
        }
        std::fs::write(&path, b"not a photo").unwrap();
        assert!(
            decode_jpeg(&path, &AtomicBool::new(false)).is_none() && decode(&path, false).is_err()
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_sampled_backdrop_looks_like_one_averaged_from_every_pixel() {
        let image = image::RgbImage::from_fn(3000, 2000, |x, y| {
            image::Rgb([
                (x / 12) as u8,
                (y / 8) as u8,
                if (x / 9) % 2 == 0 { 90 } else { 110 },
            ])
        });
        let averaged = DynamicImage::from(image.clone())
            .thumbnail(192, 128)
            .blur(12.)
            .into_rgba8();
        let sampled = backdrop(&Pixels::new(image.into()));
        assert_eq!((sampled.width(), sampled.height()), averaged.dimensions());
        for (sampled, averaged) in sampled.buffer.as_bytes().iter().zip(averaged.as_raw()) {
            assert!(sampled.abs_diff(*averaged) <= 6);
        }
    }
}
