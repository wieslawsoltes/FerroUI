//! What a document says beside its text, and what its author may not want to give away.

use super::{Action, ChangeFilter, Editor, Selection};
use crate::content::*;
use crate::resolve::Resolver;
use crate::{Document, Path, Position, ProtectionKind, TextRange};
use ferroui_openxml::properties::{CoreProperties, CustomProperties};
use std::sync::Arc;

/// The things that are looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Personal {
    Comments,
    /// The tracked changes with the names of those who made them.
    Changes,
    /// The author, the title and the other properties of the file.
    Properties,
    HeadersAndFooters,
    HiddenText,
    /// Pictures and shapes that are hidden.
    HiddenObjects,
    /// What was drawn with a pen.
    Ink,
    /// Data of other programs in the file (custom XML parts).
    CustomData,
}

impl Personal {
    pub const ALL: [Self; 8] = [
        Self::Comments,
        Self::Changes,
        Self::Properties,
        Self::HeadersAndFooters,
        Self::HiddenText,
        Self::HiddenObjects,
        Self::Ink,
        Self::CustomData,
    ];
}

/// The properties of the program's part that name somebody.
const NAMES: [&str; 3] = ["Manager", "Company", "HyperlinkBase"];

/// Hidden text of a story.
struct Hidden {
    range: TextRange,
    /// Nothing of the paragraph is seen.
    is_whole: bool,
}

/// The hidden text of a story in its order. The codes of fields that are written as hidden text,
/// such as the entries of an index, are not among it.
fn hidden_text(document: &Document, resolver: &Resolver, id: StoryId) -> Vec<Hidden> {
    let mut found: Vec<Hidden> = Vec::new();
    let Some(story) = document.story(id) else {
        return found;
    };
    for (path, paragraph) in story.paragraphs(&story.first(), &story.last()) {
        let format = resolver.paragraph_in(story, &path);
        let is_hidden = |props: &Arc<_>| resolver.run(props, &format).vanish == Some(true);
        let first = found.len();
        let mut is_seen = false;
        for (start, run) in paragraph.spans() {
            let is_text = matches!(run.content, Content::Text);
            if !is_text || !is_hidden(&run.props) {
                is_seen = true;
                continue;
            }
            let end = start + run.length as usize;
            match found[first..].last_mut() {
                Some(last) if last.range.end.offset as usize == start => {
                    last.range.end = last.range.end.with_offset(end);
                }
                _ => found.push(Hidden {
                    range: TextRange {
                        start: Position::new(id, path.clone(), start),
                        end: Position::new(id, path.clone(), end),
                    },
                    is_whole: false,
                }),
            }
        }
        let is_whole = !is_seen && paragraph.section.is_none() && is_hidden(&paragraph.mark);
        if let (true, Some(last)) = (is_whole, found[first..].last_mut()) {
            last.is_whole = true;
        }
    }
    found
}

impl Document {
    fn hidden_objects(&self) -> Vec<Position> {
        let stories = self.shown_stories().into_iter();
        let drawings = stories.flat_map(|story| self.drawings(story));
        let hidden = drawings
            .filter(|(_, object)| matches!(&**object, Object::Drawing(drawing) if drawing.hidden));
        hidden.map(|(at, _)| at).collect()
    }

    /// The headers and footers with something in them.
    fn filled_headers(&self) -> usize {
        let is_filled = |id: StoryId| {
            let text = self
                .story(id)
                .is_some_and(|story| !story.plain_text().trim().is_empty());
            text || !self.drawings(id).is_empty()
        };
        let sections = self.sections();
        let headers = sections
            .iter()
            .filter_map(|(_, props)| props.headers.as_ref());
        headers
            .flatten()
            .filter(|header| is_filled(header.story))
            .count()
    }

    /// The custom XML parts that are not a part of what Word itself does.
    fn is_custom(part: &crate::DataPart) -> bool {
        !matches!(
            &*part.element.local,
            "Sources" | "CoverPageProperties" | "properties"
        )
    }
}

impl Editor {
    /// How much there is of something.
    pub fn count_personal(&mut self, what: Personal) -> usize {
        let document = self.document.clone();
        let stories = || document.shown_stories().into_iter();
        match what {
            Personal::Comments => document.comments.len(),
            Personal::Changes => stories().map(|story| document.changes(story).len()).sum(),
            Personal::Properties => {
                let mut known = document.core.clone();
                // These say nothing about a person.
                (known.revision, known.created, known.modified) = (None, None, None);
                let is_known = known != CoreProperties::default()
                    || !document.custom.items.is_empty()
                    || NAMES.iter().any(|name| {
                        let value = document.extended.get(name);
                        value.is_some_and(|value| !value.is_empty())
                    });
                usize::from(is_known)
            }
            Personal::HeadersAndFooters => document.filled_headers(),
            Personal::HiddenText => {
                let resolver = self.resolver();
                stories()
                    .map(|story| hidden_text(&document, resolver, story).len())
                    .sum()
            }
            Personal::HiddenObjects => document.hidden_objects().len(),
            Personal::Ink => self.count_ink(),
            Personal::CustomData => {
                let parts = document.data_parts().iter();
                parts.filter(|part| Document::is_custom(part)).count()
            }
        }
    }

    /// Takes something out of the document. Nothing of it is tracked.
    pub fn remove_personal(&mut self, what: Personal) -> bool {
        if self.read_only
            || self.protection() != ProtectionKind::None
            || self.count_personal(what) == 0
        {
            return false;
        }
        self.change(Action::Other, |editor| {
            editor.untracked += 1;
            editor.take_personal(what);
            editor.untracked -= 1;
        });
        true
    }

    fn take_personal(&mut self, what: Personal) {
        match what {
            Personal::Comments => {
                self.delete_all_comments();
            }
            Personal::Changes => {
                self.settle_all(true, &ChangeFilter::default());
            }
            Personal::Properties => {
                let document = &mut self.document;
                document.core = CoreProperties {
                    revision: document.core.revision.take(),
                    created: document.core.created.take(),
                    modified: document.core.modified.take(),
                    ..CoreProperties::default()
                };
                for name in NAMES {
                    if document.extended.get(name).is_some() {
                        document.extended.set(name, "");
                    }
                }
                document.custom = CustomProperties::default();
            }
            Personal::HeadersAndFooters => {
                let count = self.document.sections().len();
                self.change_sections(0..count, &mut |props| props.headers = None);
                self.leave_story();
            }
            Personal::HiddenText => {
                let document = self.document.clone();
                for story in document.shown_stories() {
                    let hidden = hidden_text(&document, self.resolver(), story);
                    hidden.iter().rev().for_each(|part| self.take_hidden(part));
                }
                self.leave_story();
            }
            Personal::HiddenObjects => {
                for at in self.document.hidden_objects().iter().rev() {
                    let end = at.with_offset(at.offset as usize + 1);
                    self.cut(&TextRange {
                        start: at.clone(),
                        end,
                    });
                }
                self.leave_story();
            }
            Personal::Ink => {
                self.delete_ink();
            }
            Personal::CustomData => {
                let parts = Arc::make_mut(&mut self.document.data);
                parts.retain(|part| !Document::is_custom(part));
            }
        }
    }

    fn take_hidden(&mut self, hidden: &Hidden) {
        let (story, path) = (hidden.range.start.story, &hidden.range.start.path);
        // A paragraph stays at the end of each text and behind each table.
        let blocks = self
            .document
            .story(story)
            .and_then(|story| story.blocks_beside(path));
        let is_followed = blocks.is_some_and(|blocks| path.index() + 1 < blocks.len());
        if hidden.is_whole && is_followed {
            self.replace_blocks(story, path, 1, Vec::new());
        } else {
            self.cut(&hidden.range);
        }
    }

    /// Puts the selection where there is text for it.
    fn leave_story(&mut self) {
        let focus = &self.selection.focus;
        let is_shown = self.document.shown_stories().contains(&focus.story);
        let place = match (is_shown, self.document.story(focus.story)) {
            (true, Some(story)) => story.valid(focus),
            _ => Position::new(StoryId::BODY, Path::top(0), 0),
        };
        let first = self.document.body().first();
        let place = match self.document.paragraph(&place) {
            Some(_) => place,
            None => Position::new(StoryId::BODY, first, 0),
        };
        self.selection = Selection::at(place);
    }
}
