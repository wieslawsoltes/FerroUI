//! Playing the transition and the animations of a slide in the editor.

use super::PresentationEditor;

impl PresentationEditor {
    pub(super) fn preview_transition(&self) -> bool {
        false
    }

    pub(super) fn preview_animations(&self) -> bool {
        false
    }

    pub(super) fn start_show(&self, _from_start: bool, _presenter: bool) -> bool {
        false
    }
}
