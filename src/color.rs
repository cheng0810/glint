//! Converts photos with an embedded color profile to sRGB, the space the display path assumes.
use crate::photo_loader::{set_thread_priority, thread_priority};
use image::DynamicImage;
use moxcms::{
    ColorProfile, DataColorSpace, Layout, TransferCharacteristics, TransformExecutor,
    TransformOptions,
};
use std::sync::Arc;

type Transform<T> = dyn TransformExecutor<T> + Send + Sync;

/// Pixels per conversion step, so a photo never needs a second full-size buffer.
const CHUNK_PIXELS: usize = 64 * 1024;
const MAX_WORKERS: usize = 4;
/// Real profiles have a few dozen tags, and each one listed costs a parse.
const MAX_TAGS: u32 = 256;

/// Parses a profile from a photo, which may have been crafted to be slow to read.
pub fn parse(icc: &[u8]) -> Option<ColorProfile> {
    let tags = u32::from_be_bytes(icc.get(128..132)?.try_into().ok()?);
    if tags > MAX_TAGS {
        return None;
    }
    let profile = ColorProfile::new_from_slice(icc).ok()?;
    // PQ and HLG need tone mapping, without which a plain conversion is far too dark.
    let hdr = profile.cicp.is_some_and(|cicp| {
        matches!(
            cicp.transfer_characteristics,
            TransferCharacteristics::Smpte2084 | TransferCharacteristics::Hlg
        )
    });
    (!hdr).then_some(profile)
}

fn transform(profile: &ColorProfile, layout: Layout) -> Option<Arc<Transform<u8>>> {
    profile
        .create_transform_8bit(
            layout,
            &ColorProfile::new_srgb(),
            layout,
            TransformOptions::default(),
        )
        .ok()
}

/// Profiles describing sRGB come in many variants, so compare what they do, not their bytes.
fn is_identity(transform: &Transform<u8>) -> bool {
    const STEPS: [u8; 9] = [0, 32, 64, 96, 128, 160, 192, 224, 255];
    let mut samples = Vec::with_capacity(STEPS.len().pow(3) * 3);
    for red in STEPS {
        for green in STEPS {
            for blue in STEPS {
                samples.extend([red, green, blue]);
            }
        }
    }
    let mut converted = vec![0; samples.len()];
    transform.transform(&samples, &mut converted).is_ok()
        && samples
            .iter()
            .zip(&converted)
            .all(|(before, after)| before.abs_diff(*after) <= 1)
}

fn convert_part<T: Copy + Default>(transform: &Transform<T>, pixels: &mut [T], step: usize) {
    let mut converted = vec![T::default(); step.min(pixels.len())];
    for chunk in pixels.chunks_mut(step) {
        let output = &mut converted[..chunk.len()];
        if transform.transform(chunk, output).is_ok() {
            chunk.copy_from_slice(output);
        }
    }
}

/// Runs in parallel because the first photo waits for it.
fn convert<T: Copy + Default + Send>(transform: &Transform<T>, pixels: &mut [T], channels: usize) {
    let step = CHUNK_PIXELS * channels;
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let steps_each = pixels
        .len()
        .div_ceil(step)
        .div_ceil(workers.min(MAX_WORKERS));
    let part = (steps_each * step).max(step);
    if pixels.len() <= part {
        convert_part(transform, pixels, step);
        return;
    }
    // New threads start at normal priority, which would let prefetching outrank the UI.
    let priority = thread_priority();
    std::thread::scope(|scope| {
        for pixels in pixels.chunks_mut(part) {
            scope.spawn(move || {
                set_thread_priority(priority);
                convert_part(transform, pixels, step);
            });
        }
    });
}

/// A profile that cannot be used leaves the photo as decoded: it is still worth showing.
pub fn to_srgb(image: DynamicImage, profile: Option<&ColorProfile>) -> DynamicImage {
    let Some(profile) = profile.filter(|p| p.color_space == DataColorSpace::Rgb) else {
        return image;
    };
    if !image.color().has_color() {
        return image;
    }
    let Some(rgb) = transform(profile, Layout::Rgb) else {
        return image;
    };
    if is_identity(rgb.as_ref()) {
        return image;
    }
    let alpha = image.color().has_alpha();
    let (layout, channels) = if alpha {
        (Layout::Rgba, 4)
    } else {
        (Layout::Rgb, 3)
    };
    // Narrowing before converting would band the shadows of linear profiles.
    if image.color().bytes_per_pixel() > channels {
        let Ok(deep) = profile.create_transform_16bit(
            layout,
            &ColorProfile::new_srgb(),
            layout,
            TransformOptions::default(),
        ) else {
            return image;
        };
        if alpha {
            let mut pixels = image.into_rgba16();
            convert(deep.as_ref(), &mut pixels, 4);
            return DynamicImage::ImageRgba16(pixels);
        }
        let mut pixels = image.into_rgb16();
        convert(deep.as_ref(), &mut pixels, 3);
        return DynamicImage::ImageRgb16(pixels);
    }
    if alpha {
        let Some(rgba) = transform(profile, Layout::Rgba) else {
            return image;
        };
        let mut pixels = image.into_rgba8();
        convert(rgba.as_ref(), &mut pixels, 4);
        return DynamicImage::ImageRgba8(pixels);
    }
    let mut pixels = image.into_rgb8();
    convert(rgb.as_ref(), &mut pixels, 3);
    DynamicImage::ImageRgb8(pixels)
}

/// Converts display pixels in place. The same rules apply as in `to_srgb`.
pub fn rgba_to_srgb(pixels: &mut [u8], profile: &ColorProfile) {
    if profile.color_space != DataColorSpace::Rgb {
        return;
    }
    let changes = transform(profile, Layout::Rgb).is_some_and(|rgb| !is_identity(rgb.as_ref()));
    if changes {
        if let Some(rgba) = transform(profile, Layout::Rgba) {
            convert(rgba.as_ref(), pixels, 4);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, Rgb32FImage, RgbImage, Rgba, Rgba32FImage, RgbaImage};

    fn tone() -> RgbImage {
        RgbImage::from_pixel(3, 2, Rgb([200, 100, 100]))
    }

    fn converted(image: DynamicImage, profile: &ColorProfile) -> RgbaImage {
        to_srgb(image, Some(profile)).into_rgba8()
    }

    #[test]
    fn wide_gamut_colors_match_their_published_conversion_matrices() {
        // Expected values were calculated by hand from each space's primaries and transfer curve.
        for (profile, expected) in [
            (ColorProfile::new_display_p3(), [215, 93, 97]),
            (ColorProfile::new_adobe_rgb(), [227, 100, 100]),
        ] {
            let pixel = *converted(tone().into(), &profile).get_pixel(0, 0);
            for (actual, expected) in pixel.0.iter().zip(expected) {
                assert!(actual.abs_diff(expected) <= 2, "{pixel:?} vs {expected}");
            }
        }
    }

    #[test]
    fn neutral_colors_stay_neutral() {
        let gray = RgbImage::from_pixel(1, 1, Rgb([128, 128, 128]));
        let pixel = *converted(gray.into(), &ColorProfile::new_display_p3()).get_pixel(0, 0);
        assert!(pixel.0[..3].iter().all(|value| value.abs_diff(128) <= 1));
    }

    #[test]
    fn srgb_and_missing_profiles_leave_pixels_untouched() {
        let original = DynamicImage::from(tone());
        let srgb = ColorProfile::new_srgb();
        assert_eq!(to_srgb(original.clone(), Some(&srgb)), original);
        assert_eq!(to_srgb(original.clone(), None), original);
    }

    #[test]
    fn alpha_is_preserved() {
        let image = RgbaImage::from_pixel(2, 2, Rgba([200, 100, 100, 77]));
        let pixel = *converted(image.into(), &ColorProfile::new_display_p3()).get_pixel(1, 1);
        assert_eq!(pixel[3], 77);
        assert!(pixel[0] > 200);
    }

    #[test]
    fn deep_photos_are_converted_too() {
        let wide = ColorProfile::new_display_p3();
        let opaque = Rgb32FImage::from_pixel(1, 1, Rgb([0.8, 0.4, 0.4]));
        let clear = Rgba32FImage::from_pixel(1, 1, Rgba([0.8, 0.4, 0.4, 0.5]));
        assert!(converted(opaque.into(), &wide).get_pixel(0, 0)[1] < 102);
        assert!(converted(clear.into(), &wide).get_pixel(0, 0)[1] < 102);
    }

    #[test]
    fn photos_larger_than_one_step_are_fully_converted() {
        let width = u32::try_from(CHUNK_PIXELS * (MAX_WORKERS + 1)).unwrap() + 1;
        let wide = ColorProfile::new_display_p3();
        let opaque = RgbImage::from_pixel(width, 1, Rgb([200, 100, 100]));
        let clear = RgbaImage::from_pixel(width, 1, Rgba([200, 100, 100, 77]));
        for output in [
            converted(opaque.into(), &wide),
            converted(clear.into(), &wide),
        ] {
            let first = output.get_pixel(0, 0).0[..3].to_vec();
            assert_ne!(first, [200, 100, 100]);
            assert!(output.pixels().all(|pixel| pixel.0[..3] == first[..]));
        }
    }

    #[test]
    fn deep_photos_convert_before_narrowing() {
        let mut linear = ColorProfile::new_srgb();
        linear.cicp = None;
        for curve in [
            &mut linear.red_trc,
            &mut linear.green_trc,
            &mut linear.blue_trc,
        ] {
            *curve = Some(moxcms::ToneReprCurve::Lut(Vec::new()));
        }
        // 0.15% linear light is near black, yet far from the 8-bit code it would narrow to.
        let shadow = image::ImageBuffer::from_pixel(1, 1, Rgb([100_u16, 100, 100]));
        let pixel = *converted(DynamicImage::ImageRgb16(shadow), &linear).get_pixel(0, 0);
        assert!((3..=7).contains(&pixel[0]), "{pixel:?}");
    }

    #[test]
    fn hdr_profiles_are_refused() {
        for profile in [
            ColorProfile::new_bt2020_pq(),
            ColorProfile::new_bt2020_hlg(),
        ] {
            assert!(parse(&profile.encode().unwrap()).is_none());
        }
    }

    #[test]
    fn profiles_listing_too_many_tags_are_refused_unread() {
        let mut icc = ColorProfile::new_display_p3().encode().unwrap();
        assert!(parse(&icc).is_some());
        icc[128..132].copy_from_slice(&(MAX_TAGS + 1).to_be_bytes());
        assert!(parse(&icc).is_none());
        assert!(parse(b"short").is_none());
    }

    #[test]
    fn grayscale_and_non_rgb_profiles_are_ignored() {
        let gray = DynamicImage::ImageLuma8(image::GrayImage::new(1, 1));
        assert_eq!(
            to_srgb(gray.clone(), Some(&ColorProfile::new_display_p3())),
            gray
        );
        let original = DynamicImage::from(tone());
        let gray_profile = ColorProfile::new_gray_with_gamma(2.2);
        assert_eq!(to_srgb(original.clone(), Some(&gray_profile)), original);
    }
}
