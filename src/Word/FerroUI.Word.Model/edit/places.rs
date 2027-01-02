//! The places of a document that a reader goes to one after the other.

use super::{Editor, Selection};
use crate::content::*;
use crate::{Document, Position};

/// What a place has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaceKind {
    Section,
    Heading,
    Comment,
    Footnote,
    Endnote,
    Field,
    Table,
    Graphic,
    Equation,
}

impl Document {
    /// The places of a kind in the body, in the order of the text. Headings need the styles, so
    /// [`Editor::places`] finds them.
    fn places(&self, kind: PlaceKind) -> Vec<Position> {
        let body = self.body();
        let mut places = Vec::new();
        match kind {
            PlaceKind::Section => {
                let mut first = 0;
                for (last, _) in self.sections() {
                    let start = body.nearest(&crate::Path::top(first));
                    places.push(Position::new(StoryId::BODY, start, 0));
                    first = last + 1;
                }
            }
            PlaceKind::Field => {
                let fields = body.fields(StoryId::BODY).into_iter();
                places.extend(fields.map(|field| field.begin));
            }
            PlaceKind::Comment => {
                let comments = self.commented(StoryId::BODY).into_iter();
                let first = comments.filter(|(id, _)| {
                    let comment = self.comment(*id);
                    comment.is_some_and(|comment| comment.parent.is_none())
                });
                places.extend(first.map(|(_, range)| range.start));
                places.sort();
            }
            PlaceKind::Table => {
                for (path, _) in body.paragraphs(&body.first(), &body.last()) {
                    let is_first = path
                        .table()
                        .is_some_and(|(_, row, cell)| (row, cell) == (0, 0) && path.index() == 0);
                    if is_first {
                        places.push(Position::new(StoryId::BODY, path, 0));
                    }
                }
            }
            _ => {
                let is_wanted = |object: &Object| match kind {
                    PlaceKind::Footnote => matches!(object, Object::Note { endnote: false, .. }),
                    PlaceKind::Endnote => matches!(object, Object::Note { endnote: true, .. }),
                    PlaceKind::Equation => matches!(object, Object::Equation(_)),
                    _ => matches!(object, Object::Drawing(_)),
                };
                for (path, paragraph) in body.paragraphs(&body.first(), &body.last()) {
                    for (start, run) in paragraph.spans() {
                        if run.content.object().is_some_and(|object| is_wanted(object)) {
                            places.push(Position::new(StoryId::BODY, path.clone(), start));
                        }
                    }
                }
            }
        }
        places
    }
}

impl Editor {
    /// The places of a kind in the body, in the order of the text.
    pub fn places(&mut self, kind: PlaceKind) -> Vec<Position> {
        match kind {
            PlaceKind::Heading => {
                let headings = self.headings().into_iter();
                headings.map(|heading| heading.range.start).collect()
            }
            kind => self.document.places(kind),
        }
    }

    /// Puts the caret at the next or the previous place of a kind.
    pub fn go_to_place(&mut self, kind: PlaceKind, forward: bool) -> bool {
        let places = self.places(kind);
        let focus = &self.selection.focus;
        let found = match forward {
            _ if focus.story != StoryId::BODY => places.first(),
            true => places.iter().find(|place| *place > focus),
            false => places.iter().rev().find(|place| *place < focus),
        };
        let Some(place) = found.cloned() else {
            return false;
        };
        self.select(Selection::at(place));
        true
    }

    /// Puts the caret at a place of a kind by its number, which begins with 0.
    pub fn go_to_numbered(&mut self, kind: PlaceKind, number: usize) -> bool {
        let Some(place) = self.places(kind).into_iter().nth(number) else {
            return false;
        };
        self.select(Selection::at(place));
        true
    }
}
