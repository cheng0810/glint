//! What to do with the results of background work.
use crate::*;

/// Takes one result. One for a photo or folder that is no longer shown is dropped.
pub(crate) fn handle(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    tx: &Events,
    request: &std::cell::Cell<u64>,
    event: Event,
) {
    match event {
        Event::Folder(id, result) if id == request.get() => {
            album_opened(ui, state, tx, id, result);
        }
        Event::FolderChanged(id, folder, files) if id == state.borrow().shown_request => {
            folder_changed(ui, state, tx, id, folder, files);
        }
        Event::FolderHeld(id) if id == state.borrow().shown_request => {
            folder_held(ui, state, tx, id);
        }
        Event::Preview(id, pixels, size)
            if ui.get_loading() && id == state.borrow().generation.load(Ordering::Relaxed) =>
        {
            #[cfg(feature = "self-test")]
            self_test::PREVIEWS.fetch_add(1, Ordering::Relaxed);
            show_next(ui, &mut state.borrow_mut(), pixels, size);
            ui.set_preview_shown(true);
        }
        Event::Photo(id, result, basic)
            if id == state.borrow().generation.load(Ordering::Relaxed) =>
        {
            photo_loaded(ui, state, tx, id, result, basic);
        }
        Event::Whole(id, pixels) => detail::arrived(ui, &state.borrow(), id, pixels),
        Event::PinnedWhole(name, pixels) => {
            detail::pinned_arrived(ui, &state.borrow(), &name, pixels);
        }
        Event::Info(id, selection, details)
            if ui.get_info_open()
                && id == state.borrow().info_request
                && selection == state.borrow().generation.load(Ordering::Relaxed) =>
        {
            info_read(ui, details);
        }
        Event::Animation(id, frames)
            if id == state.borrow().generation.load(Ordering::Relaxed) && !ui.get_editing() =>
        {
            let generation = state.borrow().generation.clone();
            animate(ui, &frames, 0, (generation, id));
            state.borrow_mut().playing = Some(frames);
        }
        Event::Thumb(album, index, result) => {
            let mut state = state.borrow_mut();
            if album != state.album {
                return;
            }
            let image = result.map(Pixels::into_image).unwrap_or_default();
            accept_thumbnail(&mut state, album, index, image.clone());
            marks::small_loaded(ui, &mut state, index, &image);
        }
        Event::LargeThumb(album, index, result) => {
            let image = result.map(Pixels::into_image).unwrap_or_default();
            marks::large_loaded(ui, &mut state.borrow_mut(), album, index, image);
        }
        Event::Copied(id, generation, result) => {
            photo_copied(ui, state, id, generation, result);
        }
        Event::HandedOver(selection, waited, result) => {
            handed_over(ui, state, selection, waited, result);
        }
        Event::Working(work, number, total) => {
            let running = if work == Work::Deleting {
                ui.get_deleting()
            } else {
                ui.get_filing()
            };
            if running && !ui.get_editing() && !ui.get_picking() {
                let what = match work {
                    Work::Copying => crate::lang::tr("正在複製", "Copying"),
                    Work::Moving => crate::lang::tr("正在移動", "Moving"),
                    Work::Deleting => crate::lang::tr("正在刪除", "Deleting"),
                };
                ui.set_status(format!("{what} {number} / {total}…").into());
            }
        }
        Event::Exporting(done, total) => {
            ui.set_export_done(done as i32);
            ui.set_export_total(total as i32);
        }
        Event::Filed(filed) => filing::finished(ui, state, tx, filed),
        Event::Shared(selection, result) => {
            photo_shared(ui, state, selection, result);
        }
        Event::Deleted(deletion) => photos_deleted(ui, state, deletion),
        Event::Restored(restoration) => photos_restored(ui, state, restoration),
        _ => {}
    }
}

/// Shows the chosen folder and follows its changes. Without a result, choosing was cancelled.
fn album_opened(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    tx: &Events,
    id: u64,
    result: Option<Result<opening::Album, String>>,
) {
    ui.set_picking(false);
    ui.set_launching(false);
    match result {
        None => {}
        Some(Err(error)) => {
            let message = crate::say!("無法開啟：{error}", "Unable to open: {error}");
            if ui.get_total() == 0 {
                recent::show(ui);
                ui.set_status(message.into());
            } else {
                announce(ui, message);
            }
        }
        Some(Ok(opening::Album {
            folder,
            files,
            selected,
            named,
        })) => {
            state.borrow().generation.fetch_add(1, Ordering::Relaxed);
            state.borrow_mut().playing = None;
            compare::end(ui);
            ui.set_marked_open(false);
            ui.invoke_hide_undo();
            ui.set_folder_label(folder.to_string_lossy().as_ref().into());
            ui.set_total(files.len() as i32);
            ui.set_sort_order(file_order::current() as i32);
            {
                let mut state = state.borrow_mut();
                state.files = Arc::new(files);
                state.album += 1;
                state.thumbnail_cache.clear();
                state.thumbnails.set_vec(Vec::new());
                state.held_files = None;
                state.turns.clear();
                state.deleted.clear();
                state.forgotten = None;
                state.shown_request = id;
                state.fresh = true;
                state.folder.clone_from(&folder);
                state.marks.open_folder(&folder);
            }
            if state.borrow().files.is_empty() {
                show_empty_album(ui);
            } else {
                select(ui, state, selected);
                recent::remember(&folder);
            }
            {
                let mut state = state.borrow_mut();
                let wanted = named && state.to_edit == Some(ToEdit::Album(id));
                let selection = state.generation.load(Ordering::Relaxed);
                state.to_edit = wanted.then_some(ToEdit::Photo(selection));
            }
            let tx = tx.clone();
            let mut current = folder.clone();
            state.borrow_mut().watch = folder_watch::Watch::start(folder, move |now| {
                let files = match now {
                    Some(now) => {
                        current = now.to_path_buf();
                        let Ok(files) = scan(now) else {
                            return true;
                        };
                        files
                    }
                    // Moved away, deleted, or its drive was ejected.
                    None => Vec::new(),
                };
                tx.send(Event::FolderChanged(id, current.clone(), files))
                    .is_ok()
            });
        }
    }
}

/// Whether something still depends on the files as they were listed.
fn holding(ui: &AppWindow) -> bool {
    ui.get_editing() || ui.get_picking() || ui.get_filing() || ui.get_deleting()
}

/// Takes on what changed in the open folder, or holds it until nothing depends on the old files.
fn folder_changed(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    tx: &Events,
    id: u64,
    folder: PathBuf,
    files: Vec<PathBuf>,
) {
    state.borrow_mut().marks.folder_renamed(&folder);
    // The editor works on the photo it opened, and a newer album may be on its way.
    // A photo being renamed would look like it was gone.
    if holding(ui) {
        let held = state.borrow_mut().held_files.replace((folder, files));
        if held.is_none() {
            hold_folder(tx, id);
        }
    } else if !scanned_too_early(&state.borrow(), &folder, &files) {
        state.borrow_mut().held_files = None;
        apply_folder_change(ui, state, folder, files);
    }
}

/// Takes on a held folder change once nothing is in its way.
fn folder_held(ui: &AppWindow, state: &Rc<RefCell<State>>, tx: &Events, id: u64) {
    if holding(ui) {
        hold_folder(tx, id);
    } else {
        let held = state.borrow_mut().held_files.take();
        if let Some((folder, files)) = held
            && !scanned_too_early(&state.borrow(), &folder, &files)
        {
            apply_folder_change(ui, state, folder, files);
        }
    }
}

/// Shows the selected photo, or why it cannot be read.
fn photo_loaded(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    tx: &Events,
    id: u64,
    result: Result<Pixels, String>,
    basic: photo_info::Basic,
) {
    ui.set_loading(false);
    state.borrow().thumbnail_workers.set_photo_shown(true);
    let preview_shown = ui.get_preview_shown();
    ui.set_preview_shown(false);
    match result {
        Ok(pixels) => {
            let mut state = state.borrow_mut();
            let notice = std::mem::take(&mut state.notice);
            if let Some(path) = state
                .files
                .get(state.index)
                .filter(|path| may_animate(path))
            {
                let tx = tx.clone();
                read_animation_later(path.clone(), id, state.generation.clone(), tx);
            }
            let size = pixels.size;
            ui.set_photo_summary(basic.summary(size.0, size.1).into());
            ui.set_status(notice.into());
            // A preview was already this photo, so its view is the one to keep.
            if preview_shown {
                show_pixels(ui, &state, pixels, size);
            } else {
                show_next(ui, &mut state, pixels, size);
            }
            detail::refresh(ui, &mut state, tx);
        }
        Err(error) => {
            ui.invoke_reset_view();
            ui.set_photo(slint::Image::default());
            ui.set_quarter_turns(0);
            ui.set_image_width(0);
            ui.set_image_height(0);
            ui.set_photo_summary("".into());
            ui.set_status(
                crate::say!(
                    "無法讀取圖片：{error}",
                    "Unable to read the picture: {error}"
                )
                .into(),
            );
        }
    }
    if ui.get_info_open() {
        request_info(ui, &mut state.borrow_mut(), tx);
    }
    if state.borrow_mut().to_edit.take() == Some(ToEdit::Photo(id)) {
        // It does nothing for a photo that cannot be read.
        ui.invoke_enter_editor();
    }
}

/// Fills the information panel.
fn info_read(ui: &AppWindow, details: photo_info::Details) {
    ui.set_info_loading(false);
    ui.set_info_fields(ModelRc::new(VecModel::from(
        details
            .rows
            .into_iter()
            .map(|(label, value)| InfoField {
                label: label.into(),
                value: value.into(),
            })
            .collect::<Vec<_>>(),
    )));
    ui.set_info_notice(details.notice.into());
}

/// Says how copying to the clipboard went.
fn photo_copied(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    id: u64,
    generation: u64,
    result: Result<(), String>,
) {
    let (latest, current) = {
        let mut state = state.borrow_mut();
        let latest = id == state.copy_request.load(Ordering::Relaxed);
        if latest {
            state.copying = None;
        }
        let selection = state.generation.load(Ordering::Relaxed);
        (latest, generation == selection)
    };
    if !latest {
        return;
    }
    ui.set_copying(false);
    // A message about another photo must not replace what this one shows.
    if current && !ui.get_picking() {
        match result {
            Ok(()) => show_copied(ui),
            Err(error) => announce(
                ui,
                crate::say!(
                    "無法複製圖片：{error}",
                    "Unable to copy the picture: {error}"
                ),
            ),
        }
    }
}

/// Says how handing the photo to another program went.
fn handed_over(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    selection: u64,
    waited: bool,
    result: Result<&'static str, String>,
) {
    if waited {
        ui.set_filing(false);
    }
    let same = selection == state.borrow().generation.load(Ordering::Relaxed)
        && !ui.get_editing()
        && !ui.get_picking();
    match result {
        Ok(message) if same && !message.is_empty() => {
            announce(ui, message);
        }
        Ok(_) => {}
        Err(error) => report(ui, state, error),
    }
}

/// Says where the exported copy is. Without a result, choosing a file was cancelled.
fn photo_shared(
    ui: &AppWindow,
    state: &Rc<RefCell<State>>,
    selection: u64,
    result: Option<Result<(PathBuf, bool), String>>,
) {
    ui.set_filing(false);
    if let Some(Err(error)) = result {
        report(
            ui,
            state,
            crate::say!("無法匯出：{error}", "Unable to export: {error}"),
        );
        return;
    }
    // A message about another photo must not replace what this one shows.
    if selection != state.borrow().generation.load(Ordering::Relaxed)
        || ui.get_editing()
        || ui.get_picking()
    {
        return;
    }
    if let Some(Ok((path, exif_kept))) = result {
        let path = photo_info::display_path(&path);
        let note = if exif_kept {
            ""
        } else {
            crate::lang::tr("，但無法保留 EXIF", ", but without its EXIF")
        };
        announce(
            ui,
            crate::say!("已另存{note}：{path}", "Saved{note}: {path}"),
        );
    }
}

/// Moves on from deleted photos, which can be brought back while their folder is open.
fn photos_deleted(ui: &AppWindow, state: &Rc<RefCell<State>>, deletion: Deletion) {
    ui.set_deleting(false);
    let Deletion {
        album,
        gone,
        failed,
        first_error: error,
    } = deletion;
    let paths: Vec<PathBuf> = gone.iter().map(|photo| photo.target.clone()).collect();
    let message = match (paths.len(), failed) {
        (0, _) => {
            announce(
                ui,
                crate::say!(
                    "無法移到資源回收筒：{error}",
                    "Unable to move to the Recycle Bin: {error}"
                ),
            );
            return;
        }
        (1, 0) => crate::lang::tr("已移到資源回收筒", "Moved to the Recycle Bin").into(),
        (count, 0) => crate::say!(
            "已把 {count} 張移到資源回收筒",
            "Moved {count} to the Recycle Bin"
        ),
        (count, _) => crate::say!(
            "已把 {count} 張移到資源回收筒，{failed} 張沒有移動（{error}）",
            "Moved {count} to the Recycle Bin, {failed} not moved ({error})"
        ),
    };
    // Another folder may have been opened meanwhile.
    let here = paths[0].parent() == Some(&state.borrow().folder);
    if here {
        let mut state = state.borrow_mut();
        state.marks.put_away(&paths);
        state.deleted.push(gone);
        // Undoing takes back what was done last.
        state.forgotten = None;
    }
    // The count of those being deleted has served its purpose.
    ui.set_status("".into());
    ui.invoke_show_toast(message.into(), here);
    if album == state.borrow().album {
        remove_photos(ui, state, &paths);
    }
}

/// Shows photos that were brought back, or why they could not be.
fn photos_restored(ui: &AppWindow, state: &Rc<RefCell<State>>, restoration: Restoration) {
    ui.set_deleting(false);
    if restoration.id != state.borrow().shown_request {
        return;
    }
    if !restoration.kept.is_empty() {
        state.borrow_mut().deleted.push(restoration.kept);
    }
    let back = restoration.back.len();
    if back > 0 {
        state.borrow_mut().marks.bring_back(&restoration.back);
        show_restored(ui, state, &restoration.back, restoration.files);
    }
    let error = match restoration.first_error {
        None => return,
        Some(recycle::RestoreError::Gone) => crate::lang::tr(
            "資源回收筒裡找不到這張照片",
            "the photo is not in the Recycle Bin",
        )
        .into(),
        Some(recycle::RestoreError::Failed(error)) => error,
    };
    let message = if back + restoration.failed == 1 {
        crate::say!("無法復原：{error}", "Unable to undo: {error}")
    } else {
        let failed = restoration.failed;
        crate::say!(
            "{failed} 張無法復原：{error}",
            "{failed} could not be brought back: {error}"
        )
    };
    report(ui, state, message);
}
