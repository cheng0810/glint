//! The icons of the user interface. Windows has them in a font of its own.
use slint::fontique_011::{fontique, shared_collection};

/// What `ui/` calls the font, so nothing there has to know about Linux.
const NAME: &str = "Segoe MDL2 Assets";
/// Made by `assets/linux/icons.py`.
static FONT: &[u8] = include_bytes!("../../assets/linux/glint-icons.ttf");

fn register(collection: &mut fontique::Collection) -> bool {
    let name = fontique::FontInfoOverride {
        family_name: Some(NAME),
        ..Default::default()
    };
    let font = fontique::Blob::new(std::sync::Arc::new(FONT));
    !collection.register_fonts(font, Some(name)).is_empty()
}

/// Before the first window is made.
pub(crate) fn install() {
    register(&mut shared_collection());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_stand_in_the_middle_of_their_square() {
        let font = swash::FontRef::from_index(FONT, 0).unwrap();
        let mut context = swash::scale::ScaleContext::new();
        let mut scaler = context.builder(font).size(1000.).build();
        // Those which are as wide on both sides.
        for icon in "\u{e710}\u{e711}\u{e712}\u{e76b}\u{e76c}\u{e946}".chars() {
            let glyph = font.charmap().map(icon);
            let bounds = scaler.scale_outline(glyph).unwrap().bounds();
            let middle = f32::midpoint(bounds.min.x, bounds.max.x);
            let square = font.glyph_metrics(&[]).scale(1000.).advance_width(glyph);
            let away = middle - square / 2.;
            assert!(away.abs() < 60., "{:x}: {away}", u32::from(icon));
        }
    }

    #[test]
    fn every_icon_of_the_user_interface_is_in_the_font() {
        let mut fonts = fontique::Collection::new(fontique::CollectionOptions {
            shared: false,
            system_fonts: false,
        });
        assert!(register(&mut fonts));
        let family = fonts.family_by_name(NAME).unwrap();
        let index = family.fonts()[0].charmap_index();
        let known = index.charmap(FONT).unwrap();
        let mut found = 0;
        for file in std::fs::read_dir("ui").unwrap() {
            let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
            for part in text.split(r"\u{").skip(1) {
                let code = u32::from_str_radix(part.split('}').next().unwrap(), 16).unwrap();
                // The private use area, where fonts keep icons.
                if (0xE000..0xF900).contains(&code) {
                    found += 1;
                    let glyph = known.map(code);
                    assert!(glyph.is_some_and(|glyph| glyph != 0), "{code:x}");
                }
            }
        }
        assert!(found > 30, "{found}");
    }
}
