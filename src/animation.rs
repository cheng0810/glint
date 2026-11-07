//! Animated GIF and WebP: reading every frame, and playing them in the viewer.
use crate::{
    AppWindow, Event, Events, color,
    decode::{decode_limits, validate_rgba_dimensions},
    photo_loader,
};
use image::DynamicImage;
use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

/// Every frame of an animation, with how long each one shows.
pub(crate) type Frames = Arc<[(SharedPixelBuffer<Rgba8Pixel>, Duration)]>;

/// Bounds the frames of one animation; a larger one shows its first frame only.
const ANIMATION_BUDGET: usize = 256 * 1024 * 1024;

/// May hold an animation, which the viewer then plays after showing its first frame.
pub(crate) fn may_animate(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("gif") || extension.eq_ignore_ascii_case("webp")
        })
}

/// Playing needs at least two whole frames within the budget.
fn fits_two_frames((width, height): (u32, u32)) -> Option<()> {
    let frame = u64::from(width) * u64::from(height) * 4;
    (frame * 2 <= ANIMATION_BUDGET as u64).then_some(())
}

/// Every frame of a GIF or animated WebP, as the viewer shows it.
/// Stills, damaged or oversized animations and abandoned reads give nothing.
pub(crate) fn read_animation(
    path: &Path,
    wanted: &dyn Fn() -> bool,
) -> Option<Vec<(SharedPixelBuffer<Rgba8Pixel>, Duration)>> {
    use image::{
        AnimationDecoder, ImageDecoder,
        codecs::{gif::GifDecoder, webp::WebPDecoder},
    };
    if !may_animate(path) || !wanted() {
        return None;
    }
    let reader = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let gif = path.extension()?.eq_ignore_ascii_case("gif");
    let (frames, icc, orientation) = if gif {
        let mut decoder = GifDecoder::new(reader).ok()?;
        decoder.set_limits(decode_limits()).ok()?;
        validate_rgba_dimensions(decoder.dimensions()).ok()?;
        fits_two_frames(decoder.dimensions())?;
        let icc = decoder.icc_profile().ok().flatten();
        let orientation = decoder.orientation().ok()?;
        (decoder.into_frames(), icc, orientation)
    } else {
        let mut decoder = WebPDecoder::new(reader).ok()?;
        if !decoder.has_animation() {
            return None;
        }
        decoder.set_limits(decode_limits()).ok()?;
        validate_rgba_dimensions(decoder.dimensions()).ok()?;
        fits_two_frames(decoder.dimensions())?;
        let icc = decoder.icc_profile().ok().flatten();
        let orientation = decoder.orientation().ok()?;
        (decoder.into_frames(), icc, orientation)
    };
    let profile = icc.and_then(|icc| color::parse(&icc));
    let mut decoded = Vec::new();
    let mut bytes = 0;
    for frame in frames {
        if !wanted() {
            return None;
        }
        let frame = frame.ok()?;
        // Browsers show frames asking for 10 ms or less for 100 ms.
        let delay = Some(Duration::from(frame.delay()))
            .filter(|delay| *delay > Duration::from_millis(10))
            .unwrap_or(Duration::from_millis(100));
        let mut image = DynamicImage::ImageRgba8(frame.into_buffer());
        bytes += image.as_bytes().len();
        if bytes > ANIMATION_BUDGET {
            return None;
        }
        image.apply_orientation(orientation);
        let image = color::to_srgb(image, profile.as_ref()).into_rgba8();
        let (width, height) = image.dimensions();
        decoded.push((
            SharedPixelBuffer::clone_from_slice(image.as_raw(), width, height),
            delay,
        ));
    }
    (decoded.len() > 1).then_some(decoded)
}

/// Reads the rest of an animation after its first frame is on screen.
pub(crate) fn read_animation_later(path: PathBuf, id: u64, generation: Arc<AtomicU64>, tx: Events) {
    std::thread::spawn(move || {
        photo_loader::lower_thread_priority();
        let wanted = || generation.load(Ordering::Relaxed) == id;
        if let Some(frames) = read_animation(&path, &wanted) {
            let _ = tx.send(Event::Animation(id, frames.into()));
        }
    });
}

/// Shows the next frame in turn while the same photo stays selected outside the editor.
pub(crate) fn animate(
    ui: &AppWindow,
    frames: &Frames,
    shown: usize,
    selection: (Arc<AtomicU64>, u64),
) {
    let weak = ui.as_weak();
    let playing = Arc::downgrade(frames);
    slint::Timer::single_shot(frames[shown].1, move || {
        let (Some(ui), Some(frames)) = (weak.upgrade(), playing.upgrade()) else {
            return;
        };
        // The editor shows its own preview, and leaving it loads the photo again.
        // An emptied album keeps the frames until the next selection, but must not show them.
        if ui.get_editing() || selection.0.load(Ordering::Relaxed) != selection.1 {
            return;
        }
        let next = (shown + 1) % frames.len();
        ui.set_photo(slint::Image::from_rgba8(frames[next].0.clone()));
        animate(&ui, &frames, next, selection);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::decode;

    #[test]
    fn animations_keep_every_frame_and_stills_have_none() {
        use image::{Delay, Frame, codecs::gif::GifEncoder};
        let folder = std::env::current_dir().unwrap().join("test-output");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("animation-{}.gif", std::process::id()));
        let mut encoder = GifEncoder::new(std::fs::File::create(&path).unwrap());
        for (color, ms) in [([255, 0, 0, 255], 200), ([0, 0, 255, 255], 0)] {
            let image = image::RgbaImage::from_pixel(8, 6, image::Rgba(color));
            let delay = Delay::from_numer_denom_ms(ms, 1);
            encoder
                .encode_frame(Frame::from_parts(image, 0, 0, delay))
                .unwrap();
        }
        drop(encoder);
        let frames = read_animation(&path, &|| true).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].1, Duration::from_millis(200));
        assert_eq!(frames[1].1, Duration::from_millis(100));
        assert!(frames[1].0.as_bytes()[2] > 200);
        let first = decode(&path, false).unwrap();
        assert_eq!(frames[0].0.as_bytes(), first.buffer.as_bytes());
        assert!(read_animation(&path, &|| false).is_none());
        let still = folder.join(format!("still-{}.gif", std::process::id()));
        image::RgbaImage::from_pixel(8, 6, image::Rgba([0, 255, 0, 255]))
            .save(&still)
            .unwrap();
        assert!(read_animation(&still, &|| true).is_none());
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(still);
    }
}
