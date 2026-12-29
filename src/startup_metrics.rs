//! Opt-in startup measurement. It takes the window's only render callback, which normal
//! launches leave to `first_look`.
use super::*;

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct FileTime {
    low: u32,
    high: u32,
}
#[cfg(windows)]
impl FileTime {
    fn ticks(&self) -> u64 {
        (self.high as u64) << 32 | self.low as u64
    }
}
#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut std::ffi::c_void;
    fn GetProcessTimes(
        process: *mut std::ffi::c_void,
        creation: *mut FileTime,
        exit: *mut FileTime,
        kernel: *mut FileTime,
        user: *mut FileTime,
    ) -> i32;
    fn GetSystemTimePreciseAsFileTime(time: *mut FileTime);
}

#[cfg(windows)]
fn now_ticks() -> u64 {
    let mut now = FileTime::default();
    unsafe {
        GetSystemTimePreciseAsFileTime(&mut now);
    }
    now.ticks()
}

/// The time in units of 100 nanoseconds, like that of Windows.
#[cfg(target_os = "linux")]
fn now_ticks() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| (time.as_nanos() / 100) as u64)
}

pub struct LaunchTrace {
    output: std::ffi::OsString,
    started: u64,
    main_enter_ms: f64,
}

/// Linux knows when a process started only to 10 ms, so the benchmark says when it asked for it,
/// in nanoseconds since 1970.
#[cfg(target_os = "linux")]
pub fn begin() -> Option<LaunchTrace> {
    let output = std::env::var_os("GLINT_BENCH")?;
    let entered = now_ticks();
    let started = std::env::var("GLINT_BENCH_STARTED").ok()?;
    let started = started.parse::<u64>().ok()? / 100;
    Some(LaunchTrace {
        output,
        started,
        main_enter_ms: entered.saturating_sub(started) as f64 / 10_000.,
    })
}

#[cfg(windows)]
pub fn begin() -> Option<LaunchTrace> {
    let output = std::env::var_os("GLINT_BENCH")?;
    let entered = now_ticks();
    let mut creation = FileTime::default();
    let mut exit = FileTime::default();
    let mut kernel = FileTime::default();
    let mut user = FileTime::default();
    if unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    } == 0
    {
        return None;
    }
    Some(LaunchTrace {
        output,
        started: creation.ticks(),
        main_enter_ms: entered.saturating_sub(creation.ticks()) as f64 / 10_000.,
    })
}

/// Sorts the samples.
fn median(samples: &mut [f64]) -> f64 {
    samples.sort_by(f64::total_cmp);
    let middle = samples.len() / 2;
    if samples.len() % 2 == 0 {
        (samples[middle - 1] + samples[middle]) / 2.
    } else {
        samples[middle]
    }
}

/// Opt-in browsing workload: `GLINT_BENCH_NAV=<steps>:<dwell milliseconds>`.
#[derive(Default)]
struct Navigation {
    steps: usize,
    dwell: Duration,
    started: Option<u64>,
    waiting: bool,
    samples: Vec<f64>,
    /// Until the photo or its preview is on screen.
    visible: Vec<f64>,
}
impl Navigation {
    fn from_env() -> Self {
        let parsed = std::env::var("GLINT_BENCH_NAV").ok().and_then(|value| {
            let (steps, dwell) = value.split_once(':')?;
            Some((steps.parse().ok()?, dwell.parse().ok()?))
        });
        let (steps, dwell) = parsed.unwrap_or((0, 0));
        Self {
            steps,
            dwell: Duration::from_millis(dwell),
            ..Self::default()
        }
    }

    fn finished(&self) -> bool {
        self.samples.len() >= self.steps
    }

    fn report(&self) -> String {
        if self.samples.is_empty() {
            return String::new();
        }
        let mut sorted = self.samples.clone();
        let median = median(&mut sorted);
        let visible = self::median(&mut self.visible.clone());
        format!(
            ",\"nav_visible_median_ms\":{visible:.3},\"nav_median_ms\":{median:.3},\"nav_max_ms\":{:.3},\"nav_total_ms\":{:.3}",
            sorted[sorted.len() - 1],
            sorted.iter().sum::<f64>()
        )
    }
}

/// Opt-in held arrow key: `GLINT_BENCH_HOLD=<photos to advance>`.
#[derive(Default)]
struct Hold {
    steps: usize,
    timer: slint::Timer,
    started: Option<u64>,
    end: i32,
    /// The last photo on screen and when it appeared.
    last: Option<(i32, u64)>,
    painted: usize,
    longest_gap_ms: f64,
}
impl Hold {
    fn from_env() -> Self {
        let steps = std::env::var("GLINT_BENCH_HOLD").ok();
        Self {
            steps: steps.and_then(|value| value.parse().ok()).unwrap_or(0),
            ..Self::default()
        }
    }

    fn start(&mut self, ui: &AppWindow, now: u64) {
        self.started = Some(now);
        self.last = Some((ui.get_current(), now));
        let weak = ui.as_weak();
        let end = (ui.get_current() + self.steps as i32).min(ui.get_total() - 1);
        self.end = end;
        // The usual keyboard repeat rate.
        let interval = Duration::from_millis(33);
        self.timer
            .start(slint::TimerMode::Repeated, interval, move || {
                if let Some(ui) = weak.upgrade() {
                    if ui.get_current() < end {
                        let text = slint::platform::Key::RightArrow.into();
                        ui.window().dispatch_event(
                            slint::platform::WindowEvent::KeyPressRepeated { text },
                        );
                    }
                }
            });
    }

    /// Counts photos that reached the screen. Returns the report after the last one.
    fn frame(&mut self, ui: &AppWindow, now: u64) -> Option<String> {
        let (started, (index, since)) = (self.started?, self.last?);
        let current = ui.get_current();
        if current != index {
            let gap = now.saturating_sub(since) as f64 / 10_000.;
            self.longest_gap_ms = self.longest_gap_ms.max(gap);
            self.painted += 1;
            self.last = Some((current, now));
        }
        if current < self.end {
            return None;
        }
        self.timer.stop();
        let total = now.saturating_sub(started) as f64 / 10_000.;
        Some(format!(
            ",\"hold_painted\":{},\"hold_step_ms\":{:.3},\"hold_longest_gap_ms\":{:.3}",
            self.painted,
            total / self.painted.max(1) as f64,
            self.longest_gap_ms
        ))
    }
}

fn navigate_after_dwell(ui: slint::Weak<AppWindow>, state: Rc<RefCell<Navigation>>) {
    let dwell = state.borrow().dwell;
    slint::Timer::single_shot(dwell, move || {
        let Some(ui) = ui.upgrade() else {
            return;
        };
        {
            let mut state = state.borrow_mut();
            state.waiting = false;
            state.started = Some(now_ticks());
        }
        ui.invoke_navigate(1);
        if !ui.get_loading() {
            // No photo remains. Exit without a report rather than sampling an unrelated frame.
            let _ = slint::quit_event_loop();
        }
    });
}

fn write_report(output: std::ffi::OsString, report: &str, extra: &str) {
    std::fs::write(output, format!("{{{report}{extra}}}")).expect("write startup metrics");
    slint::quit_event_loop().unwrap();
}

/// Polls because an unseen thumbnail strip renders no frame when its images arrive.
fn report_when_thumbnails_load(
    ui: slint::Weak<AppWindow>,
    started: u64,
    output: std::ffi::OsString,
    report: String,
) {
    let timer = Rc::new(slint::Timer::default());
    let keep_running = timer.clone();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(2),
        move || {
            let Some(ui) = ui.upgrade() else {
                return;
            };
            let thumbnails = ui.get_thumbnails();
            if thumbnails.row_count() > 0
                && thumbnails.iter().all(|thumb| thumb.image.size().width > 0)
            {
                let elapsed_ms = now_ticks().saturating_sub(started) as f64 / 10_000.;
                // Quitting is asynchronous; another tick must not write a later time.
                keep_running.stop();
                let extra = format!(",\"thumbnails_ready_ms\":{elapsed_ms:.3}");
                write_report(output.clone(), &report, &extra);
            }
        },
    );
}

pub fn install(
    ui: &AppWindow,
    trace: Option<LaunchTrace>,
) -> Result<(), Box<dyn std::error::Error>> {
    let Some(LaunchTrace {
        output,
        started,
        main_enter_ms,
    }) = trace
    else {
        return Ok(());
    };
    let ui_created_ms = now_ticks().saturating_sub(started) as f64 / 10_000.;
    let empty = std::env::var_os("GLINT_BENCH_EMPTY").is_some();
    let wait_for_thumbnails = std::env::var_os("GLINT_BENCH_THUMBNAILS").is_some();
    let navigation = Rc::new(RefCell::new(Navigation::from_env()));
    let mut hold = Hold::from_env();
    let mut held = String::new();
    let weak = ui.as_weak();
    let mut first_frame = None;
    let mut first_photo = None;
    let mut finished = false;
    let mut renderer_ready_ms = None;
    let mut before_render_ms = None;
    ui.window().set_rendering_notifier(move |state, _| {
        if finished {
            return;
        }
        let now = now_ticks();
        let elapsed_ms = now.saturating_sub(started) as f64 / 10_000.;
        if matches!(state, slint::RenderingState::RenderingSetup) {
            renderer_ready_ms = Some(elapsed_ms);
        }
        if matches!(state, slint::RenderingState::BeforeRendering) {
            before_render_ms.get_or_insert(elapsed_ms);
        }
        if !matches!(state, slint::RenderingState::AfterRendering) {
            return;
        }
        let first = *first_frame.get_or_insert(elapsed_ms);
        let ready = empty
            || weak
                .upgrade()
                .is_some_and(|ui| ui.get_image_width() > 0 && !ui.get_loading());
        if ready || weak.upgrade().is_some_and(|ui| ui.get_preview_shown()) {
            let mut navigation = navigation.borrow_mut();
            if let Some(step_started) = navigation.started {
                if navigation.visible.len() == navigation.samples.len() {
                    let visible = now.saturating_sub(step_started) as f64 / 10_000.;
                    navigation.visible.push(visible);
                }
            }
        }
        if hold.started.is_some() {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if !ready && !ui.get_preview_shown() {
                return;
            }
            let Some(report) = hold.frame(&ui, now) else {
                return;
            };
            held = report;
        } else if !ready {
            return;
        }
        let photo_ms = *first_photo.get_or_insert(elapsed_ms);
        if hold.steps > 0 && hold.started.is_none() {
            if let Some(ui) = weak.upgrade() {
                hold.start(&ui, now);
            }
            return;
        }
        if !empty {
            let mut navigation_state = navigation.borrow_mut();
            if let Some(step_started) = navigation_state.started.take() {
                navigation_state
                    .samples
                    .push(now.saturating_sub(step_started) as f64 / 10_000.);
            }
            if !navigation_state.finished() {
                if !navigation_state.waiting {
                    navigation_state.waiting = true;
                    drop(navigation_state);
                    navigate_after_dwell(weak.clone(), navigation.clone());
                }
                return;
            }
        }
        finished = true;
        let photo = if empty {
            String::new()
        } else {
            format!(",\"first_photo_frame_ms\":{photo_ms:.3}")
        };
        let renderer = renderer_ready_ms.unwrap_or(0.);
        let before = before_render_ms.unwrap_or(0.);
        let browsing = navigation.borrow().report();
        let report = format!(
            "\"main_enter_ms\":{main_enter_ms:.3},\"ui_created_ms\":{ui_created_ms:.3},\"renderer_ready_ms\":{renderer:.3},\"before_render_ms\":{before:.3},\"first_frame_ms\":{first:.3}{photo}{browsing}{held}"
        );
        let output = output.clone();
        let wait_for_thumbnails = wait_for_thumbnails && !empty;
        let weak = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if wait_for_thumbnails {
                report_when_thumbnails_load(weak, started, output, report);
            } else {
                write_report(output, &report, "");
            }
        });
    })?;
    Ok(())
}
