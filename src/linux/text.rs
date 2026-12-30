//! Text on a photo. The user interface shapes text with the same library, so the picture is saved
//! as it was shown.
use crate::{annotate::Glyphs, lang::tr};
use parley::{
    FontContext, FontFamily, FontFamilyName, FontWeight, GenericFamily, Layout, LayoutContext,
    LineHeight, PositionedLayoutItem, StyleProperty,
};
use std::sync::{Mutex, PoisonError};
use swash::{
    FontRef,
    scale::{Render, ScaleContext, Source, StrikeWith, image::Content},
    zeno::Vector,
};

/// What `ui/main.slint` asks for, and what Slint takes for what that does not have.
const FAMILIES: [FontFamilyName; 4] = [
    FontFamilyName::Named(std::borrow::Cow::Borrowed(super::fonts::NAME)),
    FontFamilyName::Named(std::borrow::Cow::Borrowed(super::fonts::CHINESE)),
    FontFamilyName::Generic(GenericFamily::SansSerif),
    FontFamilyName::Generic(GenericFamily::SystemUi),
];
const SEMIBOLD: f32 = 600.;
/// Wider text would run far outside any picture.
const WIDEST: f32 = 32_767.;

struct Writer {
    fonts: FontContext,
    layouts: LayoutContext<()>,
    glyphs: ScaleContext,
}

/// Finding the fonts takes a moment, so they are kept once a text was drawn.
static WRITER: Mutex<Option<Writer>> = Mutex::new(None);

impl Writer {
    fn new() -> Self {
        let mut fonts = FontContext::new();
        super::fonts::register(&mut fonts.collection);
        Self {
            fonts,
            layouts: LayoutContext::new(),
            glyphs: ScaleContext::new(),
        }
    }

    fn line(&mut self, text: &str, size: f32, height: LineHeight) -> Layout<()> {
        let mut builder = self
            .layouts
            .ranged_builder(&mut self.fonts, text, 1., false);
        builder.push_default(FontFamily::List(FAMILIES.as_slice().into()));
        builder.push_default(FontWeight::new(SEMIBOLD));
        builder.push_default(StyleProperty::FontSize(size));
        builder.push_default(height);
        let mut layout = builder.build(text);
        layout.break_all_lines(None);
        layout
    }

    fn render(&mut self, text: &str, pixels: i32) -> Result<Glyphs, String> {
        let size = pixels as f32;
        // Every line is as high as one in the first font, whatever other fonts it needs.
        let height = self.line("x", size, LineHeight::default()).height();
        // Some characters other than these break a line as well, so one can turn into several.
        let lines: Vec<_> = text
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .map(|line| self.line(line, size, LineHeight::Absolute(height)))
            .collect();
        // Slanted ends of letters may reach past the measured width.
        let side = pixels / 4;
        let rows: usize = lines.iter().map(|line| line.len().max(1)).sum();
        let widest = lines.iter().map(Layout::full_width).fold(1., f32::max);
        let (width, down) = (widest.ceil() + side as f32 * 2., rows as f32 * height);
        if width > WIDEST || down > WIDEST {
            return Err(tr("文字太長", "The text is too long").into());
        }
        let (width, down) = (width as usize, down.ceil().max(1.) as usize);
        let mut drawn = Glyphs {
            width,
            height: down,
            coverage: vec![0; width * down],
            colors: Vec::new(),
        };
        let mut row = 0;
        for line in &lines {
            let at = (side as f32, height * row as f32);
            self.draw(line, at, &mut drawn);
            row += line.len().max(1);
        }
        Ok(drawn)
    }

    fn draw(&mut self, layout: &Layout<()>, at: (f32, f32), drawn: &mut Glyphs) {
        for item in layout.lines().flat_map(|line| line.items()) {
            let PositionedLayoutItem::GlyphRun(glyphs) = item else {
                continue;
            };
            let run = glyphs.run();
            let font = run.font();
            let Some(face) = FontRef::from_index(font.data.data(), font.index as usize) else {
                continue;
            };
            let mut scaler = self
                .glyphs
                .builder(face)
                .size(run.font_size())
                .normalized_coords(run.normalized_coords())
                .build();
            for glyph in glyphs.positioned_glyphs() {
                let (x, y) = (at.0 + glyph.x, at.1 + glyph.y);
                let image = Render::new(&[
                    Source::ColorOutline(0),
                    Source::ColorBitmap(StrikeWith::BestFit),
                    Source::Outline,
                ])
                .offset(Vector::new(x.fract(), 0.))
                .render(&mut scaler, glyph.id as u16);
                if let Some(image) = image {
                    let place = image.placement;
                    let corner = (x.floor() as i32 + place.left, y.round() as i32 - place.top);
                    let own = image.content == Content::Color;
                    let step = if own { 4 } else { 1 };
                    for (index, pixel) in image.data.chunks_exact(step).enumerate() {
                        let index = index as i32;
                        let across = place.width as i32;
                        let to = (corner.0 + index % across, corner.1 + index / across);
                        let color = own.then(|| [pixel[0], pixel[1], pixel[2]]);
                        drawn.cover(to, pixel[step - 1], color);
                    }
                }
            }
        }
    }
}

pub(crate) fn render(text: &str, pixels: i32) -> Result<Glyphs, String> {
    let mut writer = WRITER.lock().unwrap_or_else(PoisonError::into_inner);
    writer.get_or_insert_with(Writer::new).render(text, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_is_as_high_whatever_is_in_it() {
        let height = |text| render(text, 60).unwrap().height;
        let one = height("Glint");
        assert_eq!([height("微光"), height("😀"), height("")], [one; 3]);
        assert!(height("微光\r\n😀\n").abs_diff(one * 3) < 3);
    }

    #[test]
    fn every_kind_of_line_break_makes_room() {
        let wanted = render("a\nbb\nc", 60).unwrap();
        for text in [
            "a\u{2028}bb\nc",
            "a\u{2029}bb\nc",
            "a\rbb\nc",
            "a\r\nbb\r\nc",
        ] {
            let drawn = render(text, 60).unwrap();
            assert_eq!(drawn.height, wanted.height, "{text:?}");
            assert!(drawn.coverage == wanted.coverage, "{text:?}");
        }
    }

    #[test]
    fn letters_take_the_chosen_color_and_emoji_keep_theirs() {
        assert!(render("微光 g", 60).unwrap().colors.is_empty());
        let emoji = render("😀", 60).unwrap();
        // Where no font has colored ones, they are drawn like letters.
        let mut own = emoji.colors.iter().flatten().peekable();
        if own.peek().is_some() {
            let yellow = own.filter(|[red, green, blue]| *red > 200 && *green > 150 && *blue < 120);
            assert!(yellow.count() > 500);
        }
        assert!(
            emoji
                .coverage
                .iter()
                .filter(|covered| **covered == 255)
                .count()
                > 500
        );
    }

    #[test]
    fn text_far_too_long_is_refused() {
        assert!(render(&"微光".repeat(600), 64).is_err());
        assert!(render(&"\n".repeat(600), 64).is_err());
    }
}
