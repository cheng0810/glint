//! Offers newer versions, and installs one only after the user asks for it. GitHub is asked at
//! most once a day, and only when the photo has been shown and Glint is idle.
use crate::{AppWindow, Event, Events, UpdateStage, settings, shell_actions, web, window_state};
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const HOST: &str = "github.com";
const LATEST: &str = "/cheng0810/glint/releases/latest";
const DOWNLOADS: &str = "/cheng0810/glint/releases/download";
const PAGE: &str = "https://github.com/cheng0810/glint/releases/tag";
const SETTLED: Duration = Duration::from_secs(5);
/// How soon to look again whether Glint is idle.
const RETRY: Duration = Duration::from_secs(3);
const DAY: u64 = 24 * 60 * 60;
const LARGEST_SETUP: usize = 100 * 1024 * 1024;
const LARGEST_LIST: usize = 64 * 1024;
/// Only the installer puts this beside Glint. The portable edition is replaced by hand.
const UNINSTALLER: &str = "unins000.exe";
/// Asks the installer to start Glint without a photo.
const NO_PHOTO: &str = "-";

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(crate) struct Version([u32; 3]);

impl Version {
    /// Exactly three numbers, because the text becomes part of an address and a file name.
    fn parse(text: &str) -> Option<Self> {
        let mut numbers = [0; 3];
        let mut parts = text.split('.');
        for number in &mut numbers {
            let part = parts.next()?;
            let digits = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
            *number = digits.then(|| part.parse().ok())??;
        }
        parts.next().is_none().then_some(Self(numbers))
    }

    fn running() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).expect("a released version")
    }

    fn setup_name(self) -> String {
        format!("Glint-{self}-windows-x64-setup.exe")
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

/// What is kept between launches in `update.txt`.
#[derive(Clone, Debug, Default, PartialEq)]
struct Memory {
    /// When GitHub last answered, in seconds since 1970.
    checked: u64,
    latest: Option<Version>,
    /// The version already announced, which is not announced again.
    announced: Option<Version>,
    /// The version downloaded for installing, with its SHA-256.
    ready: Option<(Version, String)>,
    /// The version whose installer was started. If it is still newer, that did not work.
    tried: Option<Version>,
}

impl Memory {
    fn parse(text: &str) -> Self {
        let mut memory = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.trim().split_once('=')) {
            match key {
                "checked" => memory.checked = value.parse().unwrap_or_default(),
                "latest" => memory.latest = Version::parse(value),
                "announced" => memory.announced = Version::parse(value),
                "ready" => {
                    memory.ready = value.split_once(' ').and_then(|(version, hash)| {
                        Some((Version::parse(version)?, hash.to_string()))
                    });
                }
                "tried" => memory.tried = Version::parse(value),
                _ => {}
            }
        }
        memory
    }

    fn text(&self) -> String {
        let mut text = format!("checked={}\n", self.checked);
        let versions = [
            ("latest", self.latest),
            ("announced", self.announced),
            ("tried", self.tried),
        ];
        for (key, version) in versions {
            if let Some(version) = version {
                text += &format!("{key}={version}\n");
            }
        }
        if let Some((version, hash)) = &self.ready {
            text += &format!("ready={version} {hash}\n");
        }
        text
    }

    fn load() -> Self {
        window_state::settings_file("update.txt")
            .and_then(|file| std::fs::read_to_string(file).ok())
            .map_or_else(Self::default, |text| Self::parse(&text))
    }

    fn save(&self) {
        if let Some(file) = window_state::settings_file("update.txt") {
            if let Some(folder) = file.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::write(file, self.text());
        }
    }

    /// The version waiting to be installed, unless its installer was started before in vain. That
    /// one is offered again like any other.
    fn waiting(&self) -> Option<&(Version, String)> {
        let ready = self.ready.as_ref()?;
        (ready.0 > Version::running() && self.tried != Some(ready.0)).then_some(ready)
    }

    /// A clock that was set back must not stop the checks.
    fn is_due(&self, now: u64) -> bool {
        now < self.checked || now - self.checked >= DAY
    }
}

/// What a thread found out.
pub(crate) enum Found {
    /// Whether GitHub answered, and the version it named. It is not asked before that is due.
    Checked(bool, Option<Version>),
    /// An installer from an earlier session that is still intact.
    Waiting(Version),
    Progress(f32),
    /// The installer is there with this SHA-256, or nothing after a cancellation.
    Downloaded(Version, Result<Option<String>, String>),
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn folder() -> Option<PathBuf> {
    window_state::settings_file("update")
}

pub(crate) fn testing() -> bool {
    cfg!(feature = "self-test") && std::env::var_os("GLINT_SELF_TEST").is_some()
}

/// The newest version, or nothing if GitHub answered something else.
fn latest() -> Result<Option<Version>, String> {
    let address = web::redirect(HOST, LATEST)?;
    Ok(address.and_then(|address| {
        let (_, version) = address.rsplit_once("/releases/tag/v")?;
        Version::parse(version)
    }))
}

/// Whether the installer put this Glint here.
pub(crate) fn installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name(UNINSTALLER).is_file())
}

/// Benchmarks must not wait for a network, and tests bring their own answers.
fn undisturbed() -> bool {
    // There is nothing to install elsewhere yet.
    cfg!(not(windows)) || testing() || std::env::var_os("GLINT_BENCH").is_some()
}

/// The hash of `name` in a list as `sha256sum` writes it.
fn listed_hash(list: &str, name: &str) -> Option<String> {
    list.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        let known = file.trim_start().trim_start_matches('*').trim_end() == name;
        let valid = hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit());
        (known && valid).then(|| hash.to_ascii_lowercase())
    })
}

/// The installer, once it matches the list published with it.
fn fetch(version: Version, progress: impl FnMut(f32) -> bool) -> Result<(Vec<u8>, String), String> {
    let (path, name) = (format!("{DOWNLOADS}/v{version}"), version.setup_name());
    let list = web::download(
        HOST,
        &format!("{path}/SHA256SUMS.txt"),
        LARGEST_LIST,
        |_| true,
    )?;
    let expected =
        listed_hash(&String::from_utf8_lossy(&list), &name).ok_or("the checksum is missing")?;
    let setup = web::download(HOST, &format!("{path}/{name}"), LARGEST_SETUP, progress)?;
    if web::sha256(&setup)? != expected {
        return Err(crate::lang::tr("檔案內容不符", "The file does not match its checksum").into());
    }
    Ok((setup, expected))
}

fn download(
    version: Version,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(f32),
) -> Result<Option<String>, String> {
    let mut shown = 0.;
    let step = |share: f32| {
        // Few enough steps not to crowd out the photos.
        if share - shown >= 0.02 {
            shown = share;
            progress(share);
        }
        !cancelled.load(Ordering::Relaxed)
    };
    let fetched = fetch(version, step);
    if cancelled.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let (setup, hash) = fetched?;
    let folder = folder().ok_or("no user folder")?;
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    std::fs::write(folder.join(version.setup_name()), setup).map_err(|error| error.to_string())?;
    Ok(Some(hash))
}

/// The downloaded installer, if it is still the file that was checked.
fn intact(version: Version, hash: &str) -> Option<PathBuf> {
    let file = folder()?.join(version.setup_name());
    let same = std::fs::read(&file).is_ok_and(|bytes| web::sha256(&bytes).as_deref() == Ok(hash));
    same.then_some(file)
}

/// Looks for what an earlier session left, and asks GitHub if that is due.
fn look(memory: Memory, portable: bool, tx: &Events) {
    // What waits there belongs to the installed edition, which shares its settings.
    if !portable {
        if let Some((version, hash)) = memory.waiting()
            && intact(*version, hash).is_some()
        {
            let _ = tx.send(Event::Update(Found::Waiting(*version)));
            return;
        }
        if let Some(folder) = folder().filter(|folder| folder.exists()) {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
    let answer = memory.is_due(now()).then(latest).and_then(Result::ok);
    let _ = tx.send(Event::Update(Found::Checked(
        answer.is_some(),
        answer.flatten(),
    )));
}

pub(crate) struct Updates {
    memory: Memory,
    cancelled: Arc<AtomicBool>,
    portable: bool,
    tx: Events,
}

fn show(ui: &AppWindow, stage: UpdateStage, version: Version) {
    ui.set_update_version(version.to_string().as_str().into());
    ui.set_update_stage(stage);
}

impl Updates {
    fn offer(&mut self, ui: &AppWindow) {
        let Some(latest) = self.memory.latest.filter(|new| *new > Version::running()) else {
            return;
        };
        show(ui, UpdateStage::Available, latest);
        if self.memory.announced != Some(latest) {
            self.memory.announced = Some(latest);
            self.memory.save();
            ui.invoke_show_update();
        }
    }

    fn start_download(&mut self, ui: &AppWindow) {
        let Some(version) = self.memory.latest else {
            return;
        };
        self.cancelled = Arc::new(AtomicBool::new(false));
        let (cancelled, tx) = (self.cancelled.clone(), self.tx.clone());
        ui.set_update_progress(0.);
        ui.set_update_failure("".into());
        show(ui, UpdateStage::Downloading, version);
        ui.invoke_show_update();
        if testing() {
            return;
        }
        std::thread::spawn(move || {
            let result = download(version, &cancelled, |share| {
                let _ = tx.send(Event::Update(Found::Progress(share)));
            });
            let _ = tx.send(Event::Update(Found::Downloaded(version, result)));
        });
    }

    /// Says why it did not work, and offers to try again.
    fn fail(&self, ui: &AppWindow, reason: impl Into<slint::SharedString>) {
        ui.set_update_failure(reason.into());
        ui.invoke_show_update();
    }

    /// The button of the message, and the entry in the menu.
    fn act(&mut self, ui: &AppWindow) {
        match ui.get_update_stage() {
            UpdateStage::Available if self.portable => {
                let Some(version) = self.memory.latest.filter(|_| !testing()) else {
                    return;
                };
                std::thread::spawn(move || {
                    let _ = shell_actions::open_page(&format!("{PAGE}/v{version}"));
                });
            }
            UpdateStage::Available => self.start_download(ui),
            UpdateStage::Downloading => ui.invoke_show_update(),
            UpdateStage::Ready if other_windows() => crate::announce(
                ui,
                crate::lang::tr(
                    "請先關閉其他 Glint 視窗",
                    "Close the other Glint windows first",
                ),
            ),
            UpdateStage::Ready
                if !testing()
                    && !self
                        .memory
                        .waiting()
                        .is_some_and(|(version, hash)| intact(*version, hash).is_some()) =>
            {
                // Something removed it. Closing now would only make Glint disappear.
                ui.set_update_stage(UpdateStage::Available);
                self.fail(
                    ui,
                    crate::lang::tr("找不到已下載的更新", "The downloaded update is gone"),
                );
            }
            UpdateStage::Ready => {
                ui.set_restarting(true);
                let weak = ui.as_weak();
                // Closing asks other parts of Glint, so nothing here may be borrowed then.
                slint::Timer::single_shot(Duration::ZERO, move || {
                    if let Some(ui) = weak.upgrade().filter(|_| !testing()) {
                        ui.invoke_close_window();
                    }
                });
            }
            UpdateStage::None => {}
        }
    }

    fn handle(&mut self, ui: &AppWindow, found: Found) {
        match found {
            Found::Checked(answered, version) => {
                if answered {
                    self.memory.latest = version.or(self.memory.latest);
                    self.memory.checked = now();
                    self.memory.save();
                }
                // The setting may have changed meanwhile, or another answer come first.
                if ui.get_auto_update() && ui.get_update_stage() == UpdateStage::None {
                    self.offer(ui);
                }
            }
            Found::Waiting(version) => show(ui, UpdateStage::Ready, version),
            Found::Progress(share) => {
                if ui.get_update_stage() == UpdateStage::Downloading {
                    ui.set_update_progress(share);
                }
            }
            // Cancelled just before it was done.
            Found::Downloaded(..) if ui.get_update_stage() != UpdateStage::Downloading => {}
            Found::Downloaded(version, Ok(Some(hash))) => {
                self.memory.ready = Some((version, hash));
                self.memory.tried = None;
                self.memory.save();
                show(ui, UpdateStage::Ready, version);
                ui.invoke_show_update();
            }
            // Cancelled, and another download has started since.
            Found::Downloaded(_, Ok(None)) => {}
            Found::Downloaded(version, Err(error)) => {
                show(ui, UpdateStage::Available, version);
                self.fail(
                    ui,
                    crate::say!(
                        "無法下載更新：{error}",
                        "Unable to download the update: {error}"
                    ),
                );
            }
        }
    }
}

/// Whether another process runs from this same file. Its files cannot be replaced meanwhile.
fn other_windows() -> bool {
    std::env::current_exe().is_ok_and(|own| shell_actions::runs_elsewhere(&own))
}

fn is_idle(ui: &AppWindow) -> bool {
    !(ui.get_loading()
        || ui.get_picking()
        || ui.get_editing()
        || ui.get_slideshow()
        || ui.get_fullscreen_mode())
}

fn check_when_idle(ui: slint::Weak<AppWindow>, updates: Rc<RefCell<Updates>>, wait: Duration) {
    slint::Timer::single_shot(wait, move || {
        let Some(window) = ui.upgrade() else {
            return;
        };
        if !window.get_auto_update() || window.get_update_stage() != UpdateStage::None {
            return;
        }
        if !is_idle(&window) {
            check_when_idle(ui, updates, RETRY);
            return;
        }
        let memory = Memory::load();
        updates.borrow_mut().memory = memory.clone();
        let (tx, portable) = (updates.borrow().tx.clone(), updates.borrow().portable);
        std::thread::spawn(move || look(memory, portable, &tx));
    });
}

pub(crate) fn install(ui: &AppWindow, tx: &Events) -> Rc<RefCell<Updates>> {
    let updates = Rc::new(RefCell::new(Updates {
        memory: Memory {
            latest: testing().then_some(Version([99, 0, 0])),
            ..Default::default()
        },
        cancelled: Arc::default(),
        portable: !installed() && !testing(),
        tx: tx.clone(),
    }));
    ui.set_update_by_hand(updates.borrow().portable);
    {
        let (weak, updates) = (ui.as_weak(), updates.clone());
        ui.on_update(move || {
            if let Some(ui) = weak.upgrade() {
                updates.borrow_mut().act(&ui);
            }
        });
    }
    {
        let (weak, updates) = (ui.as_weak(), updates.clone());
        ui.on_cancel_update(move || {
            updates.borrow().cancelled.store(true, Ordering::Relaxed);
            // The thread notices with the next piece, which may take a while.
            if let Some(ui) = weak.upgrade() {
                ui.invoke_hide_update();
                ui.set_update_stage(UpdateStage::Available);
            }
        });
    }
    {
        let (weak, updates) = (ui.as_weak(), updates.clone());
        ui.on_auto_update_chosen(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if !ui.get_auto_update() {
                ui.invoke_hide_update();
                if ui.get_update_stage() == UpdateStage::Downloading {
                    ui.invoke_cancel_update();
                }
            } else if !testing() {
                check_when_idle(weak.clone(), updates.clone(), RETRY);
            }
        });
    }
    if !undisturbed() {
        check_when_idle(ui.as_weak(), updates.clone(), SETTLED);
    }
    updates
}

pub(crate) fn handle(ui: &AppWindow, updates: &RefCell<Updates>, found: Found) {
    updates.borrow_mut().handle(ui, found);
}

#[cfg(windows)]
fn setup_command(setup: &Path, relaunch: Option<&Path>) -> Command {
    use std::os::windows::process::CommandExt;
    let mut command = Command::new(setup);
    command.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
    if let Some(photo) = relaunch {
        // A path cannot contain quotes.
        command.raw_arg(format!("/RELAUNCH=\"{}\"", photo.display()));
    }
    command
}

/// Never started, because `finish` stops before.
#[cfg(not(windows))]
fn setup_command(setup: &Path, _relaunch: Option<&Path>) -> Command {
    Command::new(setup)
}

/// Starts the installer of a version the user asked for, as the last thing Glint does.
pub(crate) fn finish(ui: &AppWindow, updates: &RefCell<Updates>, photo: Option<PathBuf>) {
    let updates = updates.borrow();
    if undisturbed() || updates.portable || !ui.get_auto_update() {
        return;
    }
    // Another window may have downloaded it, or have switched updates off since. Restart now was
    // chosen after that.
    if !ui.get_restarting() && !settings::updates_allowed() {
        return;
    }
    let mut memory = Memory::load();
    let Some((version, hash)) = memory.waiting().cloned() else {
        return;
    };
    // The last window to close installs it, or the next one that finds it waiting.
    if other_windows() {
        return;
    }
    let Some(setup) = intact(version, &hash) else {
        return;
    };
    memory.tried = Some(version);
    memory.save();
    let relaunch = ui
        .get_restarting()
        .then(|| photo.clone().unwrap_or_else(|| NO_PHOTO.into()));
    let started = setup_command(&setup, relaunch.as_deref()).spawn();
    if started.is_err() && ui.get_restarting() {
        // It was asked to come back, so it does, as the version it was.
        if let Ok(glint) = std::env::current_exe() {
            let _ = Command::new(glint).args(photo).spawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_three_numbers_and_compare_by_value() {
        assert!(Version::parse("1.10.0") > Version::parse("1.9.9"));
        assert_eq!(Version::parse("1.4.0").unwrap().to_string(), "1.4.0");
        for bad in [
            "",
            "1.4",
            "1.4.0.1",
            "1.4.0-rc1",
            "+1.4.0",
            "1..0",
            "1.4.x",
            "1/4.0.0",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        Version::running();
    }

    #[test]
    fn memory_survives_saving() {
        let memory = Memory {
            checked: 1_700_000_000,
            latest: Version::parse("1.5.0"),
            announced: Version::parse("1.4.0"),
            ready: Version::parse("1.5.0").map(|version| (version, "ab".into())),
            tried: Version::parse("1.4.0"),
        };
        assert_eq!(Memory::parse(&memory.text()), memory);
        assert_eq!(Memory::parse("latest=x\nready=1.5.0\n?"), Memory::default());
    }

    #[test]
    fn only_a_newer_version_not_tried_before_waits() {
        let with = |ready: &str, tried: &str| Memory {
            ready: Version::parse(ready).map(|version| (version, "ab".into())),
            tried: Version::parse(tried),
            ..Default::default()
        };
        assert!(with("99.0.0", "").waiting().is_some());
        assert!(with("99.0.0", "98.0.0").waiting().is_some());
        assert!(with("99.0.0", "99.0.0").waiting().is_none());
        assert!(with("0.1.0", "").waiting().is_none());
        assert!(
            with(env!("CARGO_PKG_VERSION"), "").waiting().is_none(),
            "installed already"
        );
        assert!(Memory::default().waiting().is_none());
    }

    #[test]
    fn github_is_asked_once_a_day() {
        let memory = Memory {
            checked: 10 * DAY,
            ..Default::default()
        };
        assert!(!memory.is_due(10 * DAY + 60));
        assert!(memory.is_due(11 * DAY));
        assert!(memory.is_due(9 * DAY), "the clock was set back");
        assert!(Memory::default().is_due(now()));
    }

    #[test]
    fn only_the_listed_hash_of_the_installer_counts() {
        let hash = "AB".repeat(32);
        let list = format!(
            "{}  other.exe\r\n{hash} *Glint-setup.exe\r\n",
            "0".repeat(64)
        );
        assert_eq!(
            listed_hash(&list, "Glint-setup.exe"),
            Some(hash.to_lowercase())
        );
        assert_eq!(listed_hash(&list, "setup.exe"), None);
        assert_eq!(listed_hash("abc  Glint-setup.exe", "Glint-setup.exe"), None);
    }

    #[test]
    #[cfg(windows)]
    fn the_photo_to_open_again_is_one_quoted_argument() {
        let command = setup_command(
            Path::new("setup.exe"),
            Some(Path::new(r"C:\我的 照片\a.jpg")),
        );
        let last = command
            .get_args()
            .last()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert_eq!(last, r#"/RELAUNCH="C:\我的 照片\a.jpg""#);
        assert_eq!(
            setup_command(Path::new("setup.exe"), None)
                .get_args()
                .count(),
            3
        );
    }

    /// Needs the network: `cargo test real_release -- --ignored`.
    #[test]
    #[ignore]
    fn the_real_release_downloads_and_matches() {
        let version = latest().unwrap().unwrap();
        let mut last = 0.;
        let (setup, hash) = fetch(version, |share| {
            last = share;
            true
        })
        .unwrap();
        assert_eq!((last, hash.len()), (1., 64));
        assert!(setup.starts_with(b"MZ"));
        assert!(fetch(version, |_| false).is_err());
    }
}
