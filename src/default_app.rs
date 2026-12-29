//! Offers to make Glint the default photo app while it is not. Windows leaves that choice to the
//! user, so this only looks at it and opens the page of Windows where it is made.
use crate::{AppWindow, announce, lang::tr, shell_actions, updates};
use slint::ComponentHandle;

/// Who opens these with Glint has made the choice. Rarer formats may well belong to another app.
const COMMON: [&str; 2] = ["jpg", "png"];
const PAGE: &str = "ms-settings:defaultapps";
/// The value the installer adds to `RegisteredApplications`.
const REGISTERED: &str = "Glint.2379BAE3";
const WINDOWS_11: u32 = 22000;

fn is_default() -> bool {
    std::env::current_exe().is_ok_and(|own| {
        COMMON
            .iter()
            .all(|extension| shell_actions::opens_with(extension, &own))
    })
}

/// Windows 11 can go straight to Glint. Windows 10 knows only the page itself.
fn page(build: u32) -> String {
    if build < WINDOWS_11 {
        return PAGE.into();
    }
    format!("{PAGE}?registeredAppUser={REGISTERED}")
}

pub(crate) fn install(ui: &AppWindow) {
    // Windows does not list the portable edition. Tests show the row themselves.
    if !updates::installed() || updates::testing() {
        return;
    }
    let weak = ui.as_weak();
    ui.on_check_default_app(move || {
        if let Some(ui) = weak.upgrade() {
            ui.set_offer_default_app(!is_default());
        }
    });
    let weak = ui.as_weak();
    ui.on_open_default_apps(move || {
        let weak = weak.clone();
        std::thread::spawn(move || {
            if shell_actions::open_page(&page(shell_actions::windows_build())).is_err() {
                let _ = weak.upgrade_in_event_loop(|ui| {
                    announce(
                        &ui,
                        tr(
                            "無法開啟 Windows 設定",
                            "Windows settings could not be opened",
                        ),
                    );
                });
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_windows_11_is_sent_to_glint_itself() {
        assert_eq!(page(19045), "ms-settings:defaultapps");
        assert_eq!(
            page(22631),
            "ms-settings:defaultapps?registeredAppUser=Glint.2379BAE3"
        );
    }

    #[test]
    fn the_installer_registers_the_same_name() {
        let script = include_str!("../packaging/windows.iss");
        assert!(script.contains(&format!("#define RegistryName \"{REGISTERED}\"")));
    }

    #[test]
    #[cfg(windows)]
    fn a_program_windows_does_not_know_is_not_the_default() {
        assert!(!is_default());
        assert!(shell_actions::windows_build() >= 10240);
    }
}
