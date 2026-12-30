//! The interface language. Texts are written in Chinese with their English beside them; those
//! in the `.slint` files are paired in `lang/en`.
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(target_os = "linux")]
pub(crate) use crate::linux::lang::windows_is_english;

static ENGLISH: AtomicBool = AtomicBool::new(false);
/// Chinese in every region and script.
#[cfg(windows)]
const LANG_CHINESE: u16 = 0x04;

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

/// Whether Windows itself is shown in a language other than Chinese.
#[cfg(windows)]
pub(crate) fn windows_is_english() -> bool {
    // SAFETY: takes nothing and returns a number. Its low 10 bits are the language.
    unsafe { GetUserDefaultUILanguage() & 0x3FF != LANG_CHINESE }
}

pub(crate) fn use_english(on: bool) {
    ENGLISH.store(on, Ordering::Relaxed);
}

pub(crate) fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub(crate) fn tr(chinese: &'static str, english: &'static str) -> &'static str {
    if self::english() { english } else { chinese }
}

/// `format!` with the text in both languages.
#[macro_export]
macro_rules! say {
    ($chinese:literal, $english:literal $($arguments:tt)*) => {
        if $crate::lang::english() {
            format!($english $($arguments)*)
        } else {
            format!($chinese $($arguments)*)
        }
    };
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    fn is_chinese(text: &str) -> bool {
        text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    }

    #[test]
    fn every_text_in_the_window_has_an_english_one() {
        let catalog = include_str!("../lang/en/LC_MESSAGES/glint.po").replace("\r\n", "\n");
        let quoted = |line: &str, key: &str| {
            let text = line.strip_prefix(key)?.trim();
            Some(text.strip_prefix('"')?.strip_suffix('"')?.to_owned())
        };
        let mut english = HashMap::new();
        for entry in catalog.split("\n\n").skip(1) {
            let mut lines = entry.lines();
            let source = quoted(lines.next().unwrap(), "msgid").unwrap();
            let translated = quoted(lines.next().unwrap(), "msgstr").unwrap();
            assert!(
                !translated.is_empty() && !is_chinese(&translated),
                "{source}"
            );
            let holes = |text: &str| text.matches("{}").count();
            assert_eq!(holes(&source), holes(&translated), "{source}");
            assert!(english.insert(source, translated).is_none());
        }
        let mut found = 0;
        for file in std::fs::read_dir("ui").unwrap() {
            let path = file.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            for (index, part) in text.split('"').enumerate().skip(1).step_by(2) {
                if !is_chinese(part) {
                    continue;
                }
                let before = text.split('"').nth(index - 1).unwrap();
                assert!(before.ends_with("@tr("), "{part} in {}", path.display());
                assert!(english.contains_key(part), "{part} has no English");
                found += 1;
            }
        }
        assert!(found > 80, "{found}");
    }
}
