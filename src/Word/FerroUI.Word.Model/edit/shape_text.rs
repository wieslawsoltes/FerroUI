//! Commands for text while shapes are selected: they are for the text in the shapes.

use super::{Action, Editor, Selection};
use crate::{Drawing, Position, StoryId};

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
        if let Some((at, members)) = self.selected_members() {
            let drawing = self.document.drawing_at(&at);
            let all = drawing.map(Drawing::members).unwrap_or_default();
            let is_selected = |path: &[u32]| members.iter().any(|way| path.starts_with(way));
            let all = all.into_iter().filter(|member| is_selected(&member.path));
            return all.flat_map(|member| member.stories).collect();
        }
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

    /// The place of the only selected shape, when it floats and can have a text. In a group it is
    /// the one that is selected in it.
    pub(super) fn selected_shape(&self) -> Option<Position> {
        let at = self.selected_object()?;
        let is_one = match self.selected_members() {
            Some((_, members)) => members.len() == 1,
            None => {
                self.selection.others.is_empty() && self.document.drawing_at(&at)?.anchor.is_some()
            }
        };
        let drawing = self.selected_drawing().filter(|_| is_one)?;
        drawing.can_have_text().then_some(at)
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
