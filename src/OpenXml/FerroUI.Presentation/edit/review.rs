//! The commands for comments.

use super::Editor;
use crate::model::{Comment, CommentStatus};
use ferroui_drawingml::text::TextBody;
use ferroui_openxml::units::pixels_to_emu;

impl Editor {
    /// The comments on the slide that is edited.
    pub fn comments(&self) -> Vec<Comment> {
        self.slide().map(|slide| self.document().comments(slide)).unwrap_or_default()
    }

    /// Changes the comments of the slide. `change` says whether it did something.
    fn change_comments(
        &mut self,
        name: &'static str,
        change: impl FnOnce(&mut crate::model::Presentation, &mut Vec<Comment>) -> bool,
    ) -> bool {
        let Some(slide) = self.slide() else { return false };
        self.change_document(name, |document| {
            let mut comments = document.comments(slide);
            if !change(document, &mut comments) {
                return false;
            }
            document.set_comments(slide, &comments);
            true
        })
    }

    /// The time as comments have it.
    fn written_now(&self) -> String {
        let now = self.now.unwrap_or_default();
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000",
            now.year.max(1_601),
            now.month.max(1),
            now.day.max(1),
            now.hour,
            now.minute,
            now.second
        )
    }

    /// Adds a comment about the selected shape, or about the slide.
    pub fn add_comment(&mut self, author: &str, initials: &str, text: &str) -> bool {
        let now = self.written_now();
        let shape = self.selected().into_iter().next();
        self.change_comments("New Comment", |document, comments| {
            let author = document.comment_author(author, initials);
            let id = document.new_comment_id(&author);
            let mut comment = Comment::new(&id, &author, &now, text);
            if let Some(shape) = shape {
                let corner = shape.bounds().top_right();
                comment.position = Some((pixels_to_emu(corner.x).max(0), pixels_to_emu(corner.y).max(0)));
                comment.shape = Some(shape.shape.id);
            }
            comments.push(comment);
            true
        })
    }

    pub fn reply_to_comment(&mut self, comment: &str, author: &str, initials: &str, text: &str) -> bool {
        let now = self.written_now();
        self.change_comments("Reply", |document, comments| {
            let Some(comment) = comments.iter_mut().find(|known| &*known.id == comment) else { return false };
            let author = document.comment_author(author, initials);
            let id = document.new_comment_id(&author);
            comment.replies.push(Comment::new(&id, &author, &now, text));
            true
        })
    }

    /// Changes the text of a comment or of an answer.
    pub fn edit_comment(&mut self, comment: &str, text: &str) -> bool {
        self.change_comments("Edit Comment", |_, comments| {
            let all = comments.iter_mut().flat_map(|thread| {
                // The thread itself cannot be borrowed together with its answers.
                let is_thread = &*thread.id == comment;
                if is_thread {
                    vec![thread]
                } else {
                    thread.replies.iter_mut().collect()
                }
            });
            let Some(comment) = { all }.find(|known| &*known.id == comment) else { return false };
            comment.text = TextBody::new(text);
            true
        })
    }

    /// Deletes an answer, or a comment with all its answers.
    pub fn delete_comment(&mut self, comment: &str) -> bool {
        self.change_comments("Delete Comment", |_, comments| {
            let count = |comments: &Vec<Comment>| comments.iter().map(|known| known.replies.len() + 1).sum::<usize>();
            let before = count(comments);
            comments.retain(|known| &*known.id != comment);
            comments.iter_mut().for_each(|thread| thread.replies.retain(|known| &*known.id != comment));
            count(comments) != before
        })
    }

    /// Resolves a thread or opens it again. Only the threaded form of comments can say this, so the
    /// document has it after this.
    pub fn resolve_comment(&mut self, comment: &str, is_resolved: bool) -> bool {
        let Some(slide) = self.slide() else { return false };
        // The identifiers are others in the other form, but not the order.
        let Some(index) = self.comments().iter().position(|known| &*known.id == comment) else { return false };
        self.change_document("Resolve Comment", |document| {
            document.use_threaded_comments();
            let mut comments = document.comments(slide);
            let Some(comment) = comments.get_mut(index) else { return false };
            comment.status = if is_resolved { CommentStatus::Resolved } else { CommentStatus::Active };
            document.set_comments(slide, &comments);
            true
        })
    }

    /// Goes to the next slide with comments, or to the one before. Returns the comment to show.
    pub fn next_comment(&mut self, current: Option<&str>, forward: bool) -> Option<Comment> {
        let count = self.document().slide_count();
        let slide = self.slide()?;
        let here = self.comments();
        let at = current.and_then(|current| here.iter().position(|known| &*known.id == current));
        let beside = match (at, forward) {
            (Some(at), true) => here.get(at + 1),
            (Some(at), false) => at.checked_sub(1).and_then(|at| here.get(at)),
            (None, _) => here.first(),
        };
        if let Some(comment) = beside {
            return Some(comment.clone());
        }
        for step in 1..=count {
            let other = if forward { (slide + step) % count } else { (slide + count - step) % count };
            let mut comments = self.document().comments(other);
            if !comments.is_empty() {
                self.select_slides(&[other], other);
                return Some(if forward { comments.swap_remove(0) } else { comments.pop()? });
            }
        }
        None
    }
}
