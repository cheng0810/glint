//! Draws a photo the way Glint's window will show it, with the processor. `first_look` puts that on
//! the screen while the graphics driver loads.
use crate::{crew::Crew, decode::Pixels};
use std::sync::Mutex;

pub(crate) struct Look {
    pub(crate) pixels: Pixels,
    /// The photo's size, which a preview does not have.
    pub(crate) size: (u32, u32),
    pub(crate) preview: bool,
}

/// Where the photo lies in the window, in physical pixels. Follows `fit-for` and `canvas` in
/// `ui/main.slint`, which the GUI test compares this with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Layout {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl Layout {
    pub(crate) fn new(window: (u32, u32), scale: f32, photo: (u32, u32)) -> Self {
        let (width, height) = (window.0 as f32 / scale, window.1 as f32 / scale);
        let (photo_width, photo_height) = (photo.0.max(1) as f32, photo.1.max(1) as f32);
        let fit = ((width - 136.) / photo_width)
            .min((height - 140.) / photo_height)
            .clamp(0., 1.);
        let (photo_width, photo_height) = (photo_width * fit, photo_height * fit);
        let (canvas_top, canvas_height) = (104., height - 128.);
        Self {
            left: (width - photo_width) / 2. * scale,
            top: (canvas_top + (canvas_height - photo_height) / 2.) * scale,
            width: photo_width * scale,
            height: photo_height * scale,
        }
    }
}

type Color = [f32; 3];

fn mix(from: Color, to: Color, amount: f32) -> Color {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * amount)
}

/// The two neighboring pixels and the fraction of the way between them.
fn neighbors(at: f32, length: u32) -> (usize, usize, f32) {
    let at = (at - 0.5).max(0.);
    let last = length as usize - 1;
    let first = (at as usize).min(last);
    (first, (first + 1).min(last), at.fract())
}

/// The color between two pixels, with see-through parts showing `behind`.
fn smooth(
    pixels: &Pixels,
    (left, right, x): (usize, usize, f32),
    (top, bottom, y): (usize, usize, f32),
    behind: Color,
) -> Color {
    let width = pixels.width() as usize;
    let pixel = |x: usize, y: usize| blend(pixels, y * width + x, behind);
    mix(
        mix(pixel(left, top), pixel(right, top), x),
        mix(pixel(left, bottom), pixel(right, bottom), x),
        y,
    )
}

fn blend(pixels: &Pixels, index: usize, behind: Color) -> Color {
    let pixel = pixels.buffer.as_slice()[index];
    let color = [pixel.r.into(), pixel.g.into(), pixel.b.into()];
    if pixel.a == 255 {
        color
    } else {
        mix(behind, color, f32::from(pixel.a) / 255.)
    }
}

/// How far a point lies along a gradient at an angle in degrees, as in `@linear-gradient`.
fn along(angle: f32, (width, height): (f32, f32), (x, y): (f32, f32)) -> f32 {
    let (sin, cos) = angle.to_radians().sin_cos();
    let length = (width * sin).abs() + (height * cos).abs();
    (((x - width / 2.) * sin - (y - height / 2.) * cos) / length + 0.5).clamp(0., 1.)
}

/// Three stops with an opacity each. The colors in between are weighted by it.
fn gradient(stops: [(f32, Color, f32); 3], at: f32) -> (Color, f32) {
    let [first, middle, last] = stops;
    let (from, to) = if at < middle.0 {
        (first, middle)
    } else {
        (middle, last)
    };
    let amount = (at - from.0) / (to.0 - from.0);
    let opacity = from.2 + (to.2 - from.2) * amount;
    let color = std::array::from_fn(|i| {
        (from.1[i] * from.2 * (1. - amount) + to.1[i] * to.2 * amount) / opacity
    });
    (color, opacity)
}

/// The window behind the photo, as the first elements in `ui/main.slint` draw it.
fn background(backdrop: Option<&Pixels>, window: (f32, f32), at: (f32, f32)) -> Color {
    let base = [
        (0., [220., 236., 249.], 1.),
        (0.48, [239., 229., 244.], 1.),
        (1., [246., 231., 226.], 1.),
    ];
    let glass = [
        (0., [246., 250., 255.], 176. / 255.),
        (0.55, [248., 245., 255.], 145. / 255.),
        (1., [255., 244., 237.], 170. / 255.),
    ];
    let mut color = gradient(base, along(125., window, at)).0;
    if let Some(backdrop) = backdrop {
        let (width, height) = (backdrop.width() as f32, backdrop.height() as f32);
        let step = (width / window.0).min(height / window.1);
        let x = width / 2. + (at.0 - window.0 / 2.) * step;
        let y = height / 2. + (at.1 - window.1 / 2.) * step;
        let blurred = smooth(
            backdrop,
            neighbors(x, backdrop.width()),
            neighbors(y, backdrop.height()),
            color,
        );
        color = mix(color, blurred, 0.55);
    }
    let (glass, opacity) = gradient(glass, along(150., window, at));
    mix(color, glass, opacity)
}

/// How round the photo's corners are, in physical pixels. At its full size they are square.
fn radius(layout: Layout, scale: f32, photo: (u32, u32)) -> f32 {
    if layout.width >= photo.0 as f32 * scale {
        return 0.;
    }
    (14. * scale).min(layout.width / 2.).min(layout.height / 2.)
}

/// How much of a pixel the photo covers, whose corners may be round.
fn coverage(layout: Layout, radius: f32, x: f32, y: f32) -> f32 {
    let beyond = |at: f32, start: f32, length: f32| {
        (start + radius - at).max(at - (start + length - radius))
    };
    let across = beyond(x, layout.left, layout.width);
    let down = beyond(y, layout.top, layout.height);
    let distance = if across > 0. && down > 0. {
        across.hypot(down)
    } else {
        across.max(down)
    };
    (radius - distance + 0.5).clamp(0., 1.)
}

/// The distance between the points at which the background is worked out. It has no detail.
const GRID: usize = 16;

/// The threads that draw.
pub(crate) fn painters() -> Crew {
    Crew::new(std::thread::available_parallelism().map_or(1, |count| count.get().min(6)))
}

/// Draws the window's content as rows of 0RGB pixels.
pub(crate) fn draw(crew: &Crew, look: &Look, window: (u32, u32), scale: f32) -> Vec<u32> {
    let photo = &look.pixels;
    let layout = Layout::new(window, scale, look.size);
    let radius = radius(layout, scale, look.size);
    let step_x = photo.width() as f32 / layout.width.max(1.);
    let step_y = photo.height() as f32 / layout.height.max(1.);
    // Four samples across are enough to look like the graphics card's result.
    match step_x.max(step_y).ceil() as usize {
        0 | 1 => draw_sampled::<1>(crew, photo, window, layout, radius, step_x, step_y),
        2 => draw_sampled::<2>(crew, photo, window, layout, radius, step_x, step_y),
        3 => draw_sampled::<3>(crew, photo, window, layout, radius, step_x, step_y),
        _ => draw_sampled::<4>(crew, photo, window, layout, radius, step_x, step_y),
    }
}

/// Keep the choice of filter and the number of samples out of the inner pixel loop.
fn draw_sampled<const N: usize>(
    crew: &Crew,
    photo: &Pixels,
    window: (u32, u32),
    layout: Layout,
    radius: f32,
    step_x: f32,
    step_y: f32,
) -> Vec<u32> {
    let (width, height) = (window.0 as usize, window.1 as usize);
    let size = (window.0 as f32, window.1 as f32);
    let columns = width / GRID + 2;
    let grid: Vec<Color> = (0..(height / GRID + 2) * columns)
        .map(|i| {
            let at = ((i % columns * GRID) as f32, (i / columns * GRID) as f32);
            background(photo.backdrop.as_deref(), size, at)
        })
        .collect();

    // All rows use the same source columns. Only downscaling needs a grid of samples.
    let mut columns_at = Vec::new();
    let mut pairs = Vec::new();
    if N > 1 {
        columns_at = (0..width)
            .map(|x| sample_positions::<N>(x, layout.left, step_x, photo.width()))
            .collect();
    } else {
        pairs = (0..width)
            .map(|x| {
                neighbors(
                    (x as f32 - layout.left) * step_x + step_x / 2.,
                    photo.width(),
                )
            })
            .collect();
    }
    let draw_row = |y: usize, row: &mut [u32]| {
        let pair = neighbors(
            (y as f32 - layout.top) * step_y + step_y / 2.,
            photo.height(),
        );
        let rows_at = sample_positions::<N>(y, layout.top, step_y, photo.height());
        let above = &grid[y / GRID * columns..][..columns];
        let below = &grid[(y / GRID + 1) * columns..][..columns];
        let down = (y % GRID) as f32 / GRID as f32;
        let middle = y as f32 + 0.5;
        let in_photo = middle > layout.top - 1. && middle < layout.top + layout.height + 1.;
        for (x, out) in row.iter_mut().enumerate() {
            let covered = if in_photo {
                coverage(layout, radius, x as f32 + 0.5, middle)
            } else {
                0.
            };
            if N > 1 && covered == 1. {
                if let Some(rgb) = opaque_average(photo, &columns_at[x], &rows_at) {
                    *out = rgb;
                    continue;
                }
            }
            let (cell, across) = (x / GRID, (x % GRID) as f32 / GRID as f32);
            let mut color = mix(
                mix(above[cell], above[cell + 1], across),
                mix(below[cell], below[cell + 1], across),
                down,
            );
            if covered > 0. {
                let shown = if N == 1 {
                    smooth(photo, pairs[x], pair, color)
                } else {
                    average(photo, &columns_at[x], &rows_at, color)
                };
                color = mix(color, shown, covered);
            }
            let [red, green, blue] = color.map(|value| (value + 0.5) as u32);
            *out = red << 16 | green << 8 | blue;
        }
    };
    let mut content = vec![0; width * height];
    // Many small parts, as some threads may be held up.
    let rows = height.div_ceil(24).max(1);
    let parts: Vec<_> = content.chunks_mut(rows * width).map(Mutex::new).collect();
    crew.run(parts.len(), |part| {
        let mut chunk = parts[part].lock().unwrap();
        for (y, row) in chunk.chunks_mut(width).enumerate() {
            draw_row(part * rows + y, row);
        }
    });
    drop(parts);
    content
}

/// Source positions covering one output pixel along either axis.
fn sample_positions<const N: usize>(at: usize, origin: f32, step: f32, limit: u32) -> [usize; N] {
    let start = (at as f32 - origin) * step;
    std::array::from_fn(|i| {
        let source = start + (i as f32 + 0.5) / N as f32 * step;
        (source.max(0.) as usize).min(limit as usize - 1)
    })
}

/// An opaque interior pixel needs neither the glass behind it nor a floating-point blend.
fn opaque_average(pixels: &Pixels, xs: &[usize], ys: &[usize]) -> Option<u32> {
    // Four 16-bit sums fit in one word. At most 16 samples of 255 cannot carry between them.
    let mut sum = 0u64;
    for &y in ys {
        let row = y * pixels.width() as usize;
        for &x in xs {
            let p = pixels.buffer.as_slice()[row + x];
            sum += u64::from(p.r)
                | (u64::from(p.g) << 16)
                | (u64::from(p.b) << 32)
                | (u64::from(p.a) << 48);
        }
    }
    let count = (xs.len() * ys.len()) as u64;
    if sum >> 48 != 255 * count {
        return None;
    }
    let channel = |v: u64| (((v & 0xffff) + count / 2) / count) as u32;
    Some(channel(sum) << 16 | channel(sum >> 16) << 8 | channel(sum >> 32))
}

/// Transparent samples and partially covered edges still need the background.
fn average(pixels: &Pixels, xs: &[usize], ys: &[usize], behind: Color) -> Color {
    let width = pixels.width() as usize;
    let mut sum = [0.; 3];
    for &y in ys {
        for &x in xs {
            let color = blend(pixels, y * width + x, behind);
            for (sum, value) in sum.iter_mut().zip(color) {
                *sum += value;
            }
        }
    }
    sum.map(|value| value / (xs.len() * ys.len()) as f32)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use image::{DynamicImage, Rgba, RgbaImage};

    pub(crate) fn look(size: (u32, u32), color: [u8; 4]) -> Look {
        let photo = RgbaImage::from_pixel(size.0, size.1, Rgba(color));
        let mut pixels = Pixels::new(DynamicImage::from(photo.clone()));
        pixels.backdrop = Some(Box::new(Pixels::new(photo.into())));
        Look {
            pixels,
            size,
            preview: false,
        }
    }

    #[test]
    fn opaque_samples_round_like_the_blended_path_and_never_ignore_alpha() {
        let mut photo = look((4, 4), [0, 0, 0, 255]).pixels;
        for (i, pixel) in photo.buffer.make_mut_slice().iter_mut().enumerate() {
            pixel.r = i as u8;
            pixel.g = 255;
            pixel.b = 240 - i as u8;
        }
        for points in [
            &sample_positions::<2>(0, 0., 4., 4)[..],
            &sample_positions::<3>(0, 0., 4., 4)[..],
            &sample_positions::<4>(0, 0., 4., 4)[..],
        ] {
            let [r, g, b] = average(&photo, points, points, [0.; 3]).map(|c| (c + 0.5) as u32);
            assert_eq!(
                opaque_average(&photo, points, points),
                Some(r << 16 | g << 8 | b)
            );
        }
        photo.buffer.make_mut_slice()[15].a = 254;
        assert_eq!(opaque_average(&photo, &[0, 3], &[0, 3]), None);
    }

    #[test]
    fn the_photo_fills_the_space_between_the_controls() {
        let layout = Layout::new((1000, 740), 1., (6000, 4000));
        let expected = [68., 122., 864., 576.];
        let found = [layout.left, layout.top, layout.width, layout.height];
        assert!(
            found
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 0.01),
            "{found:?}"
        );
        // Small photos are not enlarged, except by the display's own scale.
        let layout = Layout::new((1500, 1110), 1.5, (100, 50));
        assert_eq!((layout.width, layout.height), (150., 75.));
    }

    #[test]
    fn the_photo_is_drawn_where_the_layout_puts_it() {
        for photo in [(3000, 2000), (400, 300), (60, 1200)] {
            let window = (1000, 740);
            let content = draw(&painters(), &look(photo, [200, 40, 30, 255]), window, 1.);
            let at = |x: f32, y: f32| content[y as usize * window.0 as usize + x as usize];
            let layout = Layout::new(window, 1., photo);
            let (x, y) = (
                layout.left + layout.width / 2.,
                layout.top + layout.height / 2.,
            );
            assert_eq!(at(x, y), 0xc8281e);
            assert_eq!(at(layout.left + 2., y), 0xc8281e);
            assert_eq!(at(x, layout.top + layout.height - 3.), 0xc8281e);
            assert_ne!(at(layout.left - 3., y), 0xc8281e);
            // The corner is round, unless the photo is shown at its full size.
            let corner = at(layout.left + 1., layout.top + 1.);
            assert_eq!(corner == 0xc8281e, photo == (400, 300), "{photo:?}");
        }
    }

    #[test]
    fn see_through_photos_show_what_is_behind() {
        let window = (900, 700);
        let clear = draw(&painters(), &look((3000, 2000), [0, 0, 0, 0]), window, 1.);
        let [red, green, blue] = [16, 8, 0].map(|shift| clear[350 * 900 + 450] >> shift & 255);
        assert!(red > 150 && green > 150 && blue > 150);
    }

    #[test]
    fn odd_sizes_are_drawn_without_leaving_the_photo() {
        for window in [(1, 1), (17, 300), (640, 1)] {
            for photo in [(1, 1), (1, 5000), (5000, 1)] {
                let content = draw(&painters(), &look(photo, [9, 9, 9, 255]), window, 1.25);
                assert_eq!(content.len(), (window.0 * window.1) as usize);
            }
        }
    }
}
