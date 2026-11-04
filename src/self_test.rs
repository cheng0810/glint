//! Opt-in integration harness; calls component APIs, not operating-system input.
use super::*;

pub fn fixtures() -> PathBuf {
    let folder = PathBuf::from("test-output/自動測試 相片");
    std::fs::create_dir_all(&folder).unwrap();
    let landscape = image::RgbImage::from_fn(1400, 900, |x, y| {
        if (x as i64 - 1000).pow(2) + (y as i64 - 230).pow(2) < 110_i64.pow(2) {
            image::Rgb([237, 197, 130])
        } else if y > 800_u32.saturating_sub(x / 2) {
            image::Rgb([52, 91, 104])
        } else if y > (x as i32 - 430).unsigned_abs() + 240 {
            image::Rgb([76, 119, 123])
        } else {
            image::Rgb([24, 46, 66])
        }
    });
    use image::ImageEncoder;
    let file = std::fs::File::create(folder.join("01-landscape.jpg")).unwrap();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new(file);
    encoder
        .set_exif_metadata(photo_info::fixture_exif())
        .unwrap();
    encoder
        .write_image(
            landscape.as_raw(),
            1400,
            900,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    image::RgbImage::from_pixel(600, 900, image::Rgb([189, 121, 94]))
        .save(folder.join("02-portrait.png"))
        .unwrap();
    std::fs::write(folder.join("03-corrupt.jpg"), "intentionally invalid image").unwrap();
    for i in 4..=15 {
        image::RgbImage::from_pixel(80, 60, image::Rgb([30 + i * 10, 80, 120]))
            .save(folder.join(format!("{i:02}-extra.png")))
            .unwrap();
    }
    folder
}

fn snapshot(ui: &AppWindow, name: &str) {
    let pixels = ui.window().take_snapshot().expect("window snapshot");
    image::save_buffer(
        format!("test-output/{name}.png"),
        pixels.as_bytes(),
        pixels.width(),
        pixels.height(),
        image::ColorType::Rgba8,
    )
    .unwrap();
}

fn check_crop_cursors(ui: &AppWindow) {
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    let width = ui.get_image_width() as f32 * ui.get_display_scale();
    let height = ui.get_image_height() as f32 * ui.get_display_scale();
    let origin = (
        16. + (size.width - 300. - width) / 2. + ui.get_pan_x(),
        84. + (size.height - 108. - height) / 2. + ui.get_pan_y(),
    );
    for (x, y, expected) in [
        (ui.get_crop_x(), ui.get_crop_y(), "BuiltIn(NwseResize)"),
        (
            ui.get_crop_x() + ui.get_crop_w(),
            ui.get_crop_y(),
            "BuiltIn(NeswResize)",
        ),
        (
            ui.get_crop_x(),
            ui.get_crop_y() + ui.get_crop_h(),
            "BuiltIn(NeswResize)",
        ),
        (
            ui.get_crop_x() + ui.get_crop_w(),
            ui.get_crop_y() + ui.get_crop_h(),
            "BuiltIn(NwseResize)",
        ),
        (
            ui.get_crop_x() + ui.get_crop_w() / 2.,
            ui.get_crop_y() + ui.get_crop_h() / 2.,
            "BuiltIn(Move)",
        ),
        (0.02, 0.02, "BuiltIn(Crosshair)"),
    ] {
        ui.window()
            .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(origin.0 + x * width, origin.1 + y * height),
            });
        assert_eq!(
            format!("{:?}", ui.get_canvas_cursor()),
            expected,
            "crop cursor at {x}, {y}"
        );
    }
}

fn assert_photo_cursor(ui: &AppWindow, point: (f32, f32), expected: &str) {
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    let width = ui.get_image_width() as f32 * ui.get_display_scale();
    let height = ui.get_image_height() as f32 * ui.get_display_scale();
    let canvas_width = size.width
        - if (ui.get_editing() && ui.get_editor_panel_open()) || ui.get_info_open() {
            300.
        } else {
            32.
        };
    let position = slint::LogicalPosition::new(
        16. + (canvas_width - width) / 2. + ui.get_pan_x() + point.0 * width,
        84. + (size.height - 108. - height) / 2. + ui.get_pan_y() + point.1 * height,
    );
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerMoved { position });
    assert_eq!(
        format!("{:?}", ui.get_canvas_cursor()),
        expected,
        "cursor at {point:?}"
    );
}

fn check_annotation_cursors(ui: &AppWindow) {
    let left = ui.get_selection_x();
    let top = ui.get_selection_y();
    let right = left + ui.get_selection_w();
    let bottom = top + ui.get_selection_h();
    for (point, expected) in [
        ((left, top), "BuiltIn(NwseResize)"),
        ((right, top), "BuiltIn(NeswResize)"),
        ((left, bottom), "BuiltIn(NeswResize)"),
        ((right, bottom), "BuiltIn(NwseResize)"),
        (((left + right) / 2., (top + bottom) / 2.), "BuiltIn(Move)"),
    ] {
        assert_photo_cursor(ui, point, expected);
    }
}

fn photo_position(ui: &AppWindow, point: (f32, f32)) -> slint::LogicalPosition {
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    let width = ui.get_image_width() as f32 * ui.get_display_scale();
    let height = ui.get_image_height() as f32 * ui.get_display_scale();
    let canvas_width = size.width
        - if (ui.get_editing() && ui.get_editor_panel_open()) || ui.get_info_open() {
            300.
        } else {
            32.
        };
    slint::LogicalPosition::new(
        16. + canvas_width / 2. + ui.get_pan_x() + (point.0 - 0.5) * width,
        84. + (size.height - 108.) / 2. + ui.get_pan_y() + (point.1 - 0.5) * height,
    )
}

fn check_wheel_anchor(ui: &AppWindow, point: (f32, f32), delta: f32) {
    let before = photo_position(ui, point);
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerMoved { position: before });
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position: before,
            delta_x: 0.,
            delta_y: delta,
        });
    let after = photo_position(ui, point);
    assert!(
        (before.x - after.x).abs() < 0.1 && (before.y - after.y).abs() < 0.1,
        "wheel must anchor the source detail: {before:?} -> {after:?}"
    );
}

fn press_key(ui: &AppWindow, text: slint::SharedString) {
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::KeyPressed { text: text.clone() });
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::KeyReleased { text });
}

fn replace_focused_text(ui: &AppWindow, text: &str) {
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::KeyPressed {
            text: slint::platform::Key::Control.into(),
        });
    press_key(ui, "a".into());
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::KeyReleased {
            text: slint::platform::Key::Control.into(),
        });
    press_key(ui, text.into());
}

fn drag_canvas_by(ui: &AppWindow, dx: f32, dy: f32) {
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    let width = size.width
        - if (ui.get_editing() && ui.get_editor_panel_open()) || ui.get_info_open() {
            300.
        } else {
            32.
        };
    let start = slint::LogicalPosition::new(16. + width / 2., 84. + (size.height - 108.) / 2.);
    let end = slint::LogicalPosition::new(start.x + dx, start.y + dy);
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerMoved { position: start });
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerPressed {
            position: start,
            button: slint::platform::PointerEventButton::Left,
        });
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerMoved { position: end });
    ui.window()
        .dispatch_event(slint::platform::WindowEvent::PointerReleased {
            position: end,
            button: slint::platform::PointerEventButton::Left,
        });
}

fn check_thumbnail_stability(ui: &AppWindow, action: impl FnOnce()) {
    let model = ui.get_thumbnails();
    let images: Vec<_> = model.iter().map(|thumb| thumb.image).collect();
    action();
    let after = ui.get_thumbnails();
    assert!(
        model == after,
        "switching photos must retain the thumbnail model"
    );
    assert_eq!(images.len(), after.row_count());
    for (row, image) in images.into_iter().enumerate() {
        let actual = after.row_data(row).unwrap().image;
        assert_eq!(
            actual.size(),
            image.size(),
            "thumbnail {row} changed dimensions during selection"
        );
        // Slint intentionally reports Image::default() != Image::default().
        if image.size().width > 0 {
            assert_eq!(
                actual, image,
                "thumbnail {row} was cleared/replaced during selection"
            );
        }
    }
}

pub fn start(ui: &AppWindow, drop_event: opening::DropHandler) -> slint::Timer {
    std::fs::write("test-output/self-test.txt", "RUNNING\n").unwrap();
    let default_panic_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::fs::write("test-output/self-test.txt", format!("FAIL: {info}"));
        default_panic_hook(info);
        std::process::exit(1);
    }));
    let timer = slint::Timer::default();
    let weak = ui.as_weak();
    let mut stage = 0;
    let mut scale_before_dock = 0.;
    let mut source_bytes = Vec::new();
    let mut duplicate_origin = (0., 0.);
    let mut manipulation_bounds = (0., 0., 0., 0.);
    let started = std::time::Instant::now();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(300), move || {
        assert!(started.elapsed() < Duration::from_secs(90), "self-test timed out at stage {stage}");
        let ui = weak.upgrade().unwrap();
        if ui.get_loading() || ui.get_picking() || ui.get_edit_busy() || (stage < 45 && ui.get_total() == 0) { return; }
        let size = ui.window().size().to_logical(ui.window().scale_factor());
        let move_pointer = |x, y| ui.window().dispatch_event(slint::platform::WindowEvent::PointerMoved { position: slint::LogicalPosition::new(x, y) });
        let click=|x,y| {
            let position=slint::LogicalPosition::new(x,y);
            move_pointer(x,y);
            ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position,button:slint::platform::PointerEventButton::Left});
            ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position,button:slint::platform::PointerEventButton::Left});
        };
        let drag_photo=|from:(f32,f32),to:(f32,f32)| {
            let width=ui.get_image_width() as f32*ui.get_display_scale();
            let height=ui.get_image_height() as f32*ui.get_display_scale();
            let origin=(16.+(size.width-300.-width)/2.+ui.get_pan_x(),
                        84.+(size.height-108.-height)/2.+ui.get_pan_y());
            let start=slint::LogicalPosition::new(origin.0+from.0*width,origin.1+from.1*height);
            let end=slint::LogicalPosition::new(origin.0+to.0*width,origin.1+to.1*height);
            move_pointer(start.x,start.y);
            let cursor=ui.get_canvas_cursor();
            ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position:start,button:slint::platform::PointerEventButton::Left});
            move_pointer(end.x,end.y);
            assert_eq!(ui.get_canvas_cursor(),cursor,"drag cursor must remain stable while the preview renders");
            ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position:end,button:slint::platform::PointerEventButton::Left});
        };
        match stage {
            0 => {
                // Wait for the first two thumbnails so this catches the original clear-and-reload bug.
                if (0..2).any(|row| ui.get_thumbnails().row_data(row).is_none_or(|t| t.image.size().width == 0)) { return; }
                assert_eq!(ui.get_image_width(), 1400);
                assert_eq!(ui.get_total(), 15);
                assert!(ui.get_backdrop().size().width > 0);
                snapshot(&ui, "viewer");
                check_thumbnail_stability(&ui, || ui.invoke_navigate(1));
            }
            1 => {
                assert_eq!(ui.get_current(), 1);
                assert_eq!((ui.get_image_width(), ui.get_image_height()), (600, 900));
                ui.set_fit(false); ui.set_zoom(1.5); ui.set_pan_x(40.); ui.set_pan_y(20.);
            }
            2 => { snapshot(&ui, "zoom"); ui.invoke_reset_view(); assert!(ui.get_fit()); assert_eq!(ui.get_pan_x(), 0.); ui.invoke_navigate(1); }
            3 => {
                assert!(ui.get_status().contains("無法讀取"));
                assert_eq!(ui.get_image_width(), 0);
                check_thumbnail_stability(&ui, || {
                    ui.invoke_select_photo(0); ui.invoke_select_photo(1); ui.invoke_select_photo(0);
                });
            }
            4 => {
                assert_eq!(ui.get_current(), 0);
                assert_eq!(ui.get_image_width(), 1400);
                ui.window().set_size(slint::LogicalSize::new(800., 520.));
            }
            5 => {
                assert_photo_cursor(&ui,(0.5,0.5),"BuiltIn(Default)");
                snapshot(&ui, "compact"); ui.invoke_navigate(-1); assert_eq!(ui.get_current(), 0);
            }
            6 => {
                assert!(!ui.get_dock_visible(), "dock must start hidden");
                scale_before_dock = ui.get_display_scale();
                move_pointer(size.width / 2., size.height - 5.);
            }
            7 => {
                assert!(ui.get_dock_visible(), "bottom edge should reveal dock");
                assert_eq!(ui.get_display_scale(), scale_before_dock, "dock must not shrink photo");
                snapshot(&ui, "dock-open");
                move_pointer(size.width / 2. - 220., size.height - 64.);
            }
            8 | 9 => { assert!(ui.get_dock_visible(), "hovering thumbnails must keep dock open"); }
            10 => {
                assert!(ui.get_dock_visible(), "dock must stay open beyond the hide delay");
                let position = slint::LogicalPosition::new(size.width / 2. - 220., size.height - 64.);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed { position, button: slint::platform::PointerEventButton::Left });
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased { position, button: slint::platform::PointerEventButton::Left });
            }
            11 => {
                assert_eq!(ui.get_current(), 1, "pointer click must select second thumbnail");
                assert!(ui.get_dock_visible(), "selecting a photo must not dismiss dock");
                check_thumbnail_stability(&ui, || ui.invoke_select_photo(0));
            }
            12 => { move_pointer(size.width / 2., size.height / 2.); }
            13 => { assert!(ui.get_dock_visible(), "dock should allow time to re-enter"); }
            14 => {}
            15 => {
                assert!(!ui.get_dock_visible(), "dock must hide after leaving");
                assert_eq!(ui.get_display_scale(), scale_before_dock);
                snapshot(&ui, "dock-hidden");
                move_pointer(size.width / 2., size.height - 5.);
            }
            16 => {
                assert!(ui.get_dock_visible());
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerExited);
            }
            17 | 18 => {}
            19 => { assert!(!ui.get_dock_visible(), "leaving the window must also hide dock"); }
            20 => {move_pointer(size.width/2.,size.height-5.);}
            21 => {click(size.width/2.+288.,size.height-64.);}
            22 => {
                assert_eq!(ui.get_current(),8,"rightmost thumbnail must select photo 9");
                assert!(ui.get_thumbnails().iter().any(|t|t.index==9),"edge selection must expose the next photo");
                snapshot(&ui,"dock-edge");
                click(size.width/2.+352.,size.height-64.);
            }
            23 => {
                assert_eq!(ui.get_current(),9,"dock next button must advance without leaving the dock");
                let last=ui.get_thumbnails().iter().last().unwrap().index;
                ui.invoke_select_photo(last);
            }
            24 => {
                let last=ui.get_thumbnails().iter().last().unwrap().index;
                ui.invoke_select_photo(last);
            }
            25 => {
                assert_eq!(ui.get_current(),14,"repeated edge selections must reach the final photo");
                click(size.width/2.+352.,size.height-64.);
                assert_eq!(ui.get_current(),14,"next button must stop at the actual final photo");
                let first=ui.get_thumbnails().row_data(0).unwrap().index;
                ui.invoke_select_photo(first);
                assert!(ui.get_thumbnails().row_data(0).unwrap().index<first,"left edge must expose earlier photos");
                ui.invoke_select_photo(0);
                move_pointer(size.width/2.,size.height/2.);
            }
            26 => {
                source_bytes=std::fs::read("test-output/自動測試 相片/01-landscape.jpg").unwrap();
                ui.window().set_size(slint::LogicalSize::new(1120.,760.));
                ui.invoke_enter_editor();
            }
            27 => {
                assert!(ui.get_editing());assert!(!ui.get_edit_dirty());assert!(!ui.get_dock_visible());
                assert_photo_cursor(&ui,(0.5,0.5),"BuiltIn(Default)");
                ui.set_space_pan(true);
                assert_photo_cursor(&ui,(0.5,0.5),"BuiltIn(Default)");
                ui.set_space_pan(false);
                snapshot(&ui,"editor-geometry");ui.invoke_edit_action(0);
                assert_photo_cursor(&ui,(0.5,0.5),"BuiltIn(Progress)");
            }
            28 => {assert_eq!((ui.get_image_width(),ui.get_image_height()),(900,1400));ui.invoke_edit_action(3);}
            29 => {
                assert_eq!(ui.get_image_width(),1400);assert!(!ui.get_edit_dirty());
                ui.invoke_edit_action(7);
                check_crop_cursors(&ui);
                ui.set_fit(false);ui.set_zoom(0.4);
                check_crop_cursors(&ui);
                ui.invoke_reset_view();
                let w=ui.get_image_width() as f32*ui.get_display_scale();
                let h=ui.get_image_height() as f32*ui.get_display_scale();
                let x=16.+(size.width-300.-w)/2.;
                let y=84.+(size.height-108.-h)/2.;
                let a=slint::LogicalPosition::new(x+0.05*w,y+0.05*h);
                let b=slint::LogicalPosition::new(x+0.85*w,y+0.85*h);
                move_pointer(a.x,a.y);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position:a,button:slint::platform::PointerEventButton::Left});
                move_pointer(b.x,b.y);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position:b,button:slint::platform::PointerEventButton::Left});
                assert_eq!((ui.get_image_width(),ui.get_image_height()),(1400,900),"dragging a crop must not apply it");
                let weak=ui.as_weak();
                slint::Timer::single_shot(Duration::from_millis(180),move || {
                    let ui=weak.upgrade().unwrap();
                    snapshot(&ui,"editor-crop-pending");
                    ui.invoke_edit_action(8);
                });
            }
            30 => {assert_eq!((ui.get_image_width(),ui.get_image_height()),(1120,720));ui.invoke_edit_action(3);}
            31 => {
                ui.set_edit_tab(1);ui.set_edit_tool(0);
                for value in [5.,10.,20.] {ui.set_brightness(value);ui.invoke_adjust_preview();}
                assert!(ui.get_edit_busy());
            }
            32 => {
                assert!(ui.get_edit_dirty());
                let source=read_image(Path::new("test-output/自動測試 相片/01-landscape.jpg")).unwrap().into_rgba8();
                let expected=editing::render(&source,&[editing::Edit::Adjust {brightness:20,contrast:0.,saturation:100.}]).unwrap();
                assert_eq!(ui.get_photo().to_rgba8().unwrap().as_bytes(),expected.as_raw(),"latest slider value must render while previous work is busy");
                snapshot(&ui,"editor-adjust");ui.invoke_edit_action(3);
            }
            33 => {assert!(!ui.get_edit_dirty());assert!(ui.get_can_redo());ui.invoke_edit_action(4);}
            34 => {
                assert!(ui.get_edit_dirty());
                ui.set_edit_tab(2);ui.set_edit_tool(4);ui.set_annotation_text("照片 Test".into());
                ui.invoke_edit_pointer(0,0.1,0.1);ui.invoke_edit_pointer(2,0.1,0.1);
            }
            35 => {
                ui.invoke_finish_text();
                ui.set_edit_tool(2);
                assert_photo_cursor(&ui,(0.5,0.5),"BuiltIn(Crosshair)");
                ui.invoke_edit_pointer(0,0.1,0.5);ui.invoke_edit_pointer(1,0.2,0.6);ui.invoke_edit_pointer(2,0.3,0.5);
            }
            36 => {
                assert_eq!(ui.get_edit_tool(),2,"brush must stay active for continuous strokes");
                ui.set_edit_tool(3);
                ui.invoke_edit_pointer(0,0.2,0.7);ui.invoke_edit_pointer(2,0.5,0.6);
            }
            37 => {snapshot(&ui,"editor-annotations");ui.window().set_size(slint::LogicalSize::new(800.,660.));}
            38 => {snapshot(&ui,"editor-compact");ui.invoke_save_edit();}
            39 => {
                assert!(!ui.get_edit_dirty(),"successful export must mark current history as saved");
                assert!(ui.get_status().starts_with("已另存"),"{}",ui.get_status());
                let out=image::open(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                assert_eq!((out.width(),out.height()),(1400,900));
                assert_eq!(std::fs::read("test-output/自動測試 相片/01-landscape.jpg").unwrap(),source_bytes,"export must not modify the original");
                ui.invoke_edit_action(0);
            }
            40 => {ui.invoke_leave_editor();assert!(ui.get_confirm_discard());snapshot(&ui,"editor-discard");ui.invoke_confirm_leave(false);assert!(ui.get_editing());}
            41 => {ui.invoke_leave_editor();ui.invoke_confirm_leave(true);}
            42 => {assert!(!ui.get_editing());assert_eq!((ui.get_image_width(),ui.get_image_height()),(1400,900));}
            43 => {ui.window().set_size(slint::LogicalSize::new(800.,520.));}
            44 => {
                ui.set_total(0); ui.set_current(-1); ui.set_photo(slint::Image::default()); ui.set_backdrop(slint::Image::default());
                ui.set_image_width(0); ui.set_image_height(0);
                ui.set_filename("PhotoViewer".into()); ui.set_folder_label("".into());
                ui.set_status("".into());
            }
            45 => { snapshot(&ui, "empty"); },
            46 => {
                use slint::winit_030::winit::event::WindowEvent::*;
                let path=PathBuf::from("test-output/自動測試 相片/02-portrait.png");
                drop_event(&HoveredFile(path.clone()));assert!(ui.get_dragging_file());
                snapshot(&ui,"drop-hover");
                drop_event(&HoveredFileCancelled);assert!(!ui.get_dragging_file());
                drop_event(&DroppedFile(path));assert!(!ui.get_dragging_file());
            }
            47 => {
                assert_eq!(ui.get_current(),1);assert_eq!(ui.get_total(),15);
                assert_eq!((ui.get_image_width(),ui.get_image_height()),(600,900));
                assert!(ui.get_filename().ends_with("02-portrait.png"));
                assert_eq!(ui.get_thumbnails().row_count(),9);
                ui.invoke_navigate(-1);
            }
            48 => {
                assert_eq!(ui.get_image_width(),1400);
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("test-output/自動測試 相片/03-corrupt.jpg")));
            }
            49 => {
                assert_eq!(ui.get_image_width(),0);assert!(ui.get_status().contains("無法讀取"));
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("Cargo.toml")));
            }
            50 => {
                assert!(ui.get_status().contains("目前支援"));
                assert_eq!(ui.get_current(),2,"unsupported drops must retain the current album");
                for file in ["01-landscape.jpg","02-portrait.png"] {
                    drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("test-output/自動測試 相片").join(file)));
                }
            }
            51 => {assert_eq!(ui.get_current(),1,"latest rapid drop must win");assert_eq!(ui.get_image_width(),600);ui.invoke_enter_editor();}
            52 => {ui.invoke_edit_action(0);}
            53 => {
                assert!(ui.get_edit_dirty());
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("test-output/自動測試 相片/01-landscape.jpg")));
                assert!(ui.get_editing());assert!(ui.get_edit_dirty());assert_eq!(ui.get_current(),1);
                assert!(ui.get_status().contains("請先退出編輯"));
                ui.invoke_leave_editor();ui.invoke_confirm_leave(true);
            }
            54 => {
                assert!(!ui.get_editing());assert_eq!(ui.get_image_width(),600);
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("test-output/自動測試 相片")));
            }
            55 => {assert_eq!(ui.get_current(),0);assert_eq!(ui.get_image_width(),1400);snapshot(&ui,"drop-opened");}
            56 => {ui.window().set_size(slint::LogicalSize::new(1120.,760.));ui.invoke_enter_editor();}
            57 => {
                ui.invoke_edit_action(7);
                ui.set_crop_ratio(2);ui.invoke_crop_ratio_changed();
                assert!((ui.get_crop_w()*1400.-ui.get_crop_h()*900.).abs()<1.);
                let old=(ui.get_crop_x(),ui.get_crop_y());
                ui.invoke_edit_pointer(0,0.5,0.5);ui.invoke_edit_pointer(2,0.55,0.55);
                assert!(ui.get_crop_x()>old.0 && ui.get_crop_y()>old.1,"crop interior drag must move its rectangle");
                snapshot(&ui,"crop-square");
                ui.invoke_edit_action(9);
                assert!(!ui.get_crop_active());assert!(!ui.get_edit_dirty());
                assert_eq!((ui.get_image_width(),ui.get_image_height()),(1400,900));
            }
            58 => {
                ui.set_edit_tab(2);ui.invoke_choose_tool(4);
                assert_photo_cursor(&ui,(0.15,0.2),"BuiltIn(Text)");
                ui.set_annotation_text("原始標註".into());
                ui.invoke_edit_pointer(0,0.15,0.2);ui.invoke_edit_pointer(2,0.15,0.2);
            }
            59 => {
                ui.invoke_finish_text();
                assert_eq!(ui.get_selected_kind(),1);
                check_annotation_cursors(&ui);
                ui.set_fit(false);ui.set_zoom(0.4);
                check_annotation_cursors(&ui);
                ui.invoke_reset_view();
                let x=ui.get_selection_x()+ui.get_selection_w()/2.;
                let y=ui.get_selection_y()+ui.get_selection_h()/2.;
                drag_photo((x,y),(x+0.1,y+0.1));
            }
            60 => {
                assert!((ui.get_selection_x()-0.25).abs()<0.001,"text must move without adding another object");
                let width=ui.get_selection_w();
                let height=ui.get_selection_h();
                let right=ui.get_selection_x()+width;
                let bottom=ui.get_selection_y()+height;
                drag_photo((right,bottom),(right+width*0.5,bottom+height*0.5));
                assert!(ui.get_selection_w()>width*1.4,"text corner must resize the object");
                assert!((ui.get_text_size()-72.).abs()<0.1,"property panel must track resized text");
                ui.set_annotation_text("可移動的文字".into());ui.set_ink(1);ui.set_text_size(90.);
                ui.invoke_annotation_changed();
            }
            61 => {
                snapshot(&ui,"annotation-text-selected");
                ui.invoke_edit_action(3);
            }
            62 => {
                let x=0.26;let y=0.31;
                assert_photo_cursor(&ui,(x,y),"BuiltIn(Move)");
                assert_photo_cursor(&ui,(0.95,0.05),"BuiltIn(Default)");
                ui.invoke_edit_pointer(0,x,y);ui.invoke_edit_pointer(2,x,y);
                assert_eq!(ui.get_annotation_text(),"原始標註","undo must restore content and style");
                assert_eq!(ui.get_ink(),0);
            }
            63 => {ui.invoke_edit_action(4);}
            64 => {
                ui.invoke_edit_pointer(0,0.26,0.31);ui.invoke_edit_pointer(2,0.26,0.31);
                assert_eq!(ui.get_annotation_text(),"可移動的文字");
                assert_eq!(ui.get_ink(),1);
            }
            65 => {ui.invoke_edit_action(10);}
            66 => {
                assert!(!ui.get_has_selection());
                assert_photo_cursor(&ui,(0.26,0.31),"BuiltIn(Default)");
                ui.invoke_edit_action(3);
            }
            67 => {
                ui.invoke_edit_pointer(0,0.26,0.31);ui.invoke_edit_pointer(2,0.26,0.31);
                assert_eq!(ui.get_selected_kind(),1,"undo deletion must restore selectable text");
            }
            68 => {
                ui.invoke_choose_tool(3);ui.set_ink(0);
                assert_photo_cursor(&ui,(0.3,0.6),"BuiltIn(Crosshair)");
                ui.invoke_edit_pointer(0,0.2,0.6);ui.invoke_edit_pointer(2,0.5,0.6);
            }
            69 => {
                assert_eq!(ui.get_selected_kind(),2);
                assert_photo_cursor(&ui,(0.2,0.6),"BuiltIn(Crosshair)");
                assert_photo_cursor(&ui,(0.5,0.6),"BuiltIn(Crosshair)");
                assert_photo_cursor(&ui,(0.35,0.6),"BuiltIn(Move)");
                ui.invoke_edit_pointer(0,0.5,0.6);ui.invoke_edit_pointer(2,0.6,0.8);
            }
            70 => {
                assert!((ui.get_selection_to_x()-0.6).abs()<0.001 && (ui.get_selection_to_y()-0.8).abs()<0.001,"arrow end handle must change direction");
                assert_photo_cursor(&ui,(0.22,0.78),"BuiltIn(Default)");
                ui.invoke_choose_tool(5);
                assert_photo_cursor(&ui,(0.65,0.15),"BuiltIn(Crosshair)");
                ui.invoke_edit_pointer(0,0.65,0.15);ui.invoke_edit_pointer(2,0.85,0.35);
            }
            71 => {
                assert_eq!(ui.get_selected_kind(),3);
                check_annotation_cursors(&ui);
                ui.invoke_edit_pointer(0,0.85,0.35);ui.invoke_edit_pointer(2,0.9,0.4);
            }
            72 => {
                assert!((ui.get_selection_w()-0.25).abs()<0.001);
                ui.set_ink(4);ui.set_brush_size(12.);ui.set_ink_opacity(70.);ui.invoke_annotation_changed();
            }
            73 => {
                ui.invoke_choose_tool(6);
                assert_photo_cursor(&ui,(0.65,0.5),"BuiltIn(Crosshair)");
                ui.invoke_edit_pointer(0,0.65,0.5);ui.invoke_edit_pointer(2,0.9,0.8);
            }
            74 => {
                check_annotation_cursors(&ui);
                snapshot(&ui,"annotation-shapes");
                ui.set_edit_tab(0);ui.invoke_choose_tool(0);
                ui.invoke_edit_action(7);
                ui.set_crop_ratio(0);ui.set_crop_x(0.1);ui.set_crop_y(0.1);ui.set_crop_w(0.8);ui.set_crop_h(0.8);
                ui.invoke_edit_action(8);
            }
            75 => {
                assert_eq!((ui.get_image_width(),ui.get_image_height()),(1120,720));
                ui.invoke_edit_action(0);
            }
            76 => {
                assert_eq!((ui.get_image_width(),ui.get_image_height()),(720,1120));
                ui.set_edit_tab(2);
                // Text (0.25,0.30) is now near (0.75,0.1875) after crop and clockwise rotation.
                ui.invoke_edit_pointer(0,0.72,0.21);ui.invoke_edit_pointer(2,0.72,0.21);
                assert_eq!(ui.get_selected_kind(),1,"annotations must remain selectable after crop and rotation");
            }
            77 => {
                check_annotation_cursors(&ui);
                let x=ui.get_selection_x()+ui.get_selection_w()/2.;
                let y=ui.get_selection_y()+ui.get_selection_h()/2.;
                ui.invoke_edit_pointer(0,x,y);ui.invoke_edit_pointer(2,x-0.1,y+0.1);
            }
            78 => {
                snapshot(&ui,"annotation-after-crop-rotate");
                std::fs::remove_file(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                ui.invoke_save_edit();
            }
            79 => {
                assert!(!ui.get_edit_dirty());
                let saved_text=ui.get_annotation_text();
                ui.invoke_edit_text();ui.set_annotation_text("".into());ui.invoke_annotation_changed();
                assert!(ui.get_edit_dirty(),"empty inline text must count as an unsaved change");
                ui.set_annotation_text(saved_text);ui.invoke_annotation_changed();ui.invoke_finish_text();
                assert!(!ui.get_edit_dirty(),"restoring the saved text must restore the clean checkpoint");
                let output=image::open(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                assert_eq!((output.width(),output.height()),(720,1120));
                assert_eq!(std::fs::read("test-output/自動測試 相片/01-landscape.jpg").unwrap(),source_bytes);
                ui.window().set_size(slint::LogicalSize::new(800.,660.));
            }
            80 => {snapshot(&ui,"annotation-compact");ui.invoke_leave_editor();}
            81 => {assert!(!ui.get_editing());ui.invoke_enter_editor();}
            82 => {
                ui.set_edit_tab(2);ui.invoke_choose_tool(5);
                ui.invoke_edit_pointer(0,0.2,0.2);ui.invoke_edit_pointer(2,0.4,0.4);
            }
            83 => {
                ui.invoke_edit_pointer(0,0.3,0.3);ui.invoke_edit_pointer(1,0.5,0.5);
                assert!(ui.get_selection_x()>0.3);
                ui.invoke_edit_pointer(3,0.,0.);
            }
            84 => {
                assert!(!ui.get_gesture_active());assert!((ui.get_selection_x()-0.2).abs()<0.001,"cancelled drag must restore original object");
                ui.invoke_edit_action(3);
            }
            85 => {
                assert!(!ui.get_edit_dirty(),"cancelled drag must not add undo history");
                ui.invoke_leave_editor();
            }
            86 => {assert!(!ui.get_editing());}
            87 => {ui.invoke_enter_editor();}
            88 => {ui.invoke_edit_action(7);}
            89 => {
                click(size.width-74.,162.);
                assert_eq!(ui.get_crop_ratio(),2,"ratio button must select square");
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Return.into()});
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Return.into()});
            }
            90 => {assert!(!ui.get_crop_active());assert_eq!((ui.get_image_width(),ui.get_image_height()),(720,720));ui.invoke_edit_action(3);}
            91 => {ui.invoke_edit_action(7);}
            92 => {
                click(size.width-74.,162.);
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Escape.into()});
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Escape.into()});
                assert!(!ui.get_crop_active());assert_eq!((ui.get_image_width(),ui.get_image_height()),(1400,900));
            }
            93 => {ui.invoke_leave_editor();}
            94 => {
                assert!(!ui.get_editing()); ui.invoke_reset_view();
                drag_canvas_by(&ui, 100., 80.);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.),"fit photo must stay centered");
            }
            95 => {
                ui.set_fit(false); ui.set_zoom(0.6);
                assert!(ui.get_pan_limit_x()>0.); assert_eq!(ui.get_pan_limit_y(),0.);
                assert_photo_cursor(&ui,(0.5,0.5),"BuiltIn(Grab)");
                drag_canvas_by(&ui,400.,200.);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(ui.get_pan_limit_x(),0.),"only overflowing horizontal axis may pan");
            }
            96 => {
                drag_canvas_by(&ui,-400.,-200.);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(-ui.get_pan_limit_x(),0.));
                ui.set_zoom(2.); drag_canvas_by(&ui,4000.,4000.);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(ui.get_pan_limit_x(),ui.get_pan_limit_y()),"pan must stop at image edges");
                ui.set_zoom(0.25);
            }
            97 => {
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.),"zooming out must recenter both axes");
                ui.set_zoom(1.); drag_canvas_by(&ui,4000.,4000.);
                ui.window().set_size(slint::LogicalSize::new(2000.,1600.));
            }
            98 => {
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.),"enlarging the viewport must recenter a fitting photo");
                ui.window().set_size(slint::LogicalSize::new(800.,660.)); ui.invoke_select_photo(1);
            }
            99 => {
                ui.set_fit(false); ui.set_zoom(0.8);
                assert_eq!(ui.get_pan_limit_x(),0.); assert!(ui.get_pan_limit_y()>0.);
                drag_canvas_by(&ui,200.,200.);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,ui.get_pan_limit_y()),"portrait must remain horizontally centered");
                ui.invoke_reset_view();
            }
            100 => {assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.)); ui.invoke_select_photo(3);}
            101 => {
                assert_eq!(ui.get_image_width(),80); drag_canvas_by(&ui,200.,200.);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.),"small images must stay centered");
                ui.invoke_select_photo(0);
            }
            102 => {ui.invoke_enter_editor();}
            103 => {
                ui.set_space_pan(true); drag_canvas_by(&ui,100.,80.); ui.set_space_pan(false);
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.));
                assert!(!ui.get_edit_dirty(),"space-drag on a fitting image must not create an annotation");
                ui.invoke_leave_editor();
            }
            104 => {assert!(!ui.get_editing());}
            105 => {
                let expected=ui.invoke_next_zoom(ui.get_display_scale(),1);
                click(size.width-188.,44.);
                assert_eq!(ui.get_zoom(),expected); assert!(!ui.get_fit());
                click(size.width-342.,44.);
                assert_eq!(ui.get_zoom(),ui.invoke_next_zoom(expected,-1));
            }
            106 => {click(size.width-130.,44.);}
            107 => {snapshot(&ui,"zoom-menu-compact");click(size.width-200.,140.);}
            108 => {
                assert_eq!(ui.get_zoom(),1.,"100% preset must select actual size");
                press_key(&ui,"+".into()); assert_eq!(ui.get_zoom(),1.5,"preset selection must restore keyboard shortcuts");
                click(size.width-130.,44.);
            }
            109 => {replace_focused_text(&ui,"62.5");press_key(&ui,slint::platform::Key::Return.into());}
            110 => {
                assert_eq!(ui.get_zoom(),0.625,"custom fractional percentage must apply");
                click(size.width-130.,44.);
            }
            111 => {
                replace_focused_text(&ui,"0");press_key(&ui,slint::platform::Key::Return.into());
                assert_eq!(ui.get_zoom(),0.625,"invalid input must preserve the zoom");
                snapshot(&ui,"zoom-invalid");
                press_key(&ui,slint::platform::Key::Escape.into());press_key(&ui,"+".into());
            }
            112 => {
                assert_eq!(ui.get_zoom(),0.75,"Escape must close the popup and restore shortcuts");
                click(size.width-130.,44.);
            }
            113 => {click(300.,400.);press_key(&ui,"-".into());}
            114 => {
                assert_eq!(ui.get_zoom(),0.5,"outside dismissal must restore shortcuts");
                click(size.width-50.,44.);assert!(ui.get_fit());
                assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.));
                ui.set_fit(false);ui.set_zoom(16.);click(size.width-188.,44.);assert_eq!(ui.get_zoom(),16.);
                click(size.width-130.,44.);
            }
            115 => {click(size.width-200.,100.);}
            116 => {
                assert_eq!(ui.get_zoom(),0.25,"fractional preset must not use integer division");
                ui.set_zoom(0.02);click(size.width-342.,44.);assert_eq!(ui.get_zoom(),0.02);
                ui.invoke_reset_view();ui.window().set_size(slint::LogicalSize::new(1120.,760.));
            }
            117 => {snapshot(&ui,"zoom-toolbar");click(size.width-130.,44.);}
            118 => {snapshot(&ui,"zoom-menu");press_key(&ui,slint::platform::Key::Escape.into());ui.invoke_enter_editor();}
            119 => {click(size.width-130.,44.);}
            120 => {replace_focused_text(&ui,"125");press_key(&ui,slint::platform::Key::Return.into());}
            121 => {
                assert_eq!(ui.get_zoom(),1.25);assert!(!ui.get_edit_dirty());ui.invoke_leave_editor();
            }
            122 => {assert!(!ui.get_editing());}
            123 => {
                ui.set_fit(false);ui.set_zoom(2.);ui.set_pan_x(100.);ui.set_pan_y(-40.);
                check_wheel_anchor(&ui,(0.55,0.45),120.);
                check_wheel_anchor(&ui,(0.55,0.45),-120.);
                assert!((ui.get_zoom()-2.).abs()<0.001);
                ui.invoke_enter_editor();
            }
            124 => {
                ui.set_fit(false);ui.set_zoom(2.);ui.set_pan_x(-80.);ui.set_pan_y(50.);
                check_wheel_anchor(&ui,(0.55,0.45),120.);
                check_wheel_anchor(&ui,(0.55,0.45),-120.);
                ui.invoke_leave_editor();
            }
            125 => {ui.window().set_size(slint::LogicalSize::new(800.,660.));ui.invoke_select_photo(1);}
            126 => {
                ui.set_fit(false);ui.set_zoom(0.8);
                check_wheel_anchor(&ui,(0.5,0.6),120.);
                assert_eq!(ui.get_pan_x(),0.,"fitting axis must remain centered");
                ui.invoke_select_photo(0);
            }
            127 => {
                ui.set_fit(false);ui.set_zoom(0.02);check_wheel_anchor(&ui,(0.5,0.5),-120.);
                assert_eq!(ui.get_zoom(),0.02);assert_eq!((ui.get_pan_x(),ui.get_pan_y()),(0.,0.));
                ui.set_zoom(16.);check_wheel_anchor(&ui,(0.5,0.5),120.);assert_eq!(ui.get_zoom(),16.);
                ui.invoke_reset_view();
            }
            128 => {ui.invoke_enter_editor();}
            129 => {
                ui.set_edit_tab(2);ui.invoke_choose_tool(4);
                assert!(ui.get_annotation_text().is_empty());
                let point=photo_position(&ui,(0.3,0.3));click(point.x,point.y);
            }
            130 => {
                assert!(ui.get_text_editing(),"placing text must open an inline editor");
                ui.invoke_save_edit();assert!(!ui.get_edit_locked(),"finish inline text before exporting");
                press_key(&ui,"Inline".into());press_key(&ui,slint::platform::Key::Return.into());press_key(&ui,"第二行".into());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Control.into()});
                press_key(&ui,slint::platform::Key::Return.into());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Control.into()});
            }
            131 => {
                assert!(!ui.get_text_editing());assert_eq!(ui.get_annotation_text().as_str(),"Inline\n第二行");
                snapshot(&ui,"inline-text-result");
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Control.into()});
                press_key(&ui,"d".into());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Control.into()});
            }
            132 => {
                assert!((ui.get_selection_x()-0.33).abs()<0.001);assert!((ui.get_selection_y()-0.33).abs()<0.001);
                ui.invoke_edit_action(3);
            }
            133 => {ui.invoke_edit_pointer(0,0.31,0.32);ui.invoke_edit_pointer(2,0.31,0.32);}
            134 => {
                assert_eq!(ui.get_selected_kind(),1);
                let point=photo_position(&ui,(ui.get_selection_x()+0.01,ui.get_selection_y()+0.01));
                click(point.x,point.y);click(point.x,point.y);
            }
            135 => {
                assert!(ui.get_text_editing(),"double-click must reopen selected text");
                snapshot(&ui,"inline-text-editor");replace_focused_text(&ui,"Changed");press_key(&ui,slint::platform::Key::Escape.into());
            }
            136 => {assert!(!ui.get_text_editing());assert_eq!(ui.get_annotation_text().as_str(),"Changed");ui.invoke_edit_action(3);}
            137 => {ui.invoke_edit_pointer(0,0.31,0.32);ui.invoke_edit_pointer(2,0.31,0.32);}
            138 => {
                assert_eq!(ui.get_annotation_text().as_str(),"Inline\n第二行","text editing must be undoable as a group");
                ui.invoke_edit_action(7);ui.set_crop_ratio(0);ui.set_crop_x(0.1);ui.set_crop_y(0.1);ui.set_crop_w(0.8);ui.set_crop_h(0.8);ui.invoke_edit_action(8);
            }
            139 => {ui.invoke_edit_action(0);}
            140 => {
                ui.set_edit_tab(2);ui.invoke_edit_pointer(0,0.72,0.26);ui.invoke_edit_pointer(2,0.72,0.26);
                assert_eq!(ui.get_selected_kind(),1);duplicate_origin=(ui.get_selection_x(),ui.get_selection_y());
            }
            141 => {click(size.width-210.,289.);}
            142 => {
                assert!((ui.get_selection_x()-duplicate_origin.0-0.03).abs()<0.001);
                assert!((ui.get_selection_y()-duplicate_origin.1-0.03).abs()<0.001,"duplicating transformed text must use displayed coordinates");
                snapshot(&ui,"annotation-duplicate");ui.invoke_edit_action(3);
            }
            143 => {ui.invoke_edit_pointer(0,0.72,0.26);ui.invoke_edit_pointer(2,0.72,0.26);}
            144 => {ui.invoke_edit_text();}
            145 => {
                replace_focused_text(&ui,"");press_key(&ui,slint::platform::Key::Backspace.into());
                press_key(&ui,slint::platform::Key::Escape.into());
            }
            146 => {assert!(!ui.get_has_selection(),"finishing empty text must remove the object");ui.invoke_edit_action(3);}
            147 => {ui.invoke_edit_pointer(0,0.72,0.26);ui.invoke_edit_pointer(2,0.72,0.26);}
            148 => {assert_eq!(ui.get_selected_kind(),1);assert_eq!(ui.get_annotation_text().as_str(),"Inline\n第二行");ui.invoke_leave_editor();}
            149 => {assert!(ui.get_confirm_discard());ui.invoke_confirm_leave(true);}
            150 => {assert!(!ui.get_editing());}
            151 => {
                ui.set_fit(false);ui.set_zoom(2.);ui.set_pan_x(100.);ui.set_pan_y(-40.);
                let center=(0.5-ui.get_pan_x()/(ui.get_image_width() as f32*ui.get_display_scale()),
                    0.5-ui.get_pan_y()/(ui.get_image_height() as f32*ui.get_display_scale()));
                let before=photo_position(&ui,center);
                let start=slint::LogicalPosition::new(size.width-254.,44.);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerMoved {position:start});
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position:start,button:slint::platform::PointerEventButton::Left});
                let end=slint::LogicalPosition::new(size.width-220.,44.);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerMoved {position:end});
                let during=ui.get_zoom();assert!(during>2.,"dragging the slider must update the photo immediately");
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position:end,button:slint::platform::PointerEventButton::Left});
                assert_eq!(during,ui.get_zoom());assert!(!ui.get_fit());
                let after=photo_position(&ui,center);
                assert!((before.x-after.x).abs()<0.1 && (before.y-after.y).abs()<0.1,"slider must retain the viewed center");
                press_key(&ui,slint::platform::Key::Home.into());assert!((ui.get_zoom()-0.02).abs()<0.001);
                press_key(&ui,slint::platform::Key::End.into());assert!((ui.get_zoom()-16.).abs()<0.001);
                press_key(&ui,"0".into());assert!(ui.get_fit(),"viewer shortcuts must work after slider focus");
                snapshot(&ui,"zoom-slider");
            }
            152 => {
                assert!((ui.get_display_slider_position()-ui.invoke_zoom_slider_position(ui.get_display_scale())).abs()<0.001,"Fit must resynchronize the thumb");
                ui.set_fit(false);ui.set_zoom(0.5);
            }
            153 => {
                assert!((ui.get_display_slider_position()-ui.invoke_zoom_slider_position(0.5)).abs()<0.001,"external zoom changes must resynchronize the thumb");
                click(size.width-254.,44.);
                let expected=ui.invoke_next_zoom(ui.get_zoom(),1);
                press_key(&ui,"+".into());assert_eq!(ui.get_zoom(),expected,"plus must work after slider focus");
                ui.invoke_navigate(1);
            }
            154 => {
                assert!((ui.get_display_slider_position()-ui.invoke_zoom_slider_position(ui.get_display_scale())).abs()<0.001,"new photos must resynchronize the thumb");
                ui.invoke_navigate(-1);
            }
            155 => {
                click(size.width-342.,44.);
                press_key(&ui,slint::platform::Key::Tab.into());
                press_key(&ui,slint::platform::Key::Tab.into());
                press_key(&ui,slint::platform::Key::Home.into());
                assert!((ui.get_zoom()-0.02).abs()<0.001,"Tab must reach the slider without an invisible stop");
                let current=ui.get_current();
                press_key(&ui,slint::platform::Key::RightArrow.into());
                assert_eq!(ui.get_current(),current,"slider arrow keys must not navigate photos");
                assert!(ui.get_zoom()>0.02);ui.invoke_reset_view();
            }
            156 => {ui.invoke_enter_editor();}
            157 => {ui.set_edit_tab(1);ui.set_brightness(20.);ui.invoke_adjust_preview();}
            158 => {
                let frame=ui.window().take_snapshot().unwrap();
                let dpi=ui.window().scale_factor();
                let point=((size.width-245.)*dpi,(size.height-74.)*dpi);
                let offset=((point.1 as usize)*frame.width() as usize+point.0 as usize)*4;
                let reference=frame.as_bytes()[offset..offset+4].to_vec();
                let photo=ui.get_photo();
                ui.set_edit_busy(true);
                let weak=ui.as_weak();
                slint::Timer::single_shot(Duration::from_millis(180),move || {
                    let ui=weak.upgrade().unwrap();
                    let frame=ui.window().take_snapshot().unwrap();
                    assert_eq!(&frame.as_bytes()[offset..offset+4],reference.as_slice(),"preview work must not flash save controls");
                    assert_eq!(ui.get_photo(),photo,"preview work must retain the displayed image");
                    ui.set_edit_busy(false);
                });
            }
            159 => {
                std::fs::remove_file(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                ui.set_brightness(30.);ui.invoke_adjust_preview();ui.set_brightness(40.);ui.invoke_adjust_preview();
                assert!(ui.get_edit_busy());assert!(!ui.get_edit_locked());ui.invoke_save_edit();assert!(ui.get_edit_locked());
            }
            160 => {
                assert!(!ui.get_edit_dirty());assert!(!ui.get_edit_locked());
                let source=read_image(Path::new("test-output/自動測試 相片/01-landscape.jpg")).unwrap().into_rgba8();
                let expected=editing::render(&source,&[editing::Edit::Adjust {brightness:40,contrast:0.,saturation:100.}]).unwrap();
                assert_eq!(ui.get_photo().to_rgba8().unwrap().as_bytes(),expected.as_raw(),"final preview must precede save completion");
                let saved=image::open(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap().into_rgba8();
                assert_eq!(saved,expected,"save during preview must export the latest adjustment");ui.invoke_leave_editor();
            }
            161 => {assert!(!ui.get_editing());}
            162 => {ui.invoke_enter_editor();}
            163 => {
                ui.invoke_edit_action(1);assert!(ui.get_edit_locked(),"same-size flips must lock geometry until rendered");
                ui.invoke_edit_pointer(0,0.2,0.2);assert!(!ui.get_gesture_active(),"pending geometry must reject canvas gestures");
            }
            164 => {assert!(!ui.get_edit_locked());ui.invoke_edit_action(3);assert!(ui.get_edit_locked());}
            165 => {assert!(!ui.get_edit_dirty());ui.invoke_leave_editor();}
            166 => {assert!(!ui.get_editing());}
            167 => {
                assert_eq!(photo_info::EXIF_READS.load(Ordering::Relaxed),0,"EXIF must remain lazy through normal browsing/editing");
                assert!(ui.get_photo_summary().starts_with("JPEG · 1400 × 900 · "));
                press_key(&ui,"i".into());assert!(ui.get_info_open());
            }
            168 => {
                if ui.get_info_loading() {return;}
                assert!(ui.get_info_fields().iter().any(|field|field.label=="相機型號" && field.value=="Test Camera"));
                assert!(ui.get_info_path().ends_with("01-landscape.jpg"));
                snapshot(&ui,"photo-info");ui.invoke_select_photo(1);
                assert_eq!(ui.get_info_fields().row_count(),0,"selection must clear stale details immediately");
            }
            169 => {
                if ui.get_info_loading(){return;}
                assert!(ui.get_photo_summary().starts_with("PNG · 600 × 900 · "));
                assert!(!ui.get_info_fields().iter().any(|field|field.label=="相機型號"));
                assert!(ui.get_info_notice().contains("未提供 EXIF"));
                ui.invoke_select_photo(0);ui.invoke_select_photo(1);
            }
            170 => {
                if ui.get_info_loading(){return;}
                assert!(ui.get_info_path().ends_with("02-portrait.png"));
                assert!(!ui.get_info_fields().iter().any(|field|field.label=="相機型號"),"stale EXIF must not attach to the latest selection");
                ui.window().set_size(slint::LogicalSize::new(800.,520.));
            }
            171 => {
                snapshot(&ui,"photo-info-compact");press_key(&ui,slint::platform::Key::Escape.into());assert!(!ui.get_info_open());
                ui.invoke_select_photo(2);
            }
            172 => {press_key(&ui,"i".into());assert!(ui.get_info_open());}
            173 => {
                if ui.get_info_loading(){return;}
                assert!(ui.get_info_notice().starts_with("無法讀取"));
                assert!(ui.get_info_fields().iter().any(|field|field.label=="檔案大小"));
                ui.invoke_select_photo(0);
            }
            174 => {if ui.get_info_loading(){return;}ui.invoke_enter_editor();}
            175 => {assert!(ui.get_editing());assert!(!ui.get_info_open());ui.invoke_toggle_info();assert!(!ui.get_info_open());ui.invoke_leave_editor();}
            176 => {assert!(!ui.get_editing());ui.invoke_toggle_info();ui.invoke_toggle_info();assert!(!ui.get_info_open());}
            177 => {assert_eq!(ui.get_info_fields().row_count(),0,"closed panels must reject pending responses");}
            178 => {
                ui.invoke_toggle_info();assert!(ui.get_info_open());ui.invoke_select_photo(1);
                assert!(ui.get_loading());press_key(&ui,slint::platform::Key::Escape.into());
                assert!(!ui.get_info_open(),"information must close while the next image is loading");
                ui.invoke_toggle_info();assert!(!ui.get_info_open(),"opening still waits for a selected decode");
            }
            179 => {assert!(!ui.get_info_open());assert_eq!(ui.get_info_fields().row_count(),0);ui.invoke_select_photo(0);}
            180 => {}
            181 => {
                assert!(!heic::is_loaded(),"HEIC runtime must stay unloaded during JPEG/PNG browsing and editing");
                let folder=PathBuf::from("test-output/更多格式");std::fs::create_dir_all(&folder).unwrap();
                let fixture=image::RgbaImage::from_pixel(72,48,image::Rgba([70,140,210,255]));
                for (name,format) in [("01-bmp.bmp",image::ImageFormat::Bmp),("02-gif.gif",image::ImageFormat::Gif),("03-webp.webp",image::ImageFormat::WebP),("04-tiff.tiff",image::ImageFormat::Tiff)] {
                    fixture.save_with_format(folder.join(name),format).unwrap();
                }
                std::fs::write(folder.join("05-測試 HEIC.HEIC"),include_bytes!("../tests/fixtures/sample.heic")).unwrap();
                std::fs::write(folder.join("06-alias.heif"),include_bytes!("../tests/fixtures/sample.heic")).unwrap();
                drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(folder.join("05-測試 HEIC.HEIC").canonicalize().unwrap()));
            }
            182 => {
                assert!(heic::is_loaded());assert_eq!(ui.get_current(),4);assert_eq!(ui.get_total(),6);
                assert_eq!((ui.get_image_width(),ui.get_image_height()),(96,64));assert!(ui.get_photo_summary().starts_with("HEIC ·"));
                if ui.get_thumbnails().iter().any(|thumb|thumb.image.size().width==0){return;}
                ui.invoke_select_photo(0);
            }
            183 => {assert!(ui.get_photo_summary().starts_with("BMP · 72 × 48"));ui.invoke_select_photo(1);}
            184 => {assert!(ui.get_photo_summary().starts_with("GIF · 72 × 48"));ui.invoke_select_photo(2);}
            185 => {assert!(ui.get_photo_summary().starts_with("WebP · 72 × 48"));ui.invoke_select_photo(3);}
            186 => {assert!(ui.get_photo_summary().starts_with("TIFF · 72 × 48"));ui.invoke_select_photo(4);}
            187 => {snapshot(&ui,"heic-viewer");ui.invoke_enter_editor();}
            188 => {assert!(ui.get_editing());assert_eq!(ui.get_image_width(),96);ui.set_brightness(10.);ui.invoke_adjust_preview();}
            189 => {
                std::fs::remove_file(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                ui.invoke_save_edit();
            }
            190 => {
                assert!(!ui.get_edit_dirty());
                let image=image::open(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                assert_eq!((image.width(),image.height()),(96,64));
                assert_eq!(std::fs::read("test-output/更多格式/05-測試 HEIC.HEIC").unwrap().as_slice(),include_bytes!("../tests/fixtures/sample.heic"));
                ui.invoke_leave_editor();
            }
            191 => {assert!(!ui.get_editing());ui.invoke_select_photo(5);}
            192 => {assert!(ui.get_photo_summary().starts_with("HEIF · 96 × 64"));ui.invoke_toggle_info();}
            193 => {
                if ui.get_info_loading(){return;}
                assert!(ui.get_info_fields().iter().any(|field|field.label=="格式" && field.value=="HEIF"));
                ui.invoke_toggle_info();
            }
            194 => {ui.invoke_enter_editor();}
            195 => {ui.set_edit_tab(1);ui.set_brightness(20.);ui.invoke_adjust_preview();ui.invoke_adjust_finished();}
            196 => {
                ui.invoke_choose_tool(0);ui.set_edit_tab(2);
                assert_eq!(ui.get_brightness(),20.,"switching tools must retain adjustment values");
                ui.set_edit_tab(1);ui.set_brightness(40.);ui.invoke_adjust_preview();ui.invoke_adjust_finished();
            }
            197 => {ui.invoke_edit_action(3);assert_eq!(ui.get_brightness(),20.,"undo restores previous gesture");}
            198 => {ui.invoke_edit_action(4);assert_eq!(ui.get_brightness(),40.);snapshot(&ui,"persistent-adjustments");}
            199 => {
                std::fs::remove_file(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();
                click(size.width-104.,162.);replace_focused_text(&ui,"35");
                assert_eq!(ui.get_brightness(),35.,"valid numeric typing must update before focus loss");
                click(size.width-150.,size.height-74.);
            }
            200 => {
                assert!(!ui.get_edit_dirty(),"direct Save must commit numeric input");
                let source=read_image(Path::new("test-output/更多格式/06-alias.heif")).unwrap().into_rgba8();
                let expected=editing::render(&source,&[editing::Edit::Adjust {brightness:35,contrast:0.,saturation:100.}]).unwrap();
                let output=image::open(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap().into_rgba8();
                assert_eq!(output,expected);
                click(size.width-104.,162.);replace_focused_text(&ui,"55");
                click(size.width-50.,162.);click(size.width-104.,244.);
                assert_eq!(ui.get_brightness(),0.,"reset must survive focus leaving a numeric field");
                replace_focused_text(&ui,"NaN");assert!(ui.get_contrast().is_finite());assert_eq!(ui.get_contrast(),0.);
                click(size.width-104.,162.);replace_focused_text(&ui,"55");click(80.,44.);
                assert!(ui.get_confirm_discard(),"direct Exit must see pending numeric changes");
                ui.invoke_confirm_leave(true);
            }
            201 => {ui.invoke_enter_editor();}
            202 => {ui.set_edit_tab(1);ui.set_brightness(20.);ui.invoke_adjust_preview();ui.invoke_adjust_finished();}
            203 => {
                click(80.,150.);
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:"b".into()});
                assert!(ui.get_comparing());
                assert_ne!(ui.get_comparison_photo().to_rgba8().unwrap().as_bytes(),ui.get_photo().to_rgba8().unwrap().as_bytes());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:"b".into()});assert!(!ui.get_comparing());
                ui.invoke_edit_action(0);
            }
            204 => {
                assert_eq!((ui.get_image_width(),ui.get_image_height()),(64,96));
                assert_eq!(ui.get_comparison_photo().size(),ui.get_photo().size());
                let position=slint::LogicalPosition::new(224.,44.);
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed {position,button:slint::platform::PointerEventButton::Left});
                assert!(ui.get_comparing());snapshot(&ui,"compare-original");
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {position,button:slint::platform::PointerEventButton::Left});
                assert!(!ui.get_comparing());ui.invoke_confirm_leave(true);
            }
            205 => {ui.invoke_enter_editor();}
            206 => {
                let initial=ui.get_display_scale();
                click(size.width-306.,106.);assert!(!ui.get_editor_panel_open());
                assert!(ui.get_display_scale()>=initial);snapshot(&ui,"editor-collapsed");
                click(size.width-40.,106.);assert!(ui.get_editor_panel_open());
                ui.invoke_confirm_leave(true);
            }
            207 => {drop_event(&slint::winit_030::winit::event::WindowEvent::DroppedFile(PathBuf::from("test-output/自動測試 相片/01-landscape.jpg").canonicalize().unwrap()));}
            208 => {ui.invoke_enter_editor();}
            209 => {
                ui.set_edit_tab(2);ui.invoke_choose_tool(4);ui.set_text_size(70.);ui.set_annotation_text("Windows\nPhotoViewer".into());
                ui.invoke_edit_pointer(0,0.15,0.2);ui.invoke_edit_pointer(2,0.15,0.2);
            }
            210 => {
                ui.invoke_finish_text();ui.set_text_bold(true);ui.set_text_align(2);ui.set_text_background(2);ui.invoke_annotation_changed();ui.invoke_adjust_finished();
                assert!(ui.invoke_apply_color("#FFB020".into()));assert!(!ui.invoke_apply_color("invalid".into()));
            }
            211 => {
                assert!(ui.get_text_bold());assert_eq!(ui.get_text_align(),2);assert_eq!(ui.get_text_background(),2);assert_eq!(ui.get_ink_hex(),"#FFB020");
                assert_eq!(ui.get_recent_colors().row_count(),1);snapshot(&ui,"annotation-styled-text");
                ui.invoke_choose_tool(5);ui.set_shape_filled(true);ui.invoke_apply_color("#39C9A3".into());
                ui.invoke_edit_pointer(0,0.6,0.2);ui.invoke_edit_pointer(2,0.85,0.4);
            }
            212 => {
                assert!(ui.get_shape_filled());snapshot(&ui,"annotation-filled-shape");
                ui.invoke_choose_tool(3);ui.set_arrow_head(250.);ui.invoke_apply_color("#267EF0".into());
                ui.invoke_edit_pointer(0,0.15,0.7);ui.invoke_edit_pointer(2,0.75,0.7);
            }
            213 => {
                assert_eq!(ui.get_arrow_head(),250.);snapshot(&ui,"annotation-custom-arrow");
                std::fs::remove_file(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap();ui.invoke_save_edit();
            }
            214 => {
                let image=image::open(format!("test-output/editor-integration-{}.png",std::process::id())).unwrap().into_rgba8();
                assert_eq!(image.get_pixel(1000,270).0,[57,201,163,255]);assert!(!ui.get_edit_dirty());
                ui.invoke_leave_editor();
            }
            215 => {ui.invoke_enter_editor();}
            216 => {
                ui.set_edit_tab(2);ui.invoke_choose_tool(5);ui.set_shape_filled(true);ui.invoke_apply_color("#FF0000".into());
                ui.invoke_edit_pointer(0,0.2,0.2);ui.invoke_edit_pointer(2,0.5,0.5);
            }
            217 => {
                let center=photo_position(&ui,(0.35,0.35));click(center.x,center.y);
                manipulation_bounds=(ui.get_selection_x(),ui.get_selection_y(),ui.get_selection_w(),ui.get_selection_h());
                press_key(&ui,slint::platform::Key::RightArrow.into());
                assert!((ui.get_selection_x()-manipulation_bounds.0-1./ui.get_image_width() as f32).abs()<0.00001);
            }
            218 => {
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Shift.into()});
                press_key(&ui,slint::platform::Key::DownArrow.into());
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Shift.into()});
                assert!((ui.get_selection_y()-manipulation_bounds.1-10./ui.get_image_height() as f32).abs()<0.00001);
                ui.invoke_edit_action(3);
            }
            219 => {
                let center=photo_position(&ui,(0.35,0.35));click(center.x,center.y);
                assert!((ui.get_selection_y()-manipulation_bounds.1).abs()<0.00001);
                let right=ui.get_selection_x()+ui.get_selection_w();let bottom=ui.get_selection_y()+ui.get_selection_h();
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed {text:slint::platform::Key::Shift.into()});
                drag_photo((right,bottom),(right+0.2,bottom+0.1));
                ui.window().dispatch_event(slint::platform::WindowEvent::KeyReleased {text:slint::platform::Key::Shift.into()});
                assert!((ui.get_selection_w()/ui.get_selection_h()-manipulation_bounds.2/manipulation_bounds.3).abs()<0.001);
                assert!(ui.get_selection_w()>manipulation_bounds.2+0.1);
            }
            220 => {
                ui.invoke_choose_tool(5);ui.invoke_apply_color("#0000FF".into());
                ui.invoke_edit_pointer(0,0.3,0.3);ui.invoke_edit_pointer(2,0.6,0.6);
            }
            221 => {
                assert!(ui.get_can_lower());assert!(!ui.get_can_raise());
                click(size.width-83.,366.);assert!(ui.get_can_raise());assert!(!ui.get_can_lower());
            }
            222 => {
                let image=ui.get_photo().to_rgba8().unwrap();let pixel=image.as_slice()[(image.height() as f32*0.4) as usize*image.width() as usize+(image.width() as f32*0.4) as usize];
                assert_eq!((pixel.r,pixel.g,pixel.b),(255,0,0));
                ui.invoke_edit_action(11);let center=photo_position(&ui,(0.4,0.4));click(center.x,center.y);assert_eq!(ui.get_ink_hex(),"#FF0000");
                snapshot(&ui,"annotation-layers");ui.invoke_edit_action(3);
            }
            223 => {
                let image=ui.get_photo().to_rgba8().unwrap();let pixel=image.as_slice()[(image.height() as f32*0.4) as usize*image.width() as usize+(image.width() as f32*0.4) as usize];
                assert_eq!((pixel.r,pixel.g,pixel.b),(0,0,255));ui.invoke_confirm_leave(true);
            }
            224 => {ui.invoke_enter_editor();}
            225 => {
                ui.set_edit_tab(2);ui.invoke_choose_tool(3);ui.set_arrow_head(300.);ui.set_brush_size(24.);
                ui.invoke_edit_pointer(0,0.1,0.5);ui.invoke_edit_pointer(2,0.9,0.5);
            }
            226 => {
                ui.invoke_edit_action(11);
                // Head leg lies well outside the horizontal shaft's bounding box.
                let head=(0.9-259.2*0.5_f32.cos()/1400.,0.5+259.2*0.5_f32.sin()/900.);
                assert!(ui.invoke_annotation_hit(head.0,head.1));
                let position=photo_position(&ui,head);click(position.x,position.y);assert!(ui.get_has_selection());
                // Open custom-color popup through the visible plus control.
                click(size.width-50.,248.);
            }
            227 => {
                replace_focused_text(&ui,"oops");press_key(&ui,slint::platform::Key::Return.into());
                snapshot(&ui,"color-invalid");replace_focused_text(&ui,"#7B3FE4");press_key(&ui,slint::platform::Key::Return.into());
                assert_eq!(ui.get_ink_hex(),"#7B3FE4");
            }
            228 => {snapshot(&ui,"annotation-arrowhead-selected");ui.invoke_confirm_leave(true);}
            _ => unreachable!(),
        }
        stage += 1;
        if stage == 229 {
            std::fs::write("test-output/self-test.txt", "PASS: bundled HEIC/HEIF, BMP/GIF/WebP/TIFF viewing, thumbnails, editing and export; lazy photo information; inline multiline text, double-click editing, duplication after transforms and undo; pointer-anchored wheel zoom in viewer/editor; zoom presets, fractional input, validation, dismissal and keyboard focus; centered images, axis-specific bounded panning and viewport changes; viewer and file-drop regressions; crop confirmation, square ratio, move and cancel; text selection/move/content/color/size; undo/redo and deletion; arrow endpoint editing; rectangle resize and ellipse; annotation selection/move after crop and rotation; full-size export with unchanged source; compact layouts. All GUI checks ran on an isolated background desktop.\n").unwrap();
            slint::quit_event_loop().unwrap();
        }
    });
    timer
}
