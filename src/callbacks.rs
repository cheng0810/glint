//! What the viewer's controls and keys do.
use crate::*;

pub(crate) fn install(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    tx: &Events,
    request: &Rc<std::cell::Cell<u64>>,
) {
    install_browsing(ui, state, tx, request);
    install_photo_actions(ui, state, tx);
    install_exports(ui, state, tx);
    ui.global::<crate::Theme>()
        .on_animated(shell_actions::animations_shown);
    ui.global::<crate::Theme>()
        .set_moves(shell_actions::animations_shown());
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    let weak = ui.as_weak();
    ui.global::<Keyboard>().on_unused(move |event| {
        weak.upgrade()
            .is_some_and(|ui| ui.invoke_pass_unused(event))
    });
}

/// Choosing a folder and moving through it.
fn install_browsing(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    tx: &Events,
    request: &Rc<std::cell::Cell<u64>>,
) {
    {
        let (weak, tx) = (ui.as_weak(), tx.clone());
        let request = request.clone();
        ui.on_open_folder(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if ui.get_picking() || ui.get_editing() {
                return;
            }
            if ui.get_total() == 0 {
                // An earlier error is not what happens now.
                ui.set_status("".into());
            }
            ui.set_picking(true);
            let id = opening::next_request(&request);
            let tx = tx.clone();
            std::thread::spawn(move || {
                let result = rfd::FileDialog::new()
                    .set_title(crate::lang::tr("選擇照片資料夾", "Choose a photo folder"))
                    .pick_folder()
                    .map(|folder| opening::read_target(&folder));
                let _ = tx.send(Event::Folder(id, result));
            });
        });
    }
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        ui.on_navigate(move |delta| {
            if let Some(ui) = weak.upgrade() {
                let next = compare::neighbor(&ui, &state.borrow(), delta);
                if let Some(next) = next {
                    select(&ui, &state, next);
                }
            }
        });
    }
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        ui.on_select_photo(move |index| {
            if let Some(ui) = weak.upgrade() {
                if index >= 0 {
                    select(&ui, &state, index as usize);
                }
            }
        });
    }
    {
        let (weak, state, tx) = (ui.as_weak(), state.clone(), tx.clone());
        ui.on_sort_photos(move |order| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if !file_order::choose(order) {
                return;
            }
            ui.set_sort_order(order);
            let (id, folder) = {
                let state = state.borrow();
                (state.shown_request, state.folder.clone())
            };
            let tx = tx.clone();
            std::thread::spawn(move || {
                file_order::save();
                if let Ok(files) = scan(&folder) {
                    let _ = tx.send(Event::FolderChanged(id, folder, files));
                }
            });
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_look_up_sort_order(move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_sort_order(file_order::current() as i32);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_toggle_fullscreen(move || {
            if let Some(ui) = weak.upgrade() {
                if ui.get_slideshow() {
                    ui.invoke_stop_slideshow();
                    return;
                }
                ui.invoke_end_peek();
                let fullscreen = !ui.window().is_fullscreen();
                ui.window().set_fullscreen(fullscreen);
                ui.set_fullscreen_mode(fullscreen);
            }
        });
    }
}

/// What can be done with the shown photo.
fn install_photo_actions(ui: &AppWindow, state: &Rc<RefCell<State>>, tx: &Events) {
    {
        let (weak, state, tx) = (ui.as_weak(), state.clone(), tx.clone());
        ui.on_toggle_info(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if !ui.get_info_open()
                && (ui.get_editing() || ui.get_loading() || ui.get_picking() || ui.get_total() == 0)
            {
                return;
            }
            ui.set_info_open(!ui.get_info_open());
            request_info(&ui, &mut state.borrow_mut(), &tx);
        });
    }
    {
        let (weak, state, tx) = (ui.as_weak(), state.clone(), tx.clone());
        ui.on_refresh_info(move || {
            if let Some(ui) = weak.upgrade() {
                request_info(&ui, &mut state.borrow_mut(), &tx);
            }
        });
    }
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        ui.on_reveal_photo(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let state = state.borrow();
            if let Some(path) = state.files.get(state.index) {
                if let Err(error) = reveal::show(path) {
                    announce(
                        &ui,
                        crate::say!(
                            "無法開啟所在位置：{error}",
                            "Unable to show the folder: {error}"
                        ),
                    );
                }
            }
        });
    }
    {
        let (weak, state, tx) = (ui.as_weak(), state.clone(), tx.clone());
        ui.on_copy_photo(move || {
            if let Some(ui) = weak.upgrade() {
                copy_selected(&ui, &mut state.borrow_mut(), &tx);
            }
        });
    }
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        ui.on_rotate_photo(move |clockwise| {
            if let Some(ui) = weak.upgrade() {
                rotate_selected(&ui, &mut state.borrow_mut(), clockwise);
            }
        });
    }
    {
        let (weak, state, tx) = (ui.as_weak(), state.clone(), tx.clone());
        ui.on_delete_photo(move || {
            if let Some(ui) = weak.upgrade() {
                delete_selected(&ui, &state.borrow(), &tx);
            }
        });
    }
    {
        let (weak, state, tx) = (ui.as_weak(), state.clone(), tx.clone());
        ui.on_undo_delete(move || {
            if let Some(ui) = weak.upgrade() {
                let forgotten = state.borrow_mut().forgotten.take();
                if let Some(folder) = forgotten {
                    recent::put_back(&ui, folder);
                    return;
                }
                undo_delete(&ui, &mut state.borrow_mut(), &tx);
            }
        });
    }
}

/// Saving smaller or adjusted copies.
fn install_exports(ui: &AppWindow, state: &Rc<RefCell<State>>, tx: &Events) {
    {
        let (weak, state, tx) = (ui.as_weak(), state.clone(), tx.clone());
        ui.on_share_photo(move |scope, longest, without_location| {
            if let Some(ui) = weak.upgrade() {
                let longest = longest.max(0) as u32;
                let state = state.borrow();
                let files = match scope {
                    1 => state.marks.among(&state.files),
                    2 => state.files.to_vec(),
                    _ => {
                        share::start(&ui, &state, &tx, longest, without_location);
                        return;
                    }
                };
                batch::start(&ui, &state, &tx, files, longest, without_location, None);
            }
        });
    }
    {
        let (weak, state, tx) = (ui.as_weak(), state.clone(), tx.clone());
        ui.on_apply_adjustments(move |scope, longest, without_location| {
            if let Some(ui) = weak.upgrade()
                && !ui.get_filing()
            {
                let state = state.borrow();
                let files = match scope {
                    1 => state.marks.among(&state.files),
                    _ => state.files.to_vec(),
                };
                let adjustment = Some(editor_ui::shown_adjustment(&ui));
                let longest = longest.max(0) as u32;
                batch::start(
                    &ui,
                    &state,
                    &tx,
                    files,
                    longest,
                    without_location,
                    adjustment,
                );
            }
        });
    }
    ui.on_stop_export(batch::stop);
}
