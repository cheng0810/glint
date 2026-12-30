//! The language of the desktop.

/// Whether the desktop is shown in a language other than Chinese.
pub(crate) fn windows_is_english() -> bool {
    !prefers_chinese(|name| std::env::var(name).ok())
}

/// The variables of gettext, the first of which has several languages in order of preference.
fn prefers_chinese(variable: impl Fn(&str) -> Option<String>) -> bool {
    let value = |name| variable(name).filter(|value| !value.is_empty());
    let Some(locale) = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(value)
    else {
        return false;
    };
    // The list does not count in the plain locale.
    let plain = matches!(locale.split('.').next(), Some("C" | "POSIX"));
    let languages = value("LANGUAGE").filter(|_| !plain).unwrap_or(locale);
    languages.starts_with("zh")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_follows_the_desktop() {
        let chinese = |set: &[(&str, &str)]| {
            prefers_chinese(|name| {
                let found = set.iter().find(|(known, _)| *known == name);
                found.map(|(_, value)| value.to_string())
            })
        };
        assert!(chinese(&[("LANG", "zh_TW.UTF-8")]));
        assert!(chinese(&[
            ("LANG", "en_US.UTF-8"),
            ("LANGUAGE", "zh_TW:en")
        ]));
        assert!(!chinese(&[("LANG", "zh_TW.UTF-8"), ("LC_ALL", "C.UTF-8")]));
        assert!(!chinese(&[("LANG", "C"), ("LANGUAGE", "zh_TW")]));
        assert!(!chinese(&[("LANG", "en_US.UTF-8"), ("LC_ALL", "")]));
        assert!(!chinese(&[]));
    }
}
