//! A smaller JPEG of the photo on screen, for sending to someone.
use crate::{AppWindow, Event, Events, State, editing, exif_copy};
use image::{DynamicImage, Rgb, RgbImage, RgbaImage, imageops};
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

/// Lower than for an edited copy, because the point is a small file.
pub(crate) const QUALITY: u8 = 85;

/// The photo as it is shown, on white where it is transparent.
pub(crate) fn upright(image: &RgbaImage, turns: i32) -> RgbImage {
    let flat = RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let pixel = image.get_pixel(x, y);
        let alpha = u32::from(pixel[3]);
        let mix = |value: u8| ((u32::from(value) * alpha + 255 * (255 - alpha)) / 255) as u8;
        Rgb([mix(pixel[0]), mix(pixel[1]), mix(pixel[2])])
    });
    turn(flat, turns)
}

/// The same for a photo that was just decoded.
pub(crate) fn flat(image: DynamicImage, turns: i32) -> RgbImage {
    if image.color().has_alpha() {
        upright(&image.into_rgba8(), turns)
    } else {
        turn(image.into_rgb8(), turns)
    }
}

fn turn(image: RgbImage, turns: i32) -> RgbImage {
    match turns {
        1 => imageops::rotate90(&image),
        2 => imageops::rotate180(&image),
        3 => imageops::rotate270(&image),
        _ => image,
    }
}

/// Shrinks to `longest` pixels on the longer side. Zero keeps the size, and nothing is enlarged.
pub(crate) fn fit(image: RgbImage, longest: u32) -> RgbImage {
    let (width, height) = image.dimensions();
    let side = width.max(height);
    if longest == 0 || side <= longest {
        return image;
    }
    let scale = |length: u32| {
        let scaled = u64::from(length) * u64::from(longest) + u64::from(side) / 2;
        ((scaled / u64::from(side)) as u32).max(1)
    };
    shrink(&image, scale(width), scale(height))
}

/// Which source pixels make up each target pixel: the first one, and the weight of each.
fn lanczos3(from: u32, to: u32) -> Vec<(usize, Vec<f32>)> {
    let sinc = |x: f32| {
        let x = x * std::f32::consts::PI;
        if x == 0. { 1. } else { x.sin() / x }
    };
    let ratio = from as f32 / to as f32;
    let reach = 3. * ratio;
    (0..to)
        .map(|target| {
            let center = (target as f32 + 0.5) * ratio;
            let first = (center - reach).floor().clamp(0., from as f32 - 1.) as usize;
            let end = (center + reach)
                .ceil()
                .clamp(first as f32 + 1., from as f32) as usize;
            let mut weights: Vec<_> = (first..end)
                .map(|source| {
                    let x = (source as f32 + 0.5 - center) / ratio;
                    if x.abs() < 3. {
                        sinc(x) * sinc(x / 3.)
                    } else {
                        0.
                    }
                })
                .collect();
            let sum: f32 = weights.iter().sum();
            weights.iter_mut().for_each(|weight| *weight /= sum);
            (first, weights)
        })
        .collect()
}

/// The result of `imageops::resize` with Lanczos3, which takes seconds for a camera photo. Whole
/// source rows are added up here, which the compiler turns into vector instructions.
fn shrink(image: &RgbImage, width: u32, height: u32) -> RgbImage {
    let stride = image.width() as usize * 3;
    let columns = lanczos3(image.width(), width);
    let mut small = RgbImage::new(width, height);
    let mut sums = vec![0_f32; stride];
    let rows = small.chunks_exact_mut(width as usize * 3);
    for (row, (top, weights)) in rows.zip(lanczos3(image.height(), height)) {
        sums.fill(0.);
        let sources = image.as_raw()[top * stride..].chunks_exact(stride);
        for (source, weight) in sources.zip(weights) {
            for (sum, value) in sums.iter_mut().zip(source) {
                *sum += f32::from(*value) * weight;
            }
        }
        for (pixel, (left, weights)) in row.chunks_exact_mut(3).zip(&columns) {
            let mut color = [0_f32; 3];
            for (source, weight) in sums[left * 3..].chunks_exact(3).zip(weights) {
                for (sum, value) in color.iter_mut().zip(source) {
                    *sum += value * weight;
                }
            }
            for (value, sum) in pixel.iter_mut().zip(color) {
                *value = sum.round() as u8;
            }
        }
    }
    small
}

/// A name that is still free, so accepting it never asks about replacing a file.
fn suggested(source: &Path, longest: u32) -> String {
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    let base = match longest {
        0 => format!("{stem}-share"),
        side => format!("{stem}-{side}"),
    };
    let folder = source.parent().unwrap_or(Path::new("."));
    (1..)
        .map(|number| match number {
            1 => format!("{base}.jpg"),
            _ => format!("{base} ({number}).jpg"),
        })
        .find(|name| !folder.join(name).exists())
        .unwrap_or_default()
}

fn choose(source: &Path, longest: u32) -> Option<PathBuf> {
    let name = suggested(source, longest);
    #[cfg(feature = "self-test")]
    if std::env::var_os("GLINT_SELF_TEST").is_some() {
        return Some(source.with_file_name(name));
    }
    rfd::FileDialog::new()
        .set_title(crate::lang::tr("分享較小的副本", "Share a smaller copy"))
        .set_directory(crate::photo_info::display_path(
            source.parent().unwrap_or(Path::new(".")),
        ))
        .set_file_name(name)
        .add_filter("JPEG", &["jpg", "jpeg"])
        .save_file()
}

fn save(
    image: &RgbaImage,
    turns: i32,
    source: &Path,
    target: &Path,
    longest: u32,
    without_location: bool,
) -> Result<bool, String> {
    let exif = if without_location {
        exif_copy::read_without_location(source)
    } else {
        exif_copy::read(source)
    };
    let small = fit(upright(image, turns), longest);
    let block = exif.as_ref().ok().and_then(Option::as_deref);
    let (bytes, fits) = editing::jpeg(&small, QUALITY, block)?;
    editing::create(target, &bytes)?;
    Ok(fits && exif.is_ok())
}

/// Asks where to save, then writes the copy off the UI thread.
pub(crate) fn start(
    ui: &AppWindow,
    state: &State,
    tx: &Events,
    longest: u32,
    without_location: bool,
) {
    let Some(source) = state.files.get(state.index).cloned() else {
        return;
    };
    let Some(shown) = crate::detail::Shown::new(ui, &source) else {
        return;
    };
    let turns = ui.get_quarter_turns();
    let selection = state.generation.load(Ordering::Relaxed);
    let tx = tx.clone();
    ui.set_filing(true);
    std::thread::spawn(move || {
        let result = choose(&source, longest).map(|mut target| {
            let _writing = crate::filing::Writing::begin();
            let jpeg = target.extension().is_some_and(|extension| {
                extension.eq_ignore_ascii_case("jpg") || extension.eq_ignore_ascii_case("jpeg")
            });
            // The file is a JPEG whatever was typed, so its name says so.
            if !jpeg {
                target.as_mut_os_string().push(".jpg");
            }
            shown
                .whole()
                .and_then(|pixels| {
                    let bytes = pixels.as_bytes().to_vec();
                    RgbaImage::from_raw(pixels.width(), pixels.height(), bytes).ok_or_else(|| {
                        crate::lang::tr("影像資料不完整", "The image data is incomplete")
                            .to_string()
                    })
                })
                .and_then(|image| save(&image, turns, &source, &target, longest, without_location))
                .map(|exif_kept| (target, exif_kept))
        });
        let _ = tx.send(Event::Shared(selection, result));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn copies_shrink_to_the_longest_side_and_never_grow() {
        let size = |width, height, longest| fit(RgbImage::new(width, height), longest).dimensions();
        assert_eq!(size(600, 400, 160), (160, 107));
        assert_eq!(size(400, 600, 160), (107, 160));
        assert_eq!(size(100, 50, 160), (100, 50));
        assert_eq!(size(600, 400, 0), (600, 400));
        assert_eq!(size(2000, 1, 100), (100, 1));
    }

    #[test]
    fn shrinking_gives_what_the_image_crate_does() {
        let image = RgbImage::from_fn(613, 407, |x, y| {
            let edge = if (x / 7 + y / 5) % 2 == 0 { 255 } else { 0 };
            Rgb([edge, (x * 7 + y * 3) as u8, (x * y / 11) as u8])
        });
        for (width, height) in [(160, 106), (407, 270), (612, 406), (3, 1)] {
            let ours = shrink(&image, width, height);
            let theirs = imageops::resize(&image, width, height, imageops::FilterType::Lanczos3);
            assert_eq!(ours.dimensions(), theirs.dimensions());
            let apart = ours.iter().zip(theirs.iter()).map(|(a, b)| a.abs_diff(*b));
            assert!(apart.max().unwrap() <= 1, "{width} x {height}");
        }
    }

    #[test]
    fn a_turned_photo_is_saved_as_shown_and_transparency_becomes_white() {
        let mut image = RgbaImage::from_pixel(3, 2, Rgba([0, 0, 0, 0]));
        image.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        let turned = upright(&image, 1);
        assert_eq!(turned.dimensions(), (2, 3));
        assert_eq!(turned.get_pixel(1, 0), &Rgb([255, 0, 0]));
        assert_eq!(turned.get_pixel(0, 0), &Rgb([255, 255, 255]));
    }

    #[test]
    fn suggested_names_are_free() {
        let folder = std::env::temp_dir().join(format!("glint-share-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let source = folder.join("海邊.heic");
        assert_eq!(suggested(&source, 1600), "海邊-1600.jpg");
        std::fs::write(folder.join("海邊-1600.jpg"), b"").unwrap();
        assert_eq!(suggested(&source, 1600), "海邊-1600 (2).jpg");
        assert_eq!(suggested(&source, 0), "海邊-share.jpg");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
