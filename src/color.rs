//! Converts photos with an embedded color profile to sRGB, the space the display path assumes.
use image::DynamicImage;
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformExecutor, TransformOptions};
use std::sync::Arc;

type Transform = dyn TransformExecutor<u8> + Send + Sync;

/// Pixels per conversion step, so a photo never needs a second full-size buffer.
const CHUNK_PIXELS: usize = 64 * 1024;
const MAX_WORKERS: usize = 4;

fn transform(profile: &ColorProfile, layout: Layout) -> Option<Arc<Transform>> {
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
fn is_identity(transform: &Transform) -> bool {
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

fn convert_part(transform: &Transform, pixels: &mut [u8], step: usize) {
    let mut converted = vec![0; step.min(pixels.len())];
    for chunk in pixels.chunks_mut(step) {
        let output = &mut converted[..chunk.len()];
        if transform.transform(chunk, output).is_ok() {
            chunk.copy_from_slice(output);
        }
    }
}

/// Runs in parallel because the first photo waits for it.
fn convert(transform: &Transform, pixels: &mut [u8], channels: usize) {
    let step = CHUNK_PIXELS * channels;
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let steps_each = pixels
        .len()
        .div_ceil(step)
        .div_ceil(workers.min(MAX_WORKERS));
    std::thread::scope(|scope| {
        for part in pixels.chunks_mut((steps_each * step).max(step)) {
            scope.spawn(move || convert_part(transform, part, step));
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
    if image.color().has_alpha() {
        let Some(rgba) = transform(profile, Layout::Rgba) else {
            return image;
        };
        // The display path is 8-bit, so deeper photos narrow here rather than afterwards.
        let mut pixels = image.into_rgba8();
        convert(rgba.as_ref(), &mut pixels, 4);
        return DynamicImage::ImageRgba8(pixels);
    }
    let mut pixels = image.into_rgb8();
    convert(rgb.as_ref(), &mut pixels, 3);
    DynamicImage::ImageRgb8(pixels)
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
        let image = RgbImage::from_pixel(width, 1, Rgb([200, 100, 100]));
        let output = converted(image.into(), &ColorProfile::new_display_p3());
        assert_eq!(output.get_pixel(0, 0), output.get_pixel(width - 1, 0));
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
