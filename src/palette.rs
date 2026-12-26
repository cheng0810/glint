//! What the color panel of the editor offers: the main colors of the photo, and the colors kept in
//! `colors.txt`. Nothing here runs before the panel is opened.
use crate::{AppWindow, window_state::settings_file};
use slint::{Color, ComponentHandle, Model, Rgba8Pixel};
use std::rc::Rc;

/// How many colors are kept. A new one takes the place of the oldest.
const KEPT: usize = 8;
/// How many colors of the photo are offered.
const FOUND: usize = 7;

/// A color as six hexadecimal digits, with or without `#` before them.
fn parse(text: &str) -> Option<Color> {
    let digits = text.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    if digits.len() != 6 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some(Color::from_argb_encoded(0xff00_0000 | value))
}

fn name(color: Color) -> String {
    format!("{:06X}", color.as_argb_encoded() & 0x00ff_ffff)
}

/// The color of a picture at a share of its size.
pub(crate) fn color_at(photo: &slint::Image, place: (f32, f32)) -> Option<Color> {
    let photo = photo.to_rgba8()?;
    let at = |part: f32, length: u32| ((part * length as f32) as u32).min(length.saturating_sub(1));
    let (x, y) = (at(place.0, photo.width()), at(place.1, photo.height()));
    let pixel = photo
        .as_slice()
        .get(y as usize * photo.width() as usize + x as usize)?;
    Some(Color::from_rgb_u8(pixel.r, pixel.g, pixel.b))
}

/// Colors that stand for a picture, strong ones first and none like another.
fn main_colors(pixels: &[Rgba8Pixel], width: usize) -> Vec<Color> {
    const ACROSS: usize = 128;
    if width == 0 || pixels.is_empty() {
        return Vec::new();
    }
    let step = (width.max(pixels.len() / width) / ACROSS).max(1);
    // Similar pixels share a bucket of 32 levels a side.
    let mut buckets = std::collections::BTreeMap::<usize, (u32, [u32; 3])>::new();
    let mut seen = 0;
    for row in pixels.chunks(width).step_by(step) {
        for pixel in row.iter().step_by(step).filter(|pixel| pixel.a > 127) {
            let parts = [pixel.r, pixel.g, pixel.b];
            let key = parts
                .iter()
                .fold(0, |key, part| key * 8 + usize::from(part / 32));
            let (count, sums) = buckets.entry(key).or_default();
            *count += 1;
            for (sum, part) in sums.iter_mut().zip(parts) {
                *sum += u32::from(part);
            }
            seen += 1;
        }
    }
    // Thin lines and specks do not stand for a picture.
    let mut found: Vec<(f32, [i32; 3])> = buckets
        .into_values()
        .filter(|(count, _)| count * 80 >= seen)
        .map(|(count, sums)| {
            let color = sums.map(|sum| (sum / count) as i32);
            let strongest = color.into_iter().max().unwrap_or(0);
            let spread = (strongest - color.into_iter().min().unwrap_or(0)) as f32;
            let share = count as f32 / seen as f32;
            ((spread + 24.) * share.powf(0.25), color)
        })
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut chosen: Vec<[i32; 3]> = Vec::new();
    for (_, color) in found {
        let apart = |other: &[i32; 3]| {
            let far = color.iter().zip(other).map(|(a, b)| (a - b).abs());
            far.sum::<i32>() >= 90
        };
        if chosen.len() < FOUND && chosen.iter().all(apart) {
            chosen.push(color);
        }
    }
    chosen
        .into_iter()
        .map(|[red, green, blue]| Color::from_rgb_u8(red as u8, green as u8, blue as u8))
        .collect()
}

/// The kept colors with one more in front.
fn kept_with(color: Color, others: impl Iterator<Item = Color>) -> Vec<Color> {
    std::iter::once(color)
        .chain(others.filter(|other| *other != color))
        .take(KEPT)
        .collect()
}

fn read_kept(text: &str) -> Vec<Color> {
    text.lines().filter_map(parse).take(KEPT).collect()
}

/// The kept colors as they are now, which another window may have changed.
fn stored(ui: &AppWindow) -> Vec<Color> {
    settings_file("colors.txt")
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map_or_else(
            || ui.get_saved_colors().iter().collect(),
            |text| read_kept(&text),
        )
}

fn keep(ui: &AppWindow, colors: Vec<Color>) {
    if let Some(file) = settings_file("colors.txt") {
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let lines: String = colors.iter().map(|color| name(*color) + "\n").collect();
        let _ = std::fs::write(file, lines);
    }
    ui.set_saved_colors(Rc::new(slint::VecModel::from(colors)).into());
}

pub(crate) fn install(ui: &AppWindow) {
    ui.on_color_name(|color| name(color).into());
    ui.on_parse_color(|text| parse(&text).unwrap_or_default());
    ui.on_color_at(|photo, x, y| color_at(&photo, (x, y)).unwrap_or_default());
    let weak = ui.as_weak();
    ui.on_palette_opened(move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        ui.set_saved_colors(Rc::new(slint::VecModel::from(stored(&ui))).into());
        // Without what was drawn on it.
        let colors = ui
            .get_comparison_photo()
            .to_rgba8()
            .map_or_else(Vec::new, |photo| {
                main_colors(photo.as_slice(), photo.width() as usize)
            });
        ui.set_photo_colors(Rc::new(slint::VecModel::from(colors)).into());
    });
    let weak = ui.as_weak();
    ui.on_save_color(move |color| {
        if let Some(ui) = weak.upgrade() {
            keep(&ui, kept_with(color, stored(&ui).into_iter()));
        }
    });
    let weak = ui.as_weak();
    ui.on_forget_color(move |color| {
        if let Some(ui) = weak.upgrade() {
            let colors = stored(&ui).into_iter();
            keep(&ui, colors.filter(|other| *other != color).collect());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_codes_need_six_digits() {
        let color = Color::from_rgb_u8(0x12, 0xab, 0x34);
        for text in ["12ab34", "#12AB34", " 12Ab34 "] {
            assert_eq!(parse(text), Some(color));
        }
        for text in ["", "#", "12ab3", "12ab345", "+2ab34", "gg0000", "紅色"] {
            assert_eq!(parse(text), None, "{text}");
        }
        assert_eq!(name(color), "12AB34");
    }

    #[test]
    fn kept_colors_are_read_back_and_the_oldest_leaves() {
        let shade = |value| Color::from_rgb_u8(value, 0, 0);
        assert_eq!(
            read_kept("0A0000\r\nnonsense\n#0b0000\n"),
            [shade(10), shade(11)]
        );
        let mut kept = Vec::new();
        for value in 0..10 {
            kept = kept_with(shade(value), kept.into_iter());
        }
        assert_eq!(kept, (2..10).rev().map(shade).collect::<Vec<_>>());
        let again = kept_with(shade(5), kept.into_iter());
        assert_eq!((again.len(), again[0]), (KEPT, shade(5)));
    }

    #[test]
    fn main_colors_stand_for_large_parts_only() {
        let (width, height) = (400, 300);
        let mut pixels = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let color = match (x, y) {
                    (_, 150) => (0, 255, 0),
                    (0..100, _) => (230, 40, 30),
                    (100..200, _) => (40, 60, 200),
                    _ => (128, 130, 132),
                };
                pixels.push(Rgba8Pixel::new(color.0, color.1, color.2, 255));
            }
        }
        let found = main_colors(&pixels, width);
        assert_eq!(found.len(), 3, "{found:?}");
        assert_eq!(found[2], Color::from_rgb_u8(128, 130, 132));
        assert!(main_colors(&[], 0).is_empty());
        let clear = vec![Rgba8Pixel::new(9, 9, 9, 0); 16];
        assert!(main_colors(&clear, 4).is_empty());
    }
}
