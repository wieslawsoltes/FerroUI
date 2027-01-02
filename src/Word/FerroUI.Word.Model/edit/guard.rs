//! What may be changed: the protection of the document, and the locks of content controls.

use super::Editor;
use crate::content::*;
use crate::{FormKind, Position, ProtectionKind, TextRange};
use std::sync::Arc;

impl Editor {
    /// Whether the selected text can be changed.
    pub fn can_edit_selection(&self) -> bool {
        self.selection
            .ranges(&self.document)
            .iter()
            .all(|range| self.can_edit(range))
    }

    /// Whether text can be changed.
    pub fn can_edit(&self, range: &TextRange) -> bool {
        if self.read_only {
            return false;
        }
        let kind = self.protection();
        let allowed = match kind {
            ProtectionKind::None | ProtectionKind::TrackedChanges => true,
            ProtectionKind::Comments | ProtectionKind::ReadOnly => {
                let comment = self
                    .document
                    .story(range.start.story)
                    .is_some_and(|story| story.kind == StoryKind::Comment);
                (comment && kind == ProtectionKind::Comments) || self.is_permitted(range)
            }
            ProtectionKind::Forms => self.is_in_form(range),
        };
        allowed && !self.is_locked(range)
    }

    /// Whether the document takes changes of its formatting.
    pub fn can_format(&self, range: &TextRange) -> bool {
        self.protection() != ProtectionKind::Forms && self.can_edit(range)
    }

    /// The protection that is on.
    pub fn protection(&self) -> ProtectionKind {
        let protection = self.document.settings.protection();
        protection
            .kind
            .filter(|_| protection.enforced)
            .unwrap_or(ProtectionKind::None)
    }

    /// The range is in a part that everybody, or this author, may change.
    fn is_permitted(&self, range: &TextRange) -> bool {
        let Some(story) = self.document.story(range.start.story) else {
            return false;
        };
        let mut open: Vec<(&crate::Str, bool)> = Vec::new();
        let last = story.last();
        let mut inside = false;
        for (path, paragraph) in story.paragraphs(&story.first(), &last) {
            for point in &paragraph.points {
                let place = Position::new(range.start.story, path.clone(), point.offset as usize);
                if inside
                    && place >= range.end
                    && matches!(point.kind, PointKind::PermissionEnd { .. })
                {
                    return true;
                }
                match &point.kind {
                    PointKind::PermissionStart {
                        id, editor, group, ..
                    } if place <= range.start => {
                        let mine = group.as_deref() == Some("everyone")
                            || editor.as_ref().is_some_and(|editor| *editor == self.author);
                        open.push((id, mine));
                    }
                    PointKind::PermissionEnd { id } if place < range.start => {
                        open.retain(|(other, _)| *other != id);
                    }
                    _ => {}
                }
                inside = open.iter().any(|(_, mine)| *mine);
            }
            if path > range.end.path && !inside {
                return false;
            }
        }
        inside
    }

    /// The range is in a field of a form or a content control of one part of the text.
    fn is_in_form(&self, range: &TextRange) -> bool {
        let Some(story) = self.document.story(range.start.story) else {
            return false;
        };
        // A section can be left out of the protection of forms.
        let open_section = range.start.story == StoryId::BODY
            && self
                .document
                .sections()
                .iter()
                .find(|(end, _)| range.start.path.block as usize <= *end)
                .is_some_and(|(_, section)| section.form_protection == Some(false));
        if open_section {
            return true;
        }
        let in_control = |position: &Position| {
            let paragraph = story.paragraph(&position.path)?;
            let wrap = super::text::wrap_between(paragraph, position.offset as usize);
            Wrap::control(wrap.as_ref())
                .or_else(|| Wrap::control(paragraph.wrap.as_ref()))
                .map(|(wrap, _)| Arc::as_ptr(wrap))
        };
        if let (Some(one), Some(two)) = (in_control(&range.start), in_control(&range.end)) {
            return one == two;
        }
        let form = self.document.form_at(&range.start);
        form.is_some_and(|form| {
            let is_open = match &form.data.kind {
                FormKind::Text(text) => form.data.is_enabled && text.is_typed(),
                _ => false,
            };
            let result = form.field.result().filter(|_| is_open);
            result.is_some_and(|result| result.start <= range.start && range.end <= result.end)
        })
    }

    /// The range touches the content of a control that is locked, or would delete a control that
    /// must stay.
    fn is_locked(&self, range: &TextRange) -> bool {
        let Some(story) = self.document.story(range.start.story) else {
            return false;
        };
        let locks = |wrap: Option<&Arc<Wrap>>, whole: bool| {
            Wrap::chain(wrap).any(|wrap| match &wrap.kind {
                WrapKind::Control(control) => match control.lock {
                    Some(ControlLock::Content | ControlLock::Both) => true,
                    Some(ControlLock::Control) => whole,
                    _ => false,
                },
                _ => false,
            })
        };
        if range.is_empty() {
            let Some(paragraph) = story.paragraph(&range.start.path) else {
                return false;
            };
            let wrap = super::text::wrap_between(paragraph, range.start.offset as usize);
            return locks(wrap.as_ref(), false) || locks(paragraph.wrap.as_ref(), false);
        }
        story
            .paragraphs(&range.start.path, &range.end.path)
            .any(|(path, paragraph)| {
                let Some((from, to, _)) = range.in_paragraph(&path, paragraph.len()) else {
                    return false;
                };
                let runs = || {
                    paragraph
                        .spans()
                        .filter(move |(start, run)| {
                            *start < to && start + run.length as usize > from
                        })
                        .map(|(_, run)| run)
                };
                // A control goes with its text when nothing of it is left.
                let whole = |wrap: &Arc<Wrap>| {
                    let mut all = 0;
                    for (start, run) in paragraph.spans() {
                        if Wrap::chain(run.wrap.as_ref()).any(|other| Arc::ptr_eq(other, wrap)) {
                            let end = start + run.length as usize;
                            if start < from || end > to {
                                return false;
                            }
                            all += end - start;
                        }
                    }
                    all > 0 && (from, to) != (0, 0)
                };
                locks(paragraph.wrap.as_ref(), false)
                    || runs().any(|run| {
                        run.wrap.as_ref().is_some_and(|wrap| {
                            let whole = Wrap::control(Some(wrap))
                                .is_some_and(|(control, _)| whole(control));
                            locks(Some(wrap), whole)
                        })
                    })
            })
    }
}
