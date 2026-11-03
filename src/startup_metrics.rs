//! Opt-in startup measurement. Normal launches do not install a render callback.
use super::*;

#[repr(C)]
#[derive(Default)]
struct FileTime {
    low: u32,
    high: u32,
}
impl FileTime {
    fn ticks(&self) -> u64 {
        (self.high as u64) << 32 | self.low as u64
    }
}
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

fn now_ticks() -> u64 {
    let mut now = FileTime::default();
    unsafe {
        GetSystemTimePreciseAsFileTime(&mut now);
    }
    now.ticks()
}

pub struct LaunchTrace {
    output: std::ffi::OsString,
    started: u64,
    main_enter_ms: f64,
}

pub fn begin() -> Option<LaunchTrace> {
    let output = std::env::var_os("PHOTO_VIEWER_BENCH")?;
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
    let empty = std::env::var_os("PHOTO_VIEWER_BENCH_EMPTY").is_some();
    let weak = ui.as_weak();
    let mut first_frame = None;
    let mut finished = false;
    let mut renderer_ready_ms = None;
    let mut before_render_ms = None;
    ui.window().set_rendering_notifier(move |state, _| {
        if finished { return; }
        let elapsed_ms = now_ticks().saturating_sub(started) as f64 / 10_000.;
        if matches!(state, slint::RenderingState::RenderingSetup) { renderer_ready_ms = Some(elapsed_ms); }
        if matches!(state, slint::RenderingState::BeforeRendering) { before_render_ms.get_or_insert(elapsed_ms); }
        if !matches!(state, slint::RenderingState::AfterRendering) { return; }
        let first = *first_frame.get_or_insert(elapsed_ms);
        if empty || weak.upgrade().is_some_and(|ui| ui.get_image_width() > 0 && !ui.get_loading()) {
            finished = true;
            let photo = if empty { String::new() } else { format!(",\"first_photo_frame_ms\":{elapsed_ms:.3}") };
            let renderer = renderer_ready_ms.unwrap_or(0.);
            let before = before_render_ms.unwrap_or(0.);
            let report = format!("{{\"main_enter_ms\":{main_enter_ms:.3},\"ui_created_ms\":{ui_created_ms:.3},\"renderer_ready_ms\":{renderer:.3},\"before_render_ms\":{before:.3},\"first_frame_ms\":{first:.3}{photo}}}");
            let output = output.clone();
            let _ = slint::invoke_from_event_loop(move || {
                std::fs::write(output, report).expect("write startup metrics");
                slint::quit_event_loop().unwrap();
            });
        }
    })?;
    Ok(())
}
