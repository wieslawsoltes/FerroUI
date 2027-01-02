//! Typing, deleting and dividing paragraphs.

use super::paragraph::{is_pair, units};
use super::selection::whole_rows;
use super::{Action, Editor, Selection};
use crate::chars;
use crate::content::*;
use crate::props::*;
use crate::{Path, Position, StyleKind, TextRange};
use smallvec::SmallVec;
use std::sync::Arc;

/// What deleting left: the place where the text was, and where it ended. They differ when the
/// text is only marked as deleted.
#[derive(Clone, Debug)]
pub(crate) struct Gap {
    pub start: Position,
    pub end: Position,
}

impl Editor {
    // ----- Format and elements of new text -----

    /// The properties text gets that is typed at the caret.
    pub fn typing_props(&self) -> Arc<RunProps> {
        match &self.typing {
            Some(props) => props.clone(),
            None => self.props_at(&self.selection.range().start),
        }
    }

    /// The properties text gets that is put at a place: those of the text before it, at the start
    /// of a paragraph those of the text behind, and in an empty one those of its mark.
    pub(crate) fn props_at(&self, position: &Position) -> Arc<RunProps> {
        let Some(paragraph) = self.paragraph_at(position) else {
            return Arc::default();
        };
        let offset = position.offset as usize;
        let wrap = wrap_between(paragraph, offset);
        let in_link = Wrap::hyperlink(wrap.as_ref()).is_some();
        // The looks of notes, comments and links belong to them only.
        let fits = |run: &&Run| {
            let object = match run.content.object() {
                Some(object) => !matches!(
                    &**object,
                    Object::Note { .. }
                        | Object::NoteNumber { .. }
                        | Object::Comment { .. }
                        | Object::CommentNumber
                ),
                None => true,
            };
            object && (in_link || Wrap::hyperlink(run.wrap.as_ref()).is_none())
        };
        let before = paragraph
            .spans()
            .rev()
            .filter(|(start, _)| *start < offset)
            .map(|(_, run)| run)
            .find(fits);
        let behind = || {
            (offset == 0)
                .then(|| paragraph.runs.iter().find(fits))
                .flatten()
        };
        let props = match before.or_else(behind) {
            Some(run) => &run.props,
            None => &paragraph.mark,
        };
        if props.change.is_some() {
            let mut plain = (**props).clone();
            plain.change = None;
            return Arc::new(plain);
        }
        props.clone()
    }

    /// The elements around text that is put at a place, with the one of a tracked insertion.
    pub(crate) fn wrap_at(&self, position: &Position) -> Option<Arc<Wrap>> {
        let wrap = self
            .paragraph_at(position)
            .and_then(|paragraph| wrap_between(paragraph, position.offset as usize));
        let wrap = if self.is_behind(position) {
            let inner = Wrap::control(wrap.as_ref()).map(|(control, _)| control.parent.clone());
            inner.unwrap_or(wrap)
        } else {
            wrap
        };
        self.inserted(wrap)
    }

    /// The elements with the one of a tracked insertion, when changes are tracked.
    pub(crate) fn inserted(&self, wrap: Option<Arc<Wrap>>) -> Option<Arc<Wrap>> {
        if !self.tracks_changes() {
            return without_revisions(wrap);
        }
        let author = self.now();
        let is_mine = {
            let mut revisions = Wrap::revisions(wrap.as_ref());
            revisions.next().is_some_and(|revision| {
                revision.kind == RevisionKind::Inserted && same_time(&revision.author, &author)
            }) && revisions.next().is_none()
        };
        if is_mine {
            return wrap;
        }
        let kind = WrapKind::Revision(Revision {
            kind: RevisionKind::Inserted,
            author,
        });
        Some(Wrap::new(without_revisions(wrap), kind))
    }

    /// The revision that the mark of a new paragraph has.
    fn inserted_mark(&self) -> SmallVec<[Arc<Revision>; 1]> {
        if !self.tracks_changes() {
            return SmallVec::new();
        }
        let revision = Revision {
            kind: RevisionKind::Inserted,
            author: self.now(),
        };
        SmallVec::from_iter([Arc::new(revision)])
    }

    // ----- Inserting -----

    /// Types text at the caret, in the place of the selected text. A line feed starts a new
    /// paragraph, and a tab is one.
    pub fn insert_text(&mut self, text: &str) -> bool {
        if text.is_empty() || !self.can_edit_selection() {
            return false;
        }
        let text = match self.form_room() {
            Some(room) => {
                &text[..text
                    .char_indices()
                    .nth(room)
                    .map_or(text.len(), |(at, _)| at)]
            }
            None => text,
        };
        if text.is_empty() {
            return false;
        }
        if let Some(at) = self.selected_shape() {
            // What is typed while a shape is selected is the text of it.
            return self.change(Action::Typing, |editor| {
                if !editor.open_shape_text(&at) {
                    return false;
                }
                let end = editor.document.end_of(editor.selection.focus.story);
                editor.selection = Selection::at(end);
                editor.insert_text(text)
            });
        }
        let mut typing = self.typing_props();
        let caret = self.selection.is_caret();
        let mut units_typed = units(text);
        let word = self.starts_word(text) || !caret;
        let (first, second) = (units_typed.next(), units_typed.next());
        let single = first.is_some() && second.is_none();
        drop(units_typed);
        self.change(Action::Typing, |editor| {
            let left = editor.leave_placeholder();
            let held = left.is_some().then(|| editor.selection.focus.clone());
            if let Some(props) = left {
                typing = props;
            } else if !caret {
                editor.delete_selected();
            }
            let mut position = editor.selection.focus.clone();
            for (index, line) in text.split('\n').enumerate() {
                if index > 0 {
                    position = editor.split_paragraph(&position, &typing);
                }
                let line = line.trim_end_matches('\r');
                let count = units(line).count();
                if editor.overtype && caret && count > 0 {
                    editor.overtype_at(&position, count);
                }
                position = editor.put_text(&position, line, &typing);
            }
            editor.selection = Selection::at(position);
            if let Some(held) = held {
                editor.end_placeholder(&held);
            }
            if single && !text.contains('\n') {
                if let Some(record) = &mut editor.open {
                    record.join(1, word);
                }
            }
        });
        self.typing = None;
        true
    }

    /// Whether typed text begins a word: a letter behind something that is none.
    fn starts_word(&self, text: &str) -> bool {
        let position = &self.selection.focus;
        let before = (position.offset as usize)
            .checked_sub(1)
            .and_then(|at| self.paragraph_at(position)?.text.get(at).copied());
        let blank = before.is_none_or(|unit| unit <= 0x20);
        blank && !text.starts_with(char::is_whitespace)
    }

    /// Takes away the characters that typed text stands for.
    fn overtype_at(&mut self, position: &Position, count: usize) {
        let Some(paragraph) = self.paragraph_at(position) else {
            return;
        };
        let start = position.offset as usize;
        let mut end = start;
        for _ in 0..count {
            let special = paragraph
                .run_of(end)
                .is_none_or(|run| !matches!(run.content, Content::Text));
            if end >= paragraph.len() || special || chars::is_break(paragraph.text[end]) {
                break;
            }
            end = paragraph.after(end);
        }
        if end > start {
            self.erase(&TextRange {
                start: position.clone(),
                end: position.with_offset(end),
            });
        }
    }

    /// Puts text without line feeds into a paragraph and returns the place behind it.
    pub(crate) fn put_text(
        &mut self,
        position: &Position,
        text: &str,
        props: &Arc<RunProps>,
    ) -> Position {
        let text: Vec<u16> = units(text).collect();
        if text.is_empty() {
            return position.clone();
        }
        let wrap = self.wrap_at(position);
        let mut piece = Paragraph {
            text,
            ..Paragraph::default()
        };
        piece.push_run(piece.len(), props, Content::Text, wrap);
        self.put_piece(position, &piece)
    }

    /// Puts an object into a paragraph and returns the place behind it.
    pub(crate) fn put_object(
        &mut self,
        position: &Position,
        object: Object,
        props: &Arc<RunProps>,
    ) -> Position {
        let wrap = self.wrap_at(position);
        let mut piece = Paragraph::default();
        piece.push_object(object, props, wrap);
        self.put_piece(position, &piece)
    }

    /// Puts the text of a paragraph into another one and returns the place behind it.
    pub(crate) fn put_piece(&mut self, position: &Position, piece: &Paragraph) -> Position {
        let offset = position.offset as usize;
        self.update_paragraph(position.story, &position.path, |paragraph| {
            paragraph.insert(offset, piece);
        });
        position.with_offset(offset + piece.len())
    }

    // ----- Paragraphs -----

    /// Divides a paragraph and returns the start of the second part. The mark of the first part
    /// is the new one.
    pub(crate) fn split_paragraph(
        &mut self,
        position: &Position,
        mark: &Arc<RunProps>,
    ) -> Position {
        let offset = position.offset as usize;
        let revisions = self.inserted_mark();
        let mark = mark.clone();
        let parts = self.paragraph_at(position).map(|paragraph| {
            let mut first = paragraph.clone();
            let second = first.split_off(offset);
            first.mark = mark;
            first.mark_revisions = revisions;
            (first, second)
        });
        let Some((first, second)) = parts else {
            return position.clone();
        };
        let blocks = [first, second].map(|part| Arc::new(Block::Paragraph(part)));
        self.replace_blocks(position.story, &position.path, 1, blocks.into());
        let path = position.path.with_index(position.path.index() + 1);
        Position::new(position.story, path, 0)
    }

    /// Starts a new paragraph at the caret, as the Enter key does.
    pub fn new_paragraph(&mut self) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        let typing = self.typing_props();
        self.change(Action::NewParagraph, |editor| {
            if !editor.selection.is_caret() {
                editor.delete_selected();
            }
            let position = editor.selection.focus.clone();
            let Some(paragraph) = editor.paragraph_at(&position) else {
                return;
            };
            let (at_start, at_end) = (position.offset == 0, position.offset as usize);
            let (is_empty, at_end) = (paragraph.is_empty(), at_end == paragraph.len());
            if is_empty && editor.leave_list(&position) {
                return;
            }
            let next = at_end.then(|| editor.next_style(&position)).flatten();
            let second = editor.split_paragraph(&position, &typing);
            let drop_frame =
                |props: &mut ParagraphProps| {
                    if props.frame.as_ref().is_some_and(|frame| {
                        frame.drop_cap.is_some_and(|drop| drop != DropCap::None)
                    }) {
                        props.frame = None;
                    }
                };
            if at_start && !is_empty {
                // The text moves down as it is, and an empty paragraph is before it.
                editor.update_paragraph(position.story, &position.path, |paragraph| {
                    drop_frame(Arc::make_mut(&mut paragraph.props));
                });
            } else {
                editor.update_paragraph(second.story, &second.path, |paragraph| match next {
                    Some(style) => {
                        paragraph.props = Arc::new(ParagraphProps {
                            style,
                            ..ParagraphProps::default()
                        });
                        if paragraph.is_empty() {
                            paragraph.mark = Arc::default();
                        }
                    }
                    None => {
                        let props = Arc::make_mut(&mut paragraph.props);
                        props.page_break_before = None;
                        props.change = None;
                        drop_frame(props);
                        if paragraph.is_empty() {
                            paragraph.mark = typing.clone();
                        }
                    }
                });
            }
            editor.selection = Selection::at(second);
        });
        true
    }

    /// The style of the paragraph after one, where its style names another one.
    fn next_style(&self, position: &Position) -> Option<Option<crate::Str>> {
        let styles = &self.document.styles;
        let paragraph = self.paragraph_at(position)?;
        let own = paragraph.props.style.as_deref();
        let style = match own {
            Some(id) => styles.get(id),
            None => styles.default_style(StyleKind::Paragraph),
        }?;
        let next = styles.get(style.next.as_deref()?)?;
        if next.id == style.id {
            return None;
        }
        Some((!next.default).then(|| next.id.clone()))
    }

    /// Puts a line, page or column break at the caret.
    pub fn insert_break(&mut self, unit: u16) -> bool {
        debug_assert!(chars::is_break(unit));
        if !self.can_edit_selection() {
            return false;
        }
        let typing = self.typing_props();
        self.change(Action::Break, |editor| {
            editor.delete_selected();
            let mut position = editor.selection.focus.clone();
            let in_table = position.path.table().is_some();
            if unit == chars::PAGE_BREAK && in_table {
                return;
            }
            let wrap = editor.wrap_at(&position);
            let mut piece = Paragraph {
                text: vec![unit],
                ..Paragraph::default()
            };
            piece.push_run(1, &typing, Content::Text, wrap);
            position = editor.put_piece(&position, &piece);
            if unit == chars::PAGE_BREAK {
                // The text behind it is a paragraph of its own, as the file format has it.
                position = editor.split_paragraph(&position, &typing);
            }
            editor.selection = Selection::at(position);
        });
        true
    }

    // ----- Deleting -----

    /// Deletes the selected text, or the character before the caret. `to` is the place before it
    /// when the caller knows it from the layout.
    pub fn delete_backward(&mut self, to: Option<Position>) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        if !self.selection.is_caret() {
            return self.delete_cells_or_text(true);
        }
        let position = self.selection.focus.clone();
        if position.offset == 0 && self.loosen(&position) {
            return true;
        }
        let Some(range) = self.before_caret(&position, to) else {
            return false;
        };
        self.delete_step(Action::Backspace, range, true)
    }

    /// Deletes the selected text, or the character behind the caret. `to` is the place behind it.
    pub fn delete_forward(&mut self, to: Option<Position>) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        if !self.selection.is_caret() {
            return self.delete_cells_or_text(false);
        }
        let position = self.selection.focus.clone();
        let Some(range) = self.behind_caret(&position, to) else {
            return false;
        };
        self.delete_step(Action::Delete, range, false)
    }

    /// Deletes text up to a place, such as the start of a word.
    pub fn delete_to(&mut self, position: Position) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        if !self.selection.is_caret() {
            return self.delete_cells_or_text(false);
        }
        let caret = self.selection.focus.clone();
        let back = position < caret;
        if position.story != caret.story {
            return false;
        }
        let action = if back {
            Action::Backspace
        } else {
            Action::Delete
        };
        self.delete_step(action, TextRange::new(caret, position), back)
    }

    fn delete_step(&mut self, action: Action, range: TextRange, back: bool) -> bool {
        if !self.can_edit(&range) {
            return false;
        }
        let single =
            range.start.path == range.end.path && range.end.offset - range.start.offset <= 2;
        self.change(action, |editor| {
            if editor.empty_control(&range) {
                return;
            }
            let gap = editor.erase(&range);
            editor.selection = Selection::at(if back { gap.start } else { gap.end });
            if single {
                if let Some(record) = &mut editor.open {
                    record.join(1, false);
                }
            }
        });
        true
    }

    /// The character before the caret. A field or a note is taken whole.
    fn before_caret(&self, position: &Position, to: Option<Position>) -> Option<TextRange> {
        let content = self.document.story(position.story)?;
        let paragraph = content.paragraph(&position.path)?;
        if let Some(to) = to.filter(|to| to < position) {
            return Some(TextRange::new(to, position.clone()));
        }
        let offset = position.offset as usize;
        if offset > 0 {
            return Some(TextRange {
                start: position.with_offset(paragraph.before(offset)),
                end: position.clone(),
            });
        }
        // The mark of the paragraph before, but not out of a cell or into a table.
        let index = position.path.index().checked_sub(1)?;
        let path = position.path.with_index(index);
        let length = content.paragraph(&path)?.len();
        Some(TextRange {
            start: Position::new(position.story, path, length),
            end: position.clone(),
        })
    }

    fn behind_caret(&self, position: &Position, to: Option<Position>) -> Option<TextRange> {
        let content = self.document.story(position.story)?;
        let paragraph = content.paragraph(&position.path)?;
        if let Some(to) = to.filter(|to| to > position) {
            return Some(TextRange::new(position.clone(), to));
        }
        let offset = position.offset as usize;
        if offset < paragraph.len() {
            return Some(TextRange {
                start: position.clone(),
                end: position.with_offset(paragraph.after(offset)),
            });
        }
        let path = position.path.with_index(position.path.index() + 1);
        content.paragraph(&path)?;
        Some(TextRange {
            start: position.clone(),
            end: Position::new(position.story, path, 0),
        })
    }

    /// Deletes what is selected. With the key that deletes backwards whole rows go too; the other
    /// one empties the cells.
    fn delete_cells_or_text(&mut self, rows: bool) -> bool {
        if self.selected_members().is_some() {
            return self.delete_members();
        }
        if rows {
            if let Some(cells) = self.selection.cell_range(&self.document) {
                let whole = self
                    .story()
                    .table(&cells.table)
                    .is_some_and(|table| cells.is_whole_rows(table));
                if whole {
                    return self.delete_rows();
                }
            }
        }
        self.change(Action::Delete, |editor| {
            if editor.empty_control(&editor.selection.range()) {
                return;
            }
            let gap = editor.erase_selected();
            if let Some(gap) = gap {
                editor.selection = Selection::at(if rows { gap.start } else { gap.end });
            }
        });
        true
    }

    /// Deletes the selected text as a part of a change and sets the caret behind it, where new
    /// text goes.
    pub(crate) fn delete_selected(&mut self) {
        if self.selected_members().is_some() {
            // What is selected in a group does not stand in the text, so the group stays.
            let end = self.selection.range().end;
            self.selection = Selection::at(end);
            return;
        }
        if let Some(gap) = self.erase_selected() {
            self.selection = Selection::at(gap.end);
        }
    }

    fn erase_selected(&mut self) -> Option<Gap> {
        if self.selection.is_caret() {
            return None;
        }
        let ranges = self.selection.ranges(&self.document);
        let mut gap = None;
        for range in ranges.iter().rev() {
            gap = Some(self.erase(range));
        }
        gap
    }

    /// Deletes text, or marks it as deleted when changes are tracked.
    pub(crate) fn erase(&mut self, range: &TextRange) -> Gap {
        let range = self.whole(range);
        if range.is_empty() {
            return Gap {
                start: range.start.clone(),
                end: range.start,
            };
        }
        if self.tracks_changes() {
            self.mark_deleted(&range)
        } else {
            let start = self.cut(&range);
            Gap {
                end: start.clone(),
                start,
            }
        }
    }

    /// A range with whole rows and whole fields.
    pub(crate) fn whole(&self, range: &TextRange) -> TextRange {
        let range = whole_rows(&self.document, range);
        let Some(content) = self.document.story(range.start.story) else {
            return range;
        };
        content.with_whole_fields(&range)
    }

    /// Takes text away and returns the place where it was.
    pub(crate) fn cut(&mut self, range: &TextRange) -> Position {
        let (start, end) = (&range.start, &range.end);
        let story = start.story;
        if range.is_empty() {
            return start.clone();
        }
        if start.path == end.path {
            let span = super::span(start.offset, end.offset);
            self.update_paragraph(story, &start.path, |paragraph| {
                let mut points = Vec::new();
                paragraph.take_points(&span, &mut points);
                paragraph.remove(span.clone());
                let gone = put_single_points(paragraph, span.start, points);
                remove_comment_marks(paragraph, span.start, &gone);
            });
            return start.clone();
        }
        if start.path.common_table(&end.path).is_some() {
            // Cells keep their places; only what is in them goes.
            let Some(content) = self.document.story(story).cloned() else {
                return start.clone();
            };
            let paragraphs: Vec<Path> = content
                .paragraphs(&start.path, &end.path)
                .map(|(path, _)| path)
                .collect();
            let mut groups: Vec<(Path, Path)> = Vec::new();
            for path in paragraphs {
                match groups.last_mut() {
                    Some((_, last)) if last.is_beside(&path) => *last = path,
                    _ => groups.push((path.clone(), path)),
                }
            }
            for (first, last) in groups.iter().rev() {
                let from = if *first == start.path {
                    start.offset as usize
                } else {
                    0
                };
                let to = if *last == end.path {
                    end.offset as usize
                } else {
                    content.paragraph(last).map_or(0, Paragraph::len)
                };
                self.cut(&TextRange {
                    start: Position::new(story, first.clone(), from),
                    end: Position::new(story, last.clone(), to),
                });
            }
            return start.clone();
        }
        self.cut_blocks(range)
    }

    /// Takes away text over several blocks of one story or cell. Tables at the ends lose whole
    /// rows.
    fn cut_blocks(&mut self, range: &TextRange) -> Position {
        let (start, end) = (&range.start, &range.end);
        let story = start.story;
        let depth = (0..=start.path.steps.len())
            .find(|depth| {
                let (one, two) = (start.path.at_depth(*depth), end.path.at_depth(*depth));
                one != two && one.is_beside(&two)
            })
            .unwrap_or(0);
        let (first, last) = (start.path.at_depth(depth), end.path.at_depth(depth));
        let Some(blocks) = self
            .document
            .story(story)
            .and_then(|content| content.blocks_beside(&first))
        else {
            return start.clone();
        };
        let (from, to) = (first.index(), last.index());
        let is_end = to + 1 == blocks.len();
        let mut points = Vec::new();
        let collect = |block: &Block, points: &mut Vec<PointKind>| {
            let mut visit = |paragraph: &Paragraph| {
                points.extend(paragraph.points.iter().map(|point| point.kind.clone()));
            };
            match block {
                Block::Paragraph(paragraph) => visit(paragraph),
                Block::Table(table) => {
                    for cell in table.rows.iter().flat_map(|row| &row.cells) {
                        visit_paragraphs(&cell.blocks, &mut visit);
                    }
                }
                Block::Other(_) => {}
            }
        };
        let rows = |table: &Table, rows: std::ops::Range<usize>| {
            (!rows.is_empty()).then(|| {
                let mut table = table.clone();
                table.rows = table.rows[rows].to_vec();
                Arc::new(Block::Table(table))
            })
        };
        let (mut above, mut head) = (None, None);
        match &*blocks[from] {
            Block::Table(table) => {
                let row = start.path.steps.get(depth).map_or(0, |step| step.row);
                above = rows(table, 0..row as usize);
            }
            Block::Paragraph(paragraph) => {
                let mut part = paragraph.clone();
                let offset = (start.offset as usize).min(part.len());
                let cut = offset..part.len();
                part.take_points(&cut, &mut points);
                part.remove(cut);
                head = Some(part);
            }
            Block::Other(_) => {}
        }
        for block in &blocks[from + 1..to] {
            collect(block, &mut points);
        }
        let (mut below, mut tail) = (None, None);
        match &*blocks[to] {
            Block::Table(table) => {
                let row = end.path.steps.get(depth).map_or(0, |step| step.row);
                below = rows(table, row as usize + 1..table.rows.len());
            }
            Block::Paragraph(paragraph) => {
                let mut part = paragraph.clone();
                let cut = 0..(end.offset as usize).min(part.len());
                part.take_points(&cut, &mut points);
                // Starts at the very place belong to the text that stays.
                part.remove(cut);
                tail = Some(part);
            }
            Block::Other(_) => {}
        }
        let mut with: Vec<Arc<Block>> = Vec::new();
        with.extend(above);
        let place = with.len();
        let mut offset = 0;
        let middle = match (head, tail) {
            (Some(head), Some(mut tail)) => {
                if head.is_empty() && !(tail.is_empty() && end.offset > 0) {
                    tail.wrap = tail.wrap.or(head.wrap);
                    let count = head.points.len();
                    tail.points.splice(0..0, head.points);
                    debug_assert!(count <= tail.points.len());
                    Some(tail)
                } else {
                    let mut joined = head;
                    offset = joined.len();
                    joined.mark = tail.mark.clone();
                    joined.mark_revisions = std::mem::take(&mut tail.mark_revisions);
                    joined.section = tail.section.take();
                    joined.append(tail);
                    Some(joined)
                }
            }
            (Some(head), None) => (!head.is_empty() || below.is_none() && is_end).then(|| {
                offset = head.len();
                head
            }),
            (None, tail) => tail,
        };
        let has_place = middle.is_some();
        if let Some(mut paragraph) = middle {
            let gone = put_single_points(&mut paragraph, offset, points);
            remove_comment_marks(&mut paragraph, offset, &gone);
            with.push(Arc::new(Block::Paragraph(paragraph)));
        }
        with.extend(below);
        // The text of a story and of a cell ends with a paragraph.
        if is_end && !matches!(with.last().map(|block| &**block), Some(Block::Paragraph(_))) {
            with.push(Arc::new(Block::Paragraph(Paragraph::default())));
        }
        let sections: Vec<Arc<SectionProps>> = blocks[from..to]
            .iter()
            .filter_map(|block| block.paragraph()?.section.clone())
            .collect();
        self.replace_blocks(story, &first, to - from + 1, with);
        if !sections.is_empty() && story == StoryId::BODY && depth == 0 {
            self.keep_headers(from + place, &sections);
        }
        let path = first.with_index(from + place);
        let Some(content) = self.document.story(story) else {
            return start.clone();
        };
        if has_place {
            return Position::new(story, path, offset);
        }
        let path = content
            .first_in(&path)
            .unwrap_or_else(|| content.nearest(&path));
        Position::new(story, path, 0)
    }

    /// Marks text as deleted. What the same author inserted goes at once.
    fn mark_deleted(&mut self, range: &TextRange) -> Gap {
        let story = range.start.story;
        let author = self.now();
        let Some(content) = self.document.story(story).cloned() else {
            return Gap {
                start: range.start.clone(),
                end: range.end.clone(),
            };
        };
        let (mut start, mut end) = (range.start.clone(), range.end.clone());
        let paragraphs: Vec<(Path, usize, usize, bool)> = content
            .paragraphs(&start.path, &end.path)
            .filter_map(|(path, paragraph)| {
                let (from, to, mark) = range.in_paragraph(&path, paragraph.len())?;
                Some((path, from, to, mark))
            })
            .collect();
        let common = start.path.common_table(&end.path).is_some();
        for (path, from, to, mark) in paragraphs.into_iter().rev() {
            let mut joins = false;
            if mark && !common {
                let beside = path.with_index(path.index() + 1);
                let next_is_paragraph = content.paragraph(&beside).is_some();
                let own = content.paragraph(&path).is_some_and(|paragraph| {
                    paragraph.mark_revisions.iter().any(|revision| {
                        revision.kind == RevisionKind::Inserted
                            && revision.author.name == author.name
                    })
                });
                joins = own && next_is_paragraph;
                if !joins && next_is_paragraph {
                    let revision = Arc::new(Revision {
                        kind: RevisionKind::Deleted,
                        author: author.clone(),
                    });
                    self.update_paragraph(story, &path, |paragraph| {
                        if !paragraph
                            .mark_revisions
                            .iter()
                            .any(|other| other.kind.removes())
                        {
                            paragraph.mark_revisions.push(revision);
                        }
                    });
                }
            }
            if joins {
                let length = content.paragraph(&path).map_or(0, Paragraph::len);
                let next = path.with_index(path.index() + 1);
                let at = self.cut(&TextRange {
                    start: Position::new(story, path.clone(), length),
                    end: Position::new(story, next.clone(), 0),
                });
                if end.path == next {
                    end = Position::new(story, at.path, (at.offset + end.offset) as usize);
                } else if end.path.is_beside(&next) && end.path > next {
                    end.path = end.path.with_index(end.path.index() - 1);
                }
            }
            let removed = self.mark_runs(story, &path, from..to, &author);
            if path == end.path {
                // Text behind the range in the same paragraph stays behind it.
                end.offset -= removed as u32;
            }
        }
        // Rows that are in the range as a whole are deleted as rows.
        if !common {
            self.mark_rows(range, &author);
        }
        start = self
            .document
            .story(story)
            .map_or(start.clone(), |content| content.valid(&start));
        end = self
            .document
            .story(story)
            .map_or(end.clone(), |content| content.valid(&end));
        Gap { start, end }
    }

    /// Marks runs as deleted and returns the length of the text that really went.
    fn mark_runs(
        &mut self,
        story: StoryId,
        path: &Path,
        range: std::ops::Range<usize>,
        author: &Author,
    ) -> usize {
        if range.is_empty() {
            return 0;
        }
        self.update_paragraph(story, path, |paragraph| {
            let first = paragraph.divide_run(range.start);
            let last = paragraph.divide_run(range.end);
            let mut offset = range.start;
            let mut gone: Vec<std::ops::Range<usize>> = Vec::new();
            let mut known: Vec<[Option<Arc<Wrap>>; 2]> = Vec::new();
            for run in &mut paragraph.runs[first..last] {
                let span = offset..offset + run.length as usize;
                offset = span.end;
                let (mut own, mut deleted) = (false, false);
                for revision in Wrap::revisions(run.wrap.as_ref()) {
                    deleted |= revision.kind.removes();
                    own |= !revision.kind.removes() && revision.author.name == author.name;
                }
                if own {
                    gone.push(span);
                } else if !deleted {
                    let found = known.iter().find(|[old, _]| same_wrap(old, &run.wrap));
                    let wrap = match found {
                        Some([_, new]) => new.clone(),
                        None => {
                            let kind = WrapKind::Revision(Revision {
                                kind: RevisionKind::Deleted,
                                author: author.clone(),
                            });
                            let new = Some(Wrap::new(run.wrap.clone(), kind));
                            known.push([run.wrap.clone(), new.clone()]);
                            new
                        }
                    };
                    run.wrap = wrap;
                }
            }
            let mut removed = 0;
            for span in gone.into_iter().rev() {
                removed += span.len();
                let mut points = Vec::new();
                paragraph.take_points(&span, &mut points);
                let start = span.start;
                paragraph.remove(span);
                put_single_points(paragraph, start, points);
            }
            paragraph.normalize();
            removed
        })
        .unwrap_or(0)
    }

    /// Marks the rows of the tables in a range as deleted.
    fn mark_rows(&mut self, range: &TextRange, author: &Author) {
        let story = range.start.story;
        let Some(content) = self.document.story(story).cloned() else {
            return;
        };
        let (first, last) = (&range.start.path, &range.end.path);
        let depth = (0..=first.steps.len())
            .find(|depth| {
                let (one, two) = (first.at_depth(*depth), last.at_depth(*depth));
                one != two && one.is_beside(&two)
            })
            .unwrap_or(0);
        let (from, to) = (first.at_depth(depth), last.at_depth(depth));
        if !from.is_beside(&to) || from == to {
            return;
        }
        for index in from.index()..=to.index() {
            let path = from.with_index(index);
            let Some(table) = content.table(&path) else {
                continue;
            };
            let start = if path == from {
                first.steps.get(depth).map_or(0, |step| step.row as usize)
            } else {
                0
            };
            let end = if path == to {
                last.steps.get(depth).map_or(0, |step| step.row as usize) + 1
            } else {
                table.rows.len()
            };
            self.update_table(story, &path, |table| {
                for row in &mut table.rows[start..end] {
                    let row = Arc::make_mut(row);
                    if row.props.deleted.is_none() {
                        Arc::make_mut(&mut row.props).deleted = Some(author.clone());
                    }
                }
            });
        }
    }
}

/// Puts the points back whose partner is elsewhere, and returns the comments that went with
/// their text.
fn put_single_points(paragraph: &mut Paragraph, offset: usize, points: Vec<PointKind>) -> Vec<u32> {
    let mut gone = Vec::new();
    let pairs: Vec<bool> = points
        .iter()
        .map(|point| {
            points
                .iter()
                .any(|other| is_pair(point, other) || is_pair(other, point))
        })
        .collect();
    let mut singles: Vec<PointKind> = Vec::new();
    for (point, pair) in points.into_iter().zip(pairs) {
        match point {
            PointKind::CommentEnd { id } if pair => gone.push(id),
            PointKind::Other(_) => {}
            _ if pair => {}
            point => singles.push(point),
        }
    }
    // Ends of ranges before the place come before the starts of those behind it.
    singles.sort_by_key(PointKind::is_start);
    for point in singles {
        paragraph.add_point(offset, point);
    }
    gone
}

/// Takes away the marks of comments whose text is gone. They stand right behind it.
fn remove_comment_marks(paragraph: &mut Paragraph, offset: usize, comments: &[u32]) {
    while let Some(Object::Comment { id }) = paragraph.object_at(offset).map(|object| &**object) {
        if !comments.contains(id) {
            break;
        }
        paragraph.remove(offset..offset + 1);
    }
}

/// Whether two revisions count as one: by the same author in the same minute.
fn same_time(one: &Author, other: &Author) -> bool {
    let minute = |author: &Author| {
        author
            .date
            .as_ref()
            .map(|date| date.chars().take(16).collect::<String>())
    };
    one.name == other.name && minute(one) == minute(other)
}

/// The elements around the place between two runs: those that hold both, and a content control
/// that ends there. A citation is whole, and nothing is typed at its end.
pub(crate) fn wrap_between(paragraph: &Paragraph, offset: usize) -> Option<Arc<Wrap>> {
    let left = offset
        .checked_sub(1)
        .and_then(|at| paragraph.run_of(at))
        .and_then(|run| run.wrap.clone());
    let right = paragraph.run_of(offset).and_then(|run| run.wrap.clone());
    if offset > 0 && same_wrap(&left, &right) {
        return left;
    }
    let common = Wrap::chain(left.as_ref())
        .find(|wrap| {
            offset > 0 && Wrap::chain(right.as_ref()).any(|other| Arc::ptr_eq(wrap, other))
        })
        .cloned();
    let control = Wrap::chain(left.as_ref())
        .take_while(|wrap| {
            !common
                .as_ref()
                .is_some_and(|common| Arc::ptr_eq(common, wrap))
        })
        .find(|wrap| match &wrap.kind {
            WrapKind::Control(control) => !matches!(control.kind, ControlKind::Citation),
            _ => false,
        })
        .cloned();
    control.or(common)
}

/// The elements without those that `drops` names. They are made anew where something is taken out.
pub(crate) fn wrap_without(
    wrap: Option<Arc<Wrap>>,
    drops: &dyn Fn(&WrapKind) -> bool,
) -> Option<Arc<Wrap>> {
    if !Wrap::chain(wrap.as_ref()).any(|wrap| drops(&wrap.kind)) {
        return wrap;
    }
    let mut kept: Option<Arc<Wrap>> = None;
    let mut same = true;
    for wrap in Wrap::outside_in(wrap.as_ref()) {
        if drops(&wrap.kind) {
            same = false;
        } else if same {
            kept = Some(wrap.clone());
        } else {
            kept = Some(Wrap::new(kept.take(), wrap.kind.clone()));
        }
    }
    kept
}

pub(crate) fn without_revisions(wrap: Option<Arc<Wrap>>) -> Option<Arc<Wrap>> {
    wrap_without(wrap, &|kind| matches!(kind, WrapKind::Revision(_)))
}
