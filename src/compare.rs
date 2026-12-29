//! Keeps one photo on the left while the others are browsed beside it.
use crate::{AppWindow, State, select};
use slint::ComponentHandle;
use std::{cell::RefCell, path::PathBuf, rc::Rc};

/// The photo to begin with beside the one at `index`: the next, or the previous at the end.
fn beside(index: usize, total: usize) -> Option<usize> {
    if index + 1 < total {
        Some(index + 1)
    } else {
        index.checked_sub(1)
    }
}

/// Where a step leads. It passes over the photo that is on the left already.
fn step(index: usize, total: usize, delta: i32, pinned: Option<usize>) -> Option<usize> {
    let next = |index: usize| {
        index
            .checked_add_signed(delta as isize)
            .filter(|next| *next < total)
    };
    let first = next(index)?;
    if Some(first) == pinned {
        next(first)
    } else {
        Some(first)
    }
}

/// The photo to select once another has left the album: not the pinned one, unless it is the last.
fn replacement(next: usize, total: usize, pinned: Option<usize>) -> usize {
    if Some(next) == pinned {
        beside(next, total).unwrap_or(next)
    } else {
        next
    }
}

/// `next` as an index into `files`, or its neighbor if the photo there is the pinned one.
pub(crate) fn pass_over(ui: &AppWindow, state: &State, files: &[PathBuf], next: usize) -> usize {
    replacement(next, files.len(), pinned_in(ui, state, files))
}

fn pinned(ui: &AppWindow, state: &State) -> Option<usize> {
    pinned_in(ui, state, &state.files)
}

fn pinned_in(ui: &AppWindow, state: &State, files: &[PathBuf]) -> Option<usize> {
    let name = state.pinned.as_deref().filter(|_| ui.get_pair_open())?;
    files.iter().position(|file| file.file_name() == Some(name))
}

pub(crate) fn neighbor(ui: &AppWindow, state: &State, delta: i32) -> Option<usize> {
    step(state.index, state.files.len(), delta, pinned(ui, state))
}

/// Pins the photo on screen and shows another one beside it.
fn begin(ui: &AppWindow, state: &Rc<RefCell<State>>) {
    let (name, other) = {
        let state = state.borrow();
        let name = state
            .files
            .get(state.index)
            .and_then(|file| file.file_name());
        (
            name.map(ToOwned::to_owned),
            beside(state.index, state.files.len()),
        )
    };
    let (Some(name), Some(other)) = (name, other) else {
        return;
    };
    // The pixels are on screen already, so nothing is decoded for it.
    ui.set_pinned_photo(ui.get_photo());
    ui.set_pinned_width(ui.get_image_width());
    ui.set_pinned_height(ui.get_image_height());
    ui.set_pinned_turns(ui.get_quarter_turns());
    ui.set_pinned_name(name.to_string_lossy().as_ref().into());
    {
        let mut state = state.borrow_mut();
        state.pinned = Some(name);
        state.pinned_whole = crate::detail::shown_whole(ui);
    }
    ui.set_pair_open(true);
    select(ui, state, other);
}

/// Leaves the photo on the right, and frees the other one.
pub(crate) fn end(ui: &AppWindow) {
    if ui.get_pair_open() {
        // The photo that is held may be the one that goes.
        ui.invoke_end_peek();
        ui.set_pair_open(false);
        ui.set_pinned_photo(slint::Image::default());
    }
}

/// Ends the comparison once the pinned photo is gone or is itself the one selected.
pub(crate) fn refresh(ui: &AppWindow, state: &State) {
    match pinned(ui, state) {
        Some(index) if index != state.index => {
            ui.set_pinned_marked(state.marks.contains(&state.files[index]));
        }
        _ => end(ui),
    }
}

pub(crate) fn install(ui: &AppWindow, state: &Rc<RefCell<State>>) {
    let (weak, state) = (ui.as_weak(), state.clone());
    ui.on_compare_photos(move || {
        if let Some(ui) = weak.upgrade() {
            begin(&ui, &state);
        }
    });
    let weak = ui.as_weak();
    ui.on_end_pair(move || {
        if let Some(ui) = weak.upgrade() {
            end(&ui);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_pass_over_the_pinned_photo() {
        assert_eq!(beside(0, 3), Some(1));
        assert_eq!(beside(2, 3), Some(1));
        assert_eq!(beside(0, 1), None);
        assert_eq!(step(0, 4, 1, Some(1)), Some(2));
        assert_eq!(step(3, 4, -1, Some(2)), Some(1));
        assert_eq!(step(1, 3, 1, Some(2)), None);
        assert_eq!(step(1, 3, -1, Some(0)), None);
        assert_eq!(step(1, 3, 1, None), Some(2));
        assert_eq!(step(0, 3, -1, None), None);
        assert_eq!(replacement(1, 3, Some(1)), 2);
        assert_eq!(replacement(1, 2, Some(1)), 0);
        assert_eq!(replacement(0, 1, Some(0)), 0);
        assert_eq!(replacement(1, 3, Some(0)), 1);
    }
}
