//! Where the caret goes with the keyboard.

use super::{WordCanvas, GAP};
use ferroui_base::Point;
use ferroui_word_layout::Reach;
use ferroui_word_model::edit::{Editor, Selection};
use ferroui_word_model::{Position, StoryId};

/// How far the caret moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Character,
    Word,
    /// To the start or the end of the line.
    LineEdge,
    Line,
    Paragraph,
    /// As much as is seen.
    Screen,
    /// To the top of the next page or the one before.
    Page,
    /// To the start or the end of the text.
    Story,
    /// To the first or the last cell of the row.
    RowEdge,
    /// To the first or the last cell of the column.
    ColumnEdge,
}

impl WordCanvas {
    /// Moves the caret, or with `extends` the end of the selection.
    pub fn move_caret(&self, motion: Motion, forward: bool, extends: bool) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let extends = extends || self.extends.get();
        let near = self.focus_page.get();
        // The next line can be on a page that is not made yet.
        session.layout(|layout, _| layout.ensure_page(near + 1));
        let selection = session.read(|editor| editor.selection().clone());
        let edge = || {
            let range = selection.range();
            if forward {
                range.end
            } else {
                range.start
            }
        };
        let is_range = !selection.is_caret();
        if !extends && is_range && motion == Motion::Character {
            self.select_to(edge(), false, false);
            return true;
        }
        if !extends && motion == Motion::Character && self.enter_beside(&selection.focus, forward) {
            return true;
        }
        let from = if !extends && is_range && motion == Motion::Line {
            edge()
        } else {
            selection.focus.clone()
        };
        let trailing = selection.trailing;
        let place = match motion {
            Motion::Line => self.beside_line(&from, trailing, !forward),
            Motion::Screen => self.beside_screen(&from, trailing, !forward),
            Motion::Page => {
                let page = if forward {
                    near + 1
                } else {
                    near.saturating_sub(1)
                };
                let reach = if self.is_in_edge() {
                    Reach::Edges
                } else {
                    Reach::Body
                };
                let hit = session.locate(|_, locator| locator.hit(page, (0.0, 0.0), reach));
                hit.map(|hit| (hit.position, false))
            }
            _ => session.locate(|editor, locator| match motion {
                Motion::Character if forward => locator.next(&from).map(|at| (at, false)),
                Motion::Character => locator.previous(&from).map(|at| (at, false)),
                Motion::Word if forward => locator.next_word(&from).map(|at| (at, false)),
                Motion::Word => locator.previous_word(&from).map(|at| (at, false)),
                Motion::LineEdge => {
                    let (start, end) = locator.line(&from, trailing)?;
                    Some(if forward { (end, true) } else { (start, false) })
                }
                Motion::Paragraph => beside_paragraph(editor, &from, forward).map(|at| (at, false)),
                Motion::RowEdge | Motion::ColumnEdge => {
                    edge_cell(editor, &from, motion == Motion::RowEdge, forward)
                        .map(|at| (at, false))
                }
                _ if forward => Some((editor.document().end_of(from.story), false)),
                _ => Some((editor.document().start_of(from.story), false)),
            }),
        };
        let column = self.column.get();
        let Some((position, trailing)) = place else {
            return false;
        };
        let position = self.shown_place(position, forward);
        self.select_to(position, trailing, extends);
        // Lines above and below keep the column, everything else begins another one.
        self.column
            .set(column.filter(|_| matches!(motion, Motion::Line | Motion::Screen)));
        true
    }

    /// Puts the caret at a place, or the end of the selection.
    pub(super) fn select_to(&self, position: Position, trailing: bool, extends: bool) {
        self.column.set(None);
        self.edit(|editor| {
            let old = editor.selection();
            let selection = if extends && old.anchor.story == position.story {
                Selection {
                    anchor: old.anchor.clone(),
                    focus: position,
                    trailing,
                    cells: old.cells,
                    others: old.others.clone(),
                    ..Selection::default()
                }
            } else {
                Selection {
                    trailing,
                    ..Selection::at(position)
                }
            };
            editor.select(selection);
            editor.select_placeholder();
        });
    }

    /// The place above or below, at the column the caret had when it began to move so.
    fn beside_line(&self, from: &Position, trailing: bool, up: bool) -> Option<(Position, bool)> {
        let near = self.focus_page.get();
        let column = self.column.get();
        let (hit, x) = self.session()?.locate(|_, locator| {
            let x = column.or_else(|| Some(locator.caret(from, trailing, near)?.along()))?;
            Some((locator.beside_line(from, trailing, x, up, near)?, x))
        })?;
        self.column.set(Some(x));
        Some((hit.position, hit.trailing))
    }

    fn beside_screen(&self, from: &Position, trailing: bool, up: bool) -> Option<(Position, bool)> {
        let session = self.session()?;
        let near = self.focus_page.get();
        let caret = session.locate(|_, locator| locator.caret(from, trailing, near))?;
        let bounds = caret.place.bounds();
        let is_turned = caret.place.turns() != 0;
        let column = self.column.get().filter(|_| !is_turned);
        let x = column.unwrap_or(bounds.x);
        let at = self.to_canvas(caret.page, Point::new(x, bounds.center().y));
        // A little of what was seen stays.
        let step = (self.viewport.get().height - bounds.height * self.zoom.get() * 2.0).max(40.0);
        let y = if up { at.y - step } else { at.y + step };
        let places = self.places.borrow().last().copied()?;
        let target = Point::new(at.x, y.clamp(GAP, places.bottom() - 1.0));
        let page = self.page_at(target)?;
        session.layout(|layout, _| layout.ensure_page(page));
        let point = self.to_page(page, target);
        let reach = if self.is_in_edge() {
            Reach::Edges
        } else {
            Reach::Body
        };
        let hit = session.locate(|_, locator| locator.hit(page, (x, point.y), reach))?;
        self.column.set((!is_turned).then_some(x));
        Some((hit.position, hit.trailing))
    }

    /// Selects everything in the text with the caret.
    pub fn select_all(&self) {
        self.edit(|editor| {
            let story = editor.selection().focus.story;
            let (start, end) = (
                editor.document().start_of(story),
                editor.document().end_of(story),
            );
            editor.select(Selection::new(start, end));
        });
    }

    /// Goes from a header or a footer back to the text.
    pub fn leave_edge(&self) -> bool {
        if !self.is_in_edge() {
            return false;
        }
        let page = self.focus_page.get();
        let Some(session) = self.session() else {
            return false;
        };
        let hit = session.locate(|_, locator| locator.hit(page, (0.0, 0.0), Reach::Body));
        self.edit(|editor| {
            let start = editor.document().start_of(StoryId::BODY);
            editor.set_caret(hit.map_or(start, |hit| hit.position));
        });
        true
    }
}

/// The start of the next paragraph, or the start of this one and then of the one before.
fn beside_paragraph(editor: &Editor, from: &Position, forward: bool) -> Option<Position> {
    let story = editor.document().story(from.story)?;
    if forward {
        return Some(match story.next(&from.path) {
            Some(path) => Position::new(from.story, path, 0),
            None => editor.document().end_of(from.story),
        });
    }
    if from.offset > 0 {
        return Some(from.with_offset(0));
    }
    Some(Position::new(from.story, story.previous(&from.path)?, 0))
}

/// The start of a cell at the edge of the table with the caret.
fn edge_cell(editor: &Editor, from: &Position, in_row: bool, last: bool) -> Option<Position> {
    let story = editor.document().story(from.story)?;
    let (path, row, cell) = from.path.table()?;
    let table = story.table(&path)?;
    let (row, cell) = match (in_row, last) {
        (true, false) => (row, 0),
        (true, true) => (row, table.rows[row].cells.len() - 1),
        (false, _) => {
            let row = if last { table.rows.len() - 1 } else { 0 };
            (row, cell.min(table.rows[row].cells.len() - 1))
        }
    };
    Some(Position::new(
        from.story,
        story.first_in(&path.inside(row, cell, 0))?,
        0,
    ))
}
