//! The font of the Chinese characters in the window. The window asks for Segoe UI, which has none,
//! so another font draws them.
use slint::fontique_011::{
    fontique::{Collection, FallbackKey, FamilyId, Script},
    shared_collection,
};

/// Part of every Windows 10 and 11, whatever its language.
pub(crate) const CHINESE: &str = "Microsoft JhengHei UI";

/// Draws Chinese characters in the same font on every computer.
pub(crate) fn use_chinese() {
    prefer(&mut shared_collection(), CHINESE);
}

/// Puts a font before the one Windows chooses, which still draws what the first does not have.
/// Without the font, the choice of Windows stays alone.
fn prefer(fonts: &mut Collection, name: &str) {
    let Some(preferred) = fonts.family_id(name) else {
        return;
    };
    let mut order = chosen(fonts);
    order.retain(|&family| family != preferred);
    order.insert(0, preferred);
    fonts.set_fallbacks(han(), order.into_iter());
}

fn chosen(fonts: &mut Collection) -> Vec<FamilyId> {
    fonts.fallback_families(han()).collect()
}

fn han() -> FallbackKey {
    FallbackKey::new(Script::from_bytes(*b"Hani"), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_of_windows_stays_behind_the_preferred_font() {
        let mut fonts = Collection::default();
        let windows = chosen(&mut fonts);
        assert!(!windows.is_empty());
        // One that the system does not choose for Chinese, so both must be there.
        let names: Vec<_> = fonts.family_names().map(str::to_owned).collect();
        let (name, preferred) = names
            .iter()
            .filter_map(|name| Some((name, fonts.family_id(name)?)))
            .find(|(_, family)| !windows.contains(family))
            .unwrap();
        for _ in 0..2 {
            prefer(&mut fonts, name);
            assert_eq!(chosen(&mut fonts), [&[preferred], &windows[..]].concat());
        }
    }

    #[test]
    fn a_missing_font_changes_nothing() {
        let mut fonts = Collection::default();
        let windows = chosen(&mut fonts);
        prefer(&mut fonts, "No such font");
        assert_eq!(chosen(&mut fonts), windows);
    }
}
