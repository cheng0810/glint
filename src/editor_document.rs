//! Editing state and undo history, independent of Slint and background workers.
use crate::editing::Edit;

const HISTORY_LIMIT: usize = 100;

#[derive(Default)]
pub(crate) struct Document {
    // Gesture previews may update operations before recording one completed action.
    pub(crate) ops: Vec<Edit>,
    undo: Vec<Vec<Edit>>,
    redo: Vec<Vec<Edit>>,
    saved: Vec<Edit>,
    adjustment_before: Option<Vec<Edit>>,
}

impl Document {
    /// Starts from the quarter turns made in the viewer. They are not an unsaved edit, and a
    /// reset removes them.
    pub(crate) fn turned(turns: i32) -> Self {
        let ops = vec![Edit::Rotate; turns.max(0) as usize];
        Self {
            saved: ops.clone(),
            ops,
            ..Default::default()
        }
    }

    pub(crate) fn adjustment(&self) -> (i32, f32, f32) {
        self.ops
            .iter()
            .find_map(|operation| match operation {
                Edit::Adjust {
                    brightness,
                    contrast,
                    saturation,
                } => Some((*brightness, *contrast, *saturation)),
                _ => None,
            })
            .unwrap_or((0, 0., 100.))
    }

    pub(crate) fn set_adjustment(&mut self, brightness: i32, contrast: f32, saturation: f32) {
        if self.adjustment() == (brightness, contrast, saturation) {
            return;
        }
        if self.adjustment_before.is_none() {
            self.adjustment_before = Some(self.ops.clone());
        }
        self.ops
            .retain(|operation| !matches!(operation, Edit::Adjust { .. }));
        if (brightness, contrast, saturation) != (0, 0., 100.) {
            // Keep one persistent adjustment before composition operations.
            self.ops.insert(
                0,
                Edit::Adjust {
                    brightness,
                    contrast,
                    saturation,
                },
            );
        }
        self.redo.clear();
    }

    pub(crate) fn effective(&self) -> Vec<Edit> {
        self.ops.clone()
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.effective() != self.saved
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.adjustment_before.is_some()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub(crate) fn mark_saved(&mut self) {
        self.saved = self.effective();
    }

    pub(crate) fn record(&mut self, before: Vec<Edit>) {
        if before == self.ops {
            return;
        }
        self.undo.push(before);
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub(crate) fn push(&mut self, operation: Edit) {
        self.finish_adjustment();
        let before = self.ops.clone();
        self.ops.push(operation);
        self.record(before);
    }

    pub(crate) fn finish_adjustment(&mut self) {
        if let Some(before) = self.adjustment_before.take() {
            self.record(before);
        }
    }

    pub(crate) fn undo(&mut self) {
        self.finish_adjustment();
        if let Some(before) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.ops, before));
        }
    }

    pub(crate) fn redo(&mut self) {
        self.finish_adjustment();
        if let Some(after) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.ops, after));
        }
    }

    pub(crate) fn reset(&mut self) {
        self.finish_adjustment();
        let before = std::mem::take(&mut self.ops);
        self.record(before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adjustments_are_persistent_and_each_gesture_is_one_history_entry() {
        let mut document = Document::default();
        document.set_adjustment(10, 0., 100.);
        document.set_adjustment(20, 0., 100.);
        document.finish_adjustment();
        document.push(Edit::Rotate);
        document.set_adjustment(30, 5., 90.);
        document.finish_adjustment();
        document.mark_saved();
        document.undo();
        assert_eq!(document.adjustment(), (20, 0., 100.));
        assert!(matches!(document.ops.last(), Some(Edit::Rotate)));
        document.redo();
        assert_eq!(document.adjustment(), (30, 5., 90.));
        assert!(!document.is_dirty());
        document.set_adjustment(0, 0., 100.);
        document.finish_adjustment();
        document.undo();
        assert_eq!(document.adjustment(), (30, 5., 90.));
    }

    #[test]
    fn turns_from_the_viewer_are_clean_until_reset() {
        let mut document = Document::turned(3);
        assert_eq!(document.effective(), vec![Edit::Rotate; 3]);
        assert!(!document.is_dirty() && !document.can_undo());
        document.reset();
        assert!(document.ops.is_empty() && document.is_dirty());
        document.undo();
        assert!(!document.is_dirty());
    }

    #[test]
    fn saved_checkpoint_tracks_undo_redo_and_reset() {
        let mut document = Document::default();
        document.push(Edit::Rotate);
        document.mark_saved();
        assert!(!document.is_dirty());
        document.push(Edit::FlipH);
        assert!(document.is_dirty());
        document.undo();
        assert!(!document.is_dirty());
        document.redo();
        assert!(document.is_dirty());
        let before = document.effective();
        document.reset();
        assert!(document.ops.is_empty());
        document.undo();
        assert_eq!(document.effective(), before);
    }

    #[test]
    fn adjustments_and_new_edits_keep_history_consistent() {
        let mut document = Document::default();
        let adjustment = Edit::Adjust {
            brightness: 20,
            contrast: 0.,
            saturation: 100.,
        };
        document.set_adjustment(20, 0., 100.);
        document.undo();
        assert!(!document.is_dirty());
        document.redo();
        assert_eq!(document.ops, vec![adjustment]);
        document.undo();
        document.push(Edit::Rotate);
        assert!(!document.can_redo());
        for _ in 0..150 {
            document.push(Edit::FlipH);
        }
        assert_eq!(document.undo.len(), HISTORY_LIMIT);
    }
}
