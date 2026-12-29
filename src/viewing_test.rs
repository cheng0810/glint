//! Checks how photos are viewed, in a window of its own beside the long integration run.
use crate::{
    AppWindow,
    self_test::{photo_position, report_failures, snapshot},
};
use slint::{ComponentHandle, LogicalPosition};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// The folder it opens: a photo that is first decoded at half its size, two of a camera's
/// proportions, and one that is smaller than the window.
pub(crate) fn fixtures() -> PathBuf {
    let folder = PathBuf::from("test-output/檢視 相片");
    std::fs::create_dir_all(&folder).unwrap();
    let striped = |width, height, shade: u8| {
        image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([shade, (x * 255 / width) as u8, (y * 255 / height) as u8])
        })
    };
    for (name, width, height, shade) in [
        ("1.jpg", 6000, 4000, 40),
        ("2.png", 1440, 960, 90),
        ("3.png", 1440, 960, 140),
        ("4.png", 600, 360, 190),
    ] {
        let photo = striped(width, height, shade);
        photo.save(folder.join(name)).unwrap();
    }
    folder
}

/// The color on screen at a place.
fn seen(ui: &AppWindow, position: LogicalPosition) -> [u8; 3] {
    let shown = ui.window().take_snapshot().unwrap();
    let position = position.to_physical(ui.window().scale_factor());
    let pixel = shown.as_slice()[(position.y as u32 * shown.width() + position.x as u32) as usize];
    [pixel.r, pixel.g, pixel.b]
}

/// Whether the photo reaches into its corner, whose pixels are nearly without green and blue.
fn square(ui: &AppWindow, shade: u8) -> bool {
    let corner = photo_position(ui, (0., 0.));
    let [red, green, blue] = seen(ui, LogicalPosition::new(corner.x + 1.5, corner.y + 1.5));
    red.abs_diff(shade) < 12 && green < 12 && blue < 12
}

pub(crate) fn start(ui: &AppWindow) -> slint::Timer {
    report_failures();
    let timer = slint::Timer::default();
    let weak = ui.as_weak();
    let mut stage = 0;
    let started = Instant::now();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(200),
        move || {
            assert!(
                started.elapsed() < Duration::from_secs(90),
                "timed out at stage {stage}"
            );
            let ui = weak.unwrap();
            if ui.get_loading() || ui.get_picking() || ui.get_total() == 0 {
                return;
            }
            match stage {
                0 => ui.invoke_select_photo(1),
                1 => {
                    assert!(ui.get_display_scale() < 1.);
                    assert!(!square(&ui, 90), "a reduced photo has round corners");
                    ui.invoke_select_photo(3);
                }
                2 => {
                    assert_eq!(ui.get_display_scale(), 1.);
                    assert!(square(&ui, 190), "at 100% every pixel shows");
                    snapshot(&ui, "square-corners");
                    ui.set_fit(false);
                    ui.set_zoom(0.9);
                }
                3 => {
                    assert!(!square(&ui, 190));
                    std::fs::write("test-output/self-test.txt", "PASS: viewing\n").unwrap();
                    slint::quit_event_loop().unwrap();
                }
                _ => {}
            }
            stage += 1;
        },
    );
    timer
}
