//! Going through the comments, and the one that is written.

use super::{EditorPane, PresentationEditor};
use ferroui_base::reactive::Subscription;
use std::rc::Rc;

impl PresentationEditor {
    /// The identifier of the comment that commands are about.
    pub fn current_comment(&self) -> Option<String> {
        self.comment.borrow().clone()
    }

    pub fn set_current_comment(&self, comment: Option<&str>) {
        let comment = comment.map(str::to_owned);
        if self.comment.replace(comment.clone()) != comment {
            self.raise_comment();
        }
    }

    /// What is written in the pane: an empty text for a new comment, or `reply:` and `edit:` with
    /// the identifier of a comment.
    pub(crate) fn written_comment(&self) -> Option<String> {
        self.written_comment.borrow().clone()
    }

    pub(crate) fn set_written_comment(&self, comment: Option<&str>) {
        let comment = comment.map(str::to_owned);
        if self.written_comment.replace(comment.clone()) != comment {
            self.raise_comment();
        }
    }

    /// Calls a handler when another comment is the current one, or is written.
    pub(crate) fn comment_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        crate::util::subscribe(&self.comment_handlers, Rc::new(handler))
    }

    fn raise_comment(&self) {
        for (_, handler) in self.comment_handlers.snapshot().iter() {
            handler();
        }
        self.post_status();
    }

    pub(super) fn new_comment(&self) -> bool {
        self.show_pane(Some(EditorPane::Comments));
        self.set_written_comment(Some(""));
        true
    }

    pub(super) fn show_comment(&self, comment: &str) {
        self.show_pane(Some(EditorPane::Comments));
        self.set_current_comment(Some(comment));
    }

    pub(super) fn delete_comment(&self) -> bool {
        let Some(session) = self.session() else { return false };
        // The one that is chosen, or the only one.
        let here: Vec<String> = session.read(|editor| editor.comments().iter().map(|one| one.id.to_string()).collect());
        let current = self.current_comment().filter(|current| here.contains(current));
        let Some(comment) = current.or_else(|| here.first().cloned().filter(|_| here.len() == 1)) else { return false };
        self.set_current_comment(None);
        session.edit(|editor| editor.delete_comment(&comment))
    }

    pub(super) fn go_to_comment(&self, forward: bool) -> bool {
        let Some(session) = self.session() else { return false };
        let current = self.current_comment();
        let Some(comment) = session.edit(|editor| editor.next_comment(current.as_deref(), forward)) else {
            return false;
        };
        self.show_comment(&comment.id);
        true
    }
}
