//! The tip that tells what is under the pointer: where a link leads, the text of a note, and who
//! changed the text and when.

use super::target::Target;
use super::WordCanvas;
use crate::panes::{author_name, date_text};
use ferroui_base::Point;
use ferroui_controls::ToolTip;
use ferroui_word_model::edit::Editor;
use ferroui_word_model::{Author, Hyperlink, Object, Position, RevisionKind, Run, TextRange, Wrap};
use std::rc::Rc;

/// Longer texts are cut, as a tip is for a look at them.
const LONGEST: usize = 400;

/// What a tip is about, so that it stays while the pointer moves over it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tip {
    range: TextRange,
    text: String,
}

impl WordCanvas {
    /// Lets the tip tell about what the pointer is over, or takes it away.
    pub(super) fn update_tip(&self, target: Option<(&Target, Point)>) {
        let (place, link) = match target {
            Some((Target::Text(_, hit), _)) => match &hit.character {
                Some(at) => (Some(at), self.link_of_text(at)),
                None => (None, None),
            },
            Some((Target::Object(object), at)) => {
                let (start, offset) = (&object.position, object.position.offset as usize);
                let link = self.link_of(object, at);
                let link = link.map(|link| (part(start, offset, offset + 1), link));
                (Some(start), link)
            }
            _ => (None, None),
        };
        let follows = match self.is_read_only() {
            true => "Click to follow the link",
            false => "Ctrl+Click to follow the link",
        };
        let tip = place.and_then(|at| {
            self.read(|editor| tip_at(editor, at, link, follows))
                .flatten()
        });
        let old = self.tip.borrow().clone();
        if tip == old {
            return;
        }
        // One that is open would stay where it is, so the next one opens anew.
        if old.is_some() {
            ToolTip::set_is_open(self, false);
        }
        let text = tip.as_ref().map(|tip| Rc::new(tip.text.clone()) as _);
        ToolTip::set_tip(self, text);
        *self.tip.borrow_mut() = tip;
    }
}

/// The tip for the character behind a place. `link` is the link that it belongs to.
fn tip_at(
    editor: &Editor,
    at: &Position,
    link: Option<(TextRange, Hyperlink)>,
    follows: &str,
) -> Option<Tip> {
    let document = editor.document();
    let paragraph = document.paragraph(at)?;
    let offset = at.offset as usize;
    let note = match paragraph.object_at(offset).map(|object| &**object) {
        Some(Object::Note { story, .. }) => document.story(*story),
        _ => None,
    };
    if let Some(note) = note {
        return Some(Tip {
            range: part(at, offset, offset + 1),
            text: cut(note.plain_text().trim()),
        });
    }
    if let Some((range, link)) = link {
        let text = format!("{}\n{follows}", leads_to(editor, &link));
        return Some(Tip { range, text });
    }
    if let Some(placed) = document.form_at(at) {
        // What the form says about the field.
        let words = [&placed.data.status, &placed.data.help];
        let words = words.into_iter().find(|text| !text.trim().is_empty());
        return words.map(|text| Tip {
            range: placed.field.range(),
            text: cut(text),
        });
    }
    // Text of several parts that somebody changed at once.
    let mut found: Option<(usize, usize, (&str, &Author))> = None;
    for (start, run) in paragraph.spans() {
        let end = start + run.length as usize;
        let own = change_of(run);
        match &mut found {
            Some((_, last, known)) if own.as_ref() == Some(known) => *last = end,
            Some((_, last, _)) if offset < *last => break,
            _ if start > offset => return None,
            _ => found = own.map(|own| (start, end, own)),
        }
    }
    let (start, end, (kind, author)) = found.filter(|(_, end, _)| offset < *end)?;
    let who = author_name(author);
    let range = part(at, start, end);
    let shown = cut(document.text_of(&range).trim());
    let mut text = match date_text(author) {
        Some(when) => format!("{who}, {when}, {kind}"),
        None => format!("{who}, {kind}"),
    };
    if !shown.is_empty() {
        text.push_str(":\n");
        text.push_str(&shown);
    }
    Some(Tip { range, text })
}

/// How a part of the text was changed, and who did it.
fn change_of(run: &Run) -> Option<(&'static str, &Author)> {
    if let Some(revision) = Wrap::revisions(run.wrap.as_ref()).next() {
        let kind = match revision.kind {
            RevisionKind::Inserted => "inserted",
            RevisionKind::Deleted => "deleted",
            RevisionKind::MovedTo => "moved here",
            RevisionKind::MovedFrom => "moved away",
        };
        return Some((kind, &revision.author));
    }
    let change = run.props.change.as_ref()?;
    Some(("formatted", &change.author))
}

/// Where a link leads, in the words of its author when they gave some.
fn leads_to(editor: &Editor, link: &Hyperlink) -> String {
    if let Some(tooltip) = link
        .tooltip
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        return cut(tooltip);
    }
    match (&link.target, &link.anchor) {
        (Some(target), Some(anchor)) => cut(&format!("{target}#{anchor}")),
        (Some(target), None) => cut(target),
        (None, Some(anchor)) => {
            let document = editor.document();
            let text = document.bookmark(anchor).and_then(|bookmark| {
                let text = document.paragraph(&bookmark.range.start)?.plain_text();
                let words: Vec<_> = text.split_whitespace().collect();
                Some(cut(&words.join(" "))).filter(|text| !text.is_empty())
            });
            text.unwrap_or_else(|| "Current document".to_owned())
        }
        (None, None) => String::new(),
    }
}

fn part(at: &Position, start: usize, end: usize) -> TextRange {
    TextRange {
        start: at.with_offset(start),
        end: at.with_offset(end),
    }
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}\u{2026}", text[..end].trim_end()),
        None => text.to_owned(),
    }
}
