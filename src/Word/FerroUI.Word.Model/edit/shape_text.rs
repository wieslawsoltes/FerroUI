//! Commands for text while shapes are selected: they are for the text in the shapes.

use super::{Action, Editor, Selection};
use crate::StoryId;

/// What a command for text changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Looks {
    Characters,
    /// For shapes in lines of text the paragraphs around them are meant, and not those in them.
    Paragraphs,
}

impl Editor {
    /// The texts in the selected shapes that a command is for. Empty when it is for the selection
    /// itself.
    pub(super) fn shape_stories(&self, looks: Looks) -> Vec<StoryId> {
        let drawings = self.selected_objects();
        let drawings = drawings
            .iter()
            .filter_map(|at| self.document.drawing_at(at));
        let mut stories = Vec::new();
        for drawing in drawings {
            if looks == Looks::Paragraphs && drawing.anchor.is_none() {
                return Vec::new();
            }
            stories.extend(drawing.stories.iter().copied());
        }
        stories
    }

    /// Runs a change for the selected text on the text in the selected shapes. `None` when none
    /// with text is selected.
    pub(super) fn in_shapes(
        &mut self,
        looks: Looks,
        action: Action,
        change: &mut dyn FnMut(&mut Self) -> bool,
    ) -> Option<bool> {
        let stories = self.shape_stories(looks);
        if stories.is_empty() {
            return None;
        }
        Some(self.change(action, |editor| {
            let (selection, typing) = (editor.selection.clone(), editor.typing.take());
            let mut is_done = false;
            for story in stories {
                let (start, end) = (
                    editor.document.start_of(story),
                    editor.document.end_of(story),
                );
                editor.selection = Selection::new(start, end);
                is_done |= change(editor);
                editor.typing = None;
            }
            (editor.selection, editor.typing) = (selection, typing);
            is_done
        }))
    }
}
