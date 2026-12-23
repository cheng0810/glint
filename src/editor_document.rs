//! Editing state and undo history, independent of Slint and background workers.
use crate::{annotate::Shape, editing::Edit};

const HISTORY_LIMIT: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Adjustment {
    pub(crate) brightness: i32,
    pub(crate) contrast: f32,
    pub(crate) saturation: f32,
    pub(crate) warmth: f32,
}

impl Default for Adjustment {
    fn default() -> Self {
        Self {
            brightness: 0,
            contrast: 0.,
            saturation: 100.,
            warmth: 0.,
        }
    }
}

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

    pub(crate) fn adjustment(&self) -> Adjustment {
        self.ops
            .iter()
            .find_map(|operation| match operation {
                Edit::Adjust {
                    brightness,
                    contrast,
                    saturation,
                    warmth,
                } => Some(Adjustment {
                    brightness: *brightness,
                    contrast: *contrast,
                    saturation: *saturation,
                    warmth: *warmth,
                }),
                _ => None,
            })
            .unwrap_or_default()
    }

    pub(crate) fn set_adjustment(&mut self, adjustment: Adjustment) {
        if self.adjustment() == adjustment {
            return;
        }
        if self.adjustment_before.is_none() {
            self.adjustment_before = Some(self.ops.clone());
        }
        self.ops
            .retain(|operation| !matches!(operation, Edit::Adjust { .. }));
        if adjustment != Adjustment::default() {
            // Keep one persistent adjustment before composition operations.
            self.ops.insert(
                0,
                Edit::Adjust {
                    brightness: adjustment.brightness,
                    contrast: adjustment.contrast,
                    saturation: adjustment.saturation,
                    warmth: adjustment.warmth,
                },
            );
        }
        self.redo.clear();
    }

    /// How far the picture was straightened since the last other composition step.
    pub(crate) fn straightening(&self) -> f32 {
        match self.ops.last() {
            Some(Edit::Straighten { degrees }) => *degrees,
            _ => 0.,
        }
    }

    pub(crate) fn set_straightening(&mut self, degrees: f32) {
        if self.straightening() == degrees {
            return;
        }
        if self.adjustment_before.is_none() {
            self.adjustment_before = Some(self.ops.clone());
        }
        if matches!(self.ops.last(), Some(Edit::Straighten { .. })) {
            self.ops.pop();
        }
        if degrees != 0. {
            self.ops.push(Edit::Straighten { degrees });
        }
        self.redo.clear();
    }

    pub(crate) fn effective(&self) -> Vec<Edit> {
        self.ops.clone()
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.effective() != self.saved
    }

    /// A slider is being moved or a number typed.
    pub(crate) fn is_adjusting(&self) -> bool {
        self.adjustment_before.is_some()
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

    pub(crate) fn shape(&self, index: usize) -> Option<&Shape> {
        match self.ops.get(index) {
            Some(Edit::Draw(shape)) => Some(shape),
            _ => None,
        }
    }

    /// Changes a shape as part of one step that `finish_adjustment` ends.
    pub(crate) fn set_shape(&mut self, index: usize, shape: Shape) {
        if self.shape(index).is_none_or(|current| *current == shape) {
            return;
        }
        if self.adjustment_before.is_none() {
            self.adjustment_before = Some(self.ops.clone());
        }
        self.ops[index] = Edit::Draw(shape);
    }

    pub(crate) fn remove_shape(&mut self, index: usize) {
        self.finish_adjustment();
        if self.shape(index).is_some() {
            let before = self.ops.clone();
            self.ops.remove(index);
            self.record(before);
        }
    }

    /// Puts back what the unfinished step changed.
    pub(crate) fn cancel_adjustment(&mut self) {
        if let Some(before) = self.adjustment_before.take() {
            self.ops = before;
        }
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

    fn adjusted(brightness: i32, contrast: f32, saturation: f32) -> Adjustment {
        Adjustment {
            brightness,
            contrast,
            saturation,
            ..Default::default()
        }
    }

    #[test]
    fn straightening_is_one_step_that_later_composition_builds_on() {
        let mut document = Document::default();
        document.set_adjustment(adjusted(10, 0., 100.));
        document.finish_adjustment();
        for degrees in [0.5, 1., 2.5] {
            document.set_straightening(degrees);
        }
        document.finish_adjustment();
        assert_eq!(document.straightening(), 2.5);
        assert_eq!(document.ops.len(), 2);
        document.set_adjustment(adjusted(20, 0., 100.));
        document.finish_adjustment();
        assert_eq!(
            document.straightening(),
            2.5,
            "an adjustment is no composition"
        );
        document.push(Edit::FlipH);
        assert_eq!(document.straightening(), 0.);
        document.set_straightening(-1.);
        document.finish_adjustment();
        assert_eq!(document.ops.len(), 4);
        document.undo();
        document.undo();
        assert_eq!(document.straightening(), 2.5);
        document.set_straightening(0.);
        document.finish_adjustment();
        assert_eq!(document.ops.len(), 1);
        document.undo();
        assert_eq!(document.straightening(), 2.5);
    }

    #[test]
    fn adjustments_are_persistent_and_each_gesture_is_one_history_entry() {
        let mut document = Document::default();
        document.set_adjustment(adjusted(10, 0., 100.));
        document.set_adjustment(adjusted(20, 0., 100.));
        document.finish_adjustment();
        document.push(Edit::Rotate);
        document.set_adjustment(adjusted(30, 5., 90.));
        document.finish_adjustment();
        document.mark_saved();
        document.undo();
        assert_eq!(document.adjustment(), adjusted(20, 0., 100.));
        assert!(matches!(document.ops.last(), Some(Edit::Rotate)));
        document.redo();
        assert_eq!(document.adjustment(), adjusted(30, 5., 90.));
        assert!(!document.is_dirty());
        document.set_adjustment(adjusted(0, 0., 100.));
        document.finish_adjustment();
        document.undo();
        assert_eq!(document.adjustment(), adjusted(30, 5., 90.));
    }

    #[test]
    fn changing_a_shape_is_one_step_that_can_be_called_off() {
        let mosaic = |x| Shape::Mosaic {
            from: (x, 0.1),
            to: (x + 0.2, 0.3),
        };
        let mut document = Document::default();
        document.push(Edit::Draw(mosaic(0.1)));
        document.push(Edit::Rotate);
        for x in [0.2, 0.3, 0.4] {
            document.set_shape(0, mosaic(x));
        }
        document.finish_adjustment();
        assert_eq!(document.shape(0), Some(&mosaic(0.4)));
        document.undo();
        assert_eq!(document.shape(0), Some(&mosaic(0.1)));
        document.set_shape(0, mosaic(0.5));
        document.cancel_adjustment();
        assert!(document.can_redo(), "a canceled drag changes nothing");
        document.redo();
        assert_eq!(document.shape(0), Some(&mosaic(0.4)));
        document.set_shape(1, mosaic(0.7));
        document.remove_shape(1);
        assert_eq!(document.ops.len(), 2, "a turn is no shape");
        document.remove_shape(0);
        assert_eq!(document.ops, vec![Edit::Rotate]);
        document.undo();
        assert_eq!(document.shape(0), Some(&mosaic(0.4)));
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
            warmth: 0.,
        };
        document.set_adjustment(adjusted(20, 0., 100.));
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
