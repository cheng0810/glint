//! Choices made in the settings panel, kept in `settings.txt`.
use crate::{AppWindow, lang, window_state::settings_file};
use slint::ComponentHandle;
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Settings {
    /// Follow Windows, Chinese or English.
    language: i32,
    wheel_browses: bool,
    keep_view: bool,
    slide_seconds: i32,
    auto_update: bool,
}

const LANGUAGES: [&str; 3] = ["auto", "zh", "en"];

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: 0,
            wheel_browses: false,
            keep_view: true,
            slide_seconds: 4,
            auto_update: true,
        }
    }
}

impl Settings {
    /// Unknown lines and values are passed over, so an older version can read a newer file.
    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.trim().split_once('=')) {
            match (key, value) {
                ("language", value) => {
                    if let Some(found) = LANGUAGES.iter().position(|name| *name == value) {
                        settings.language = found as i32;
                    }
                }
                ("wheel", value) => settings.wheel_browses = value == "browse",
                ("keep-view", value) => settings.keep_view = value != "no",
                ("auto-update", value) => settings.auto_update = value != "no",
                ("slide-seconds", value) => {
                    if let Some(seconds) = value.parse().ok().filter(|s| (1..=3600).contains(s)) {
                        settings.slide_seconds = seconds;
                    }
                }
                _ => {}
            }
        }
        settings
    }

    fn text(self) -> String {
        format!(
            "language={}\nwheel={}\nkeep-view={}\nslide-seconds={}\nauto-update={}\n",
            LANGUAGES[self.language as usize],
            if self.wheel_browses { "browse" } else { "zoom" },
            if self.keep_view { "yes" } else { "no" },
            self.slide_seconds,
            if self.auto_update { "yes" } else { "no" }
        )
    }

    /// These settings with what was changed between two others. The rest may come from another
    /// window and stays.
    fn with_changes(self, before: Self, after: Self) -> Self {
        fn pick<T: PartialEq>(own: T, before: T, after: T) -> T {
            if before == after { own } else { after }
        }
        Self {
            language: pick(self.language, before.language, after.language),
            wheel_browses: pick(
                self.wheel_browses,
                before.wheel_browses,
                after.wheel_browses,
            ),
            keep_view: pick(self.keep_view, before.keep_view, after.keep_view),
            slide_seconds: pick(
                self.slide_seconds,
                before.slide_seconds,
                after.slide_seconds,
            ),
            auto_update: pick(self.auto_update, before.auto_update, after.auto_update),
        }
    }

    fn is_english(self) -> bool {
        match self.language {
            0 => lang::windows_is_english(),
            language => language == 2,
        }
    }
}

/// What was read at launch, before any text is made.
pub(crate) struct Loaded(Settings);

fn saved() -> Settings {
    let saved = settings_file("settings.txt").and_then(|file| std::fs::read_to_string(file).ok());
    saved.map_or_else(Settings::default, |saved| Settings::parse(&saved))
}

/// The setting as it is now, which another window may have changed.
pub(crate) fn updates_allowed() -> bool {
    saved().auto_update
}

pub(crate) fn load() -> Loaded {
    let settings = saved();
    lang::use_english(settings.is_english());
    Loaded(settings)
}

fn show_language(settings: Settings) {
    let english = settings.is_english();
    lang::use_english(english);
    if !english {
        crate::fonts::use_chinese();
    }
    // The Chinese texts are the ones in the source, which an empty name selects.
    let _ = slint::select_bundled_translation(if english { "en" } else { "" });
}

pub(crate) fn install(ui: &AppWindow, Loaded(settings): Loaded) {
    show_language(settings);
    ui.set_language(settings.language);
    ui.set_wheel_browses(settings.wheel_browses);
    ui.set_keep_view(settings.keep_view);
    ui.set_slideshow_ticks(settings.slide_seconds * 4);
    ui.set_auto_update(settings.auto_update);
    let weak = ui.as_weak();
    let current = Rc::new(Cell::new(settings));
    ui.on_settings_changed(move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let settings = Settings {
            language: ui.get_language().clamp(0, 2),
            wheel_browses: ui.get_wheel_browses(),
            keep_view: ui.get_keep_view(),
            slide_seconds: ui.get_slideshow_ticks() / 4,
            auto_update: ui.get_auto_update(),
        };
        let before = current.replace(settings);
        if settings == before {
            return;
        }
        if settings.auto_update != before.auto_update {
            ui.invoke_auto_update_chosen();
        }
        if settings.is_english() != before.is_english() {
            show_language(settings);
            // Written in the other language. Without a photo on screen it says why.
            if ui.get_image_width() > 0 && !ui.get_filing() {
                ui.set_status("".into());
            }
            ui.invoke_refresh_info();
        }
        if let Some(file) = settings_file("settings.txt") {
            if let Some(folder) = file.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::write(file, saved().with_changes(before, settings).text());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_keeps_what_another_window_changed() {
        let before = Settings::default();
        let after = Settings {
            slide_seconds: 8,
            ..before
        };
        let elsewhere = Settings {
            auto_update: false,
            slide_seconds: 2,
            ..before
        };
        let expected = Settings {
            auto_update: false,
            ..after
        };
        assert_eq!(elsewhere.with_changes(before, after), expected);
    }

    #[test]
    fn settings_survive_saving_and_bad_values_are_ignored() {
        let settings = Settings {
            language: 2,
            wheel_browses: true,
            keep_view: false,
            slide_seconds: 8,
            auto_update: false,
        };
        assert_eq!(Settings::parse(&settings.text()), settings);
        assert!(settings.is_english());
        assert_eq!(Settings::parse(""), Settings::default());
        let odd = "language=xx\nslide-seconds=0\nfuture=1\nnonsense\r\nwheel=browse\r\n";
        let expected = Settings {
            wheel_browses: true,
            ..Default::default()
        };
        assert_eq!(Settings::parse(odd), expected);
    }
}
