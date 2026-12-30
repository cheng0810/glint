//! The fonts of the user interface: Inter for Latin, which is a part of Glint, and Noto Sans CJK
//! for Chinese, which distributions install.
use slint::fontique_011::{
    fontique::{Blob, Collection, FontInfoOverride, GenericFamily},
    shared_collection,
};
use std::sync::Arc;

/// What `ui/` calls the font, so nothing there has to know about Linux.
pub(crate) const NAME: &str = "Segoe UI";
/// With the shapes of the characters that Taiwan uses, whatever the language of the system is.
pub(crate) const CHINESE: &str = "Noto Sans CJK TC";
/// The two weights that `ui/` asks for. Made by `assets/linux/inter.py`.
static INTER: [&[u8]; 2] = [
    include_bytes!("../../assets/linux/inter/Inter-Regular.ttf"),
    include_bytes!("../../assets/linux/inter/Inter-SemiBold.ttf"),
];

/// Before the first window is made.
pub(crate) fn install() {
    let mut fonts = shared_collection();
    register(&mut fonts);
    prefer_chinese(&mut fonts);
}

pub(crate) fn register(fonts: &mut Collection) {
    for font in INTER {
        let name = FontInfoOverride {
            family_name: Some(NAME),
            ..Default::default()
        };
        fonts.register_fonts(Blob::new(Arc::new(font)), Some(name));
    }
}

/// Slint asks the font of the interface first, then these. Without the font, the choice of the
/// system stays.
fn prefer_chinese(fonts: &mut Collection) {
    if let Some(chinese) = fonts.family_id(CHINESE) {
        let mut families: Vec<_> = fonts.generic_families(GenericFamily::SansSerif).collect();
        families.retain(|&family| family != chinese);
        families.insert(0, chinese);
        fonts.set_generic_families(GenericFamily::SansSerif, families.into_iter());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::fontique_011::fontique::CollectionOptions;

    #[test]
    fn inter_has_every_weight_of_the_interface() {
        let mut fonts = Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        });
        register(&mut fonts);
        let family = fonts.family_by_name(NAME).unwrap();
        let known: Vec<_> = family.fonts().iter().map(|f| f.weight().value()).collect();
        let mut asked = 0;
        for file in std::fs::read_dir("ui").unwrap() {
            let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
            for part in text.split("font-weight:").skip(1) {
                let value = part.split([';', '}']).next().unwrap();
                for word in value.split(|c: char| !c.is_ascii_digit()) {
                    if let Ok(weight @ 100..=900) = word.parse::<u16>() {
                        asked += 1;
                        assert!(known.contains(&f32::from(weight)), "{weight}");
                    }
                }
            }
        }
        assert!(asked > 10, "{asked}");
    }

    #[test]
    fn every_digit_is_as_wide() {
        for font in INTER {
            let font = swash::FontRef::from_index(font, 0).unwrap();
            let metrics = font.glyph_metrics(&[]);
            let wide = |digit| metrics.advance_width(font.charmap().map(digit));
            assert!(wide('0') > 0.);
            assert!(('1'..='9').all(|digit| wide(digit) == wide('0')));
        }
    }

    #[test]
    fn a_file_name_is_shown_as_it_is() {
        let mut fonts = parley::FontContext::new();
        register(&mut fonts.collection);
        let font = swash::FontRef::from_index(INTER[0], 0).unwrap();
        let name = "a->b<-c=>d-->e";
        let mut layouts = parley::LayoutContext::<()>::new();
        let mut builder = layouts.ranged_builder(&mut fonts, name, 1., false);
        builder.push_default(parley::FontFamily::named(NAME));
        let mut layout = builder.build(name);
        layout.break_all_lines(None);
        let mut shown = Vec::new();
        for line in layout.lines() {
            for item in line.items() {
                if let parley::PositionedLayoutItem::GlyphRun(run) = item {
                    shown.extend(run.glyphs().map(|glyph| glyph.id));
                }
            }
        }
        let expected: Vec<_> = name
            .chars()
            .map(|c| u32::from(font.charmap().map(c)))
            .collect();
        assert_eq!(shown, expected);
    }

    #[test]
    fn chinese_comes_before_what_the_system_chooses() {
        let mut fonts = Collection::new(CollectionOptions {
            shared: true,
            system_fonts: true,
        });
        let before: Vec<_> = fonts.generic_families(GenericFamily::SansSerif).collect();
        prefer_chinese(&mut fonts);
        let after: Vec<_> = fonts.generic_families(GenericFamily::SansSerif).collect();
        match fonts.family_id(CHINESE) {
            Some(chinese) => assert_eq!(after[0], chinese),
            None => assert_eq!(after, before),
        }
        assert!(before.iter().all(|family| after.contains(family)));
    }
}
