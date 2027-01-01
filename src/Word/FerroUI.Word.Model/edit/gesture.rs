//! Changes that follow the pointer or an input method: made again in another way with every move,
//! and one step to undo at the end.

use super::history::{Action, Record};
use super::{Editor, Selection};
use crate::RunProps;
use std::sync::Arc;

pub(crate) struct Gesture {
    /// What could be done again before it began.
    redo: Vec<Record>,
    selection: Selection,
    typing: Option<Arc<RunProps>>,
    /// The last way is in the document.
    applied: bool,
}

impl Editor {
    /// Begins a change that [`Editor::update_gesture`] makes, and ends one that goes on.
    pub fn begin_gesture(&mut self) {
        self.end_gesture();
        self.history.interrupt();
        self.gesture = Some(Gesture {
            redo: self.history.take_all_redo(),
            selection: self.selection.clone(),
            typing: self.typing.clone(),
            applied: false,
        });
    }

    /// Whether a change is not finished yet.
    pub fn in_gesture(&self) -> bool {
        self.gesture.is_some()
    }

    /// Takes back what the gesture did until now, and makes its change in another way.
    pub fn update_gesture<R>(
        &mut self,
        action: Action,
        change: impl FnOnce(&mut Self) -> R,
    ) -> Option<R> {
        self.gesture.as_ref()?;
        self.revert_gesture();
        let version = self.version;
        let result = self.change(action, change);
        let applied = self.version != version;
        self.history.interrupt();
        if let Some(gesture) = &mut self.gesture {
            gesture.applied = applied;
        }
        Some(result)
    }

    /// Keeps what the gesture did last. Returns whether it changed anything.
    pub fn end_gesture(&mut self) -> bool {
        let Some(gesture) = self.gesture.take() else {
            return false;
        };
        if !gesture.applied {
            self.history.put_all_redo(gesture.redo);
        }
        gesture.applied
    }

    /// Takes back what the gesture did.
    pub fn cancel_gesture(&mut self) -> bool {
        if self.gesture.is_none() {
            return false;
        }
        self.revert_gesture();
        if let Some(gesture) = self.gesture.take() {
            self.history.put_all_redo(gesture.redo);
        }
        true
    }

    fn revert_gesture(&mut self) {
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        let (selection, typing) = (gesture.selection.clone(), gesture.typing.clone());
        if std::mem::take(&mut gesture.applied) {
            self.undo();
            self.history.take_redo();
        }
        self.selection = selection.valid(&self.document);
        self.typing = typing;
    }
}
