//! Commands for whole paragraphs and for what a place belongs to.

use super::{Action, Editor, Selection};
use crate::content::StoryId;
use crate::props::*;
use crate::{Path, Position, TextRange};

impl Editor {
    /// Takes the formatting off the selected paragraphs that their styles do not have.
    pub fn reset_paragraphs(&mut self) -> bool {
        self.change_paragraphs(Action::ParagraphFormat, &mut |props, _| {
            *props = ParagraphProps {
                style: props.style.take(),
                frame: props.frame.take(),
                right_to_left: props.right_to_left,
                change: props.change.take(),
                ..ParagraphProps::default()
            };
        })
    }

    /// Makes the selected paragraphs headings of a level from 1 to 9, or usual text.
    pub fn set_outline(&mut self, level: Option<u8>) -> bool {
        let name = match level {
            Some(level) => format!("heading {}", level.clamp(1, 9)),
            None => "Normal".to_owned(),
        };
        self.set_style_by_name(&name)
    }

    /// The index of the block behind the hidden ones that follow a block of the body.
    fn end_of_hidden(&self, block: usize, is_shown: &dyn Fn(usize) -> bool) -> usize {
        let count = self.document.body().blocks.len();
        (block + 1..count)
            .find(|next| is_shown(*next))
            .unwrap_or(count)
    }

    /// Makes the selected headings ones of the next or the previous level, and other text a
    /// heading. Paragraphs of a list go to another level of it.
    pub fn change_outline(&mut self, deeper: bool) -> bool {
        self.change_shown_outline(deeper, &|_| true)
    }

    /// Does what [`change_outline`](Self::change_outline) does, and with the headings that are
    /// hidden under the selected ones too. `is_shown` says whether a block of the body is shown.
    pub fn change_shown_outline(&mut self, deeper: bool, is_shown: &dyn Fn(usize) -> bool) -> bool {
        let story = self.selection.focus.story;
        let mut paths = self.selected_paragraphs();
        let last = paths.last().filter(|last| last.steps.is_empty());
        if let Some(last) = last.filter(|_| story == StoryId::BODY) {
            let last = last.block as usize;
            for block in last + 1..self.end_of_hidden(last, is_shown) {
                if self.level_of(block).is_some() {
                    paths.push(Path::top(block));
                }
            }
        }
        let levels: Vec<Option<u8>> = {
            let content = self.document.story(story).cloned();
            let resolver = self.resolver();
            let level = |path: &Path| {
                let paragraph = content.as_ref()?.paragraph(path)?;
                super::refs::heading_level(resolver, paragraph)
            };
            paths.iter().map(level).collect()
        };
        if levels.iter().all(Option::is_none) && self.in_list() {
            return self.change_level(deeper);
        }
        let ranges = self.selection.ranges(&self.document);
        if paths.is_empty() || !ranges.iter().all(|range| self.can_format(range)) {
            return false;
        }
        let selection = self.selection.clone();
        self.change(Action::Style, |editor| {
            for (path, level) in paths.into_iter().zip(levels) {
                let level = match level {
                    Some(level) if deeper => (level + 1).min(9),
                    Some(level) => level.saturating_sub(1).max(1),
                    None if deeper => 2,
                    None => 1,
                };
                editor.selection = Selection::at(Position::new(story, path, 0));
                editor.set_style_by_name(&format!("heading {level}"));
            }
            editor.selection = selection;
        });
        true
    }

    /// Moves the selected paragraphs before the one above them or behind the one below. In a
    /// table whole rows move.
    pub fn move_paragraphs(&mut self, down: bool) -> bool {
        self.move_shown_paragraphs(down, &|_| true)
    }

    /// Does what [`move_paragraphs`](Self::move_paragraphs) does where some blocks of the body are
    /// hidden: they move with the heading in front of them. `is_shown` says whether one is shown.
    pub fn move_shown_paragraphs(&mut self, down: bool, is_shown: &dyn Fn(usize) -> bool) -> bool {
        let range = self.selection.range();
        let (start, end) = (&range.start.path, &range.end.path);
        let story = range.start.story;
        if let Some(cells) = self.selected_cells() {
            return self.move_rows(&cells, down);
        }
        // Only blocks of the body itself are left: in cells the rows move.
        let first = start.block as usize;
        let mut last = end.block as usize;
        if range.end.offset == 0 && last > first && end.steps.is_empty() {
            last -= 1;
        }
        let hides = story == StoryId::BODY;
        if hides {
            last = self.end_of_hidden(last, is_shown) - 1;
        }
        let Some(to) = (match down {
            true if hides => Some(self.end_of_hidden(last + 1, is_shown).max(last + 2)),
            true => Some(last + 2),
            false if hides => (0..first).rev().find(|block| is_shown(*block)),
            false => first.checked_sub(1),
        }) else {
            return false;
        };
        self.move_blocks(story, first..last + 1, to)
    }

    fn move_rows(&mut self, cells: &super::CellRange, down: bool) -> bool {
        let Some(table) = self
            .document
            .story(cells.story)
            .and_then(|story| story.table(&cells.table))
        else {
            return false;
        };
        let (first, last) = cells.rows;
        let from = if down {
            Some(first)
        } else {
            first.checked_sub(1)
        };
        let (Some(from), to) = (from, if down { last + 2 } else { last + 1 }) else {
            return false;
        };
        // Cells over more rows would be torn apart.
        let is_torn = |row: usize| {
            table
                .rows
                .get(row)
                .is_some_and(|row| row.cells.iter().any(|cell| cell.props.continues_merge()))
        };
        if to > table.rows.len() || (from..=to).any(is_torn) || !self.can_edit_selection() {
            return false;
        }
        let depth = cells.table.steps.len();
        self.change(Action::Move, |editor| {
            editor.update_table(cells.story, &cells.table, |table| {
                if down {
                    table.rows[from..to].rotate_right(1);
                } else {
                    table.rows[from..to].rotate_left(1);
                }
            });
            for end in [&mut editor.selection.anchor, &mut editor.selection.focus] {
                if let Some(step) = end.path.steps.get_mut(depth) {
                    step.row = if down {
                        step.row + 1
                    } else {
                        step.row.saturating_sub(1)
                    };
                }
            }
        });
        true
    }

    /// The comment about the text at the caret: the one that begins last.
    pub fn comment_here(&self) -> Option<u32> {
        if self.document.comments.is_empty() {
            return None;
        }
        let range = self.selection.range();
        let places = self.document.commented(range.start.story).into_iter();
        let here = places.filter(|(id, place)| {
            let is_first = self
                .document
                .comment(*id)
                .is_some_and(|comment| comment.parent.is_none());
            is_first && place.start <= range.end && range.start <= place.end
        });
        here.max_by(|one, two| one.1.start.cmp(&two.1.start))
            .map(|(id, _)| id)
    }

    /// Whether the selected rows are repeated at the top of each page.
    pub fn repeats_header(&self) -> bool {
        self.selected_cells().is_some_and(|cells| {
            let story = self.document.story(cells.story);
            let table = story.and_then(|story| story.table(&cells.table));
            table.is_some_and(|table| {
                table.rows[cells.rows.0..=cells.rows.1]
                    .iter()
                    .all(|row| row.props.header == Some(true))
            })
        })
    }

    /// Makes plain text of the fields that the selection touches: what they show stays.
    pub fn unlink_fields(&mut self) -> bool {
        let range = self.selection.range();
        let Some(content) = self.document.story(range.start.story) else {
            return false;
        };
        let mut fields = content.fields(range.start.story);
        fields.retain(|field| {
            let whole = field.range();
            if range.is_empty() {
                whole.start <= range.start && range.start <= whole.end
            } else {
                whole.start < range.end && whole.end > range.start
            }
        });
        if range.is_empty() {
            // At the caret only the inner one of fields in fields.
            let deepest = fields.iter().map(|field| field.depth).max();
            fields.retain(|field| Some(field.depth) == deepest);
        }
        if fields.is_empty() || !self.can_edit_selection() {
            return false;
        }
        fields.sort_by(|one, two| one.begin.cmp(&two.begin));
        self.change(Action::UpdateFields, |editor| {
            // From the last mark to the first one, so that the places before it stay as they are.
            let mut gone: Vec<TextRange> = Vec::new();
            for field in &fields {
                let end = |at: &Position| at.with_offset(at.offset as usize + 1);
                let behind_code = field.separator.as_ref().unwrap_or(&field.end);
                gone.push(TextRange::new(field.begin.clone(), end(behind_code)));
                if field.separator.is_some() {
                    gone.push(TextRange::new(field.end.clone(), end(&field.end)));
                }
            }
            gone.sort_by(|one, two| two.start.cmp(&one.start));
            let mut selection = editor.selection.clone();
            for range in &gone {
                let left = editor.cut(range);
                for end in [&mut selection.anchor, &mut selection.focus] {
                    if *end >= range.end {
                        *end = super::fragment::shifted(end, range, &left);
                    } else if *end > range.start {
                        *end = left.clone();
                    }
                }
            }
            editor.selection = selection;
        });
        true
    }

    /// Selects all text of the story with the same style and formatting as the text at the caret.
    pub fn select_similar(&mut self) -> bool {
        let start = self.selection.range().start;
        let Some(content) = self.document.story(start.story).cloned() else {
            return false;
        };
        let Some(paragraph) = content.paragraph(&start.path) else {
            return false;
        };
        // The character behind the caret counts, and at the end the one before it.
        let offset = (start.offset as usize).min(paragraph.len().saturating_sub(1));
        let like = match paragraph.run_of(offset) {
            Some(run) => run.props.clone(),
            None => paragraph.mark.clone(),
        };
        let resolver = self.resolver();
        let style = resolver.paragraph_style(&paragraph.props).clone();
        let same = |props: &RunProps| {
            let plain = |props: &RunProps| RunProps {
                no_proof: None,
                language: None,
                language_east_asia: None,
                language_complex: None,
                font_hint: None,
                change: None,
                ..props.clone()
            };
            *props == *like || plain(props) == plain(&like)
        };
        let mut found: Vec<TextRange> = Vec::new();
        for (path, paragraph) in content.paragraphs(&content.first(), &content.last()) {
            if *resolver.paragraph_style(&paragraph.props) != style {
                continue;
            }
            for (from, run) in paragraph.spans().filter(|(_, run)| same(&run.props)) {
                let to = from + run.length as usize;
                match found.last_mut() {
                    Some(last) if last.end.path == path && last.end.offset as usize == from => {
                        last.end = last.end.with_offset(to);
                    }
                    _ => found.push(TextRange::new(
                        Position::new(start.story, path.clone(), from),
                        Position::new(start.story, path.clone(), to),
                    )),
                }
            }
        }
        let Some(first) = found.first().cloned() else {
            return false;
        };
        let mut selection = Selection::new(first.start, first.end);
        selection.others = found.split_off(1);
        self.select(selection);
        true
    }

    /// Selects all text of the story with a style.
    pub fn select_style(&mut self, id: &str) -> bool {
        let story = self.selection.focus.story;
        let Some(content) = self.document.story(story).cloned() else {
            return false;
        };
        let resolver = self.resolver();
        let mut found: Vec<TextRange> = Vec::new();
        for (path, paragraph) in content.paragraphs(&content.first(), &content.last()) {
            let mut add = |from: usize, to: usize| {
                let place = |offset: usize| Position::new(story, path.clone(), offset);
                match found.last_mut() {
                    Some(last) if last.end == place(from) => last.end = place(to),
                    _ => found.push(TextRange::new(place(from), place(to))),
                }
            };
            if &**resolver.paragraph_style(&paragraph.props) == id {
                add(0, paragraph.len());
                continue;
            }
            for (from, run) in paragraph.spans() {
                if run.props.style.as_deref() == Some(id) {
                    add(from, from + run.length as usize);
                }
            }
        }
        let Some(first) = found.first().cloned() else {
            return false;
        };
        let mut selection = Selection::new(first.start, first.end);
        selection.others = found.split_off(1);
        self.select(selection);
        true
    }

    /// Types a character by its number, as the key for it does: the hexadecimal digits before the
    /// caret become the character, and a character its digits.
    pub fn toggle_code(&mut self) -> bool {
        let range = self.selection.range();
        let Some(paragraph) = self.paragraph_at(&range.end) else {
            return false;
        };
        let end = range.end.offset as usize;
        let from = if range.is_empty() || range.start.path != range.end.path {
            end.saturating_sub(6)
        } else {
            range.start.offset as usize
        };
        let text = String::from_utf16_lossy(&paragraph.text[from..end]);
        let digits: String = {
            let hex: Vec<char> = text
                .chars()
                .rev()
                .take_while(char::is_ascii_hexdigit)
                .collect();
            hex.into_iter().rev().collect()
        };
        let sign = (digits.len() >= 2)
            .then(|| {
                u32::from_str_radix(&digits, 16)
                    .ok()
                    .and_then(char::from_u32)
            })
            .flatten()
            .filter(|sign| !sign.is_control());
        let (length, new) = match (sign, text.chars().next_back()) {
            (Some(sign), _) => (digits.len(), sign.to_string()),
            (None, Some(last)) if !last.is_control() => {
                (last.len_utf16(), format!("{:04X}", u32::from(last)))
            }
            _ => return false,
        };
        let gone = TextRange::new(range.end.with_offset(end - length), range.end.clone());
        if !self.can_edit(&gone) {
            return false;
        }
        self.end_typing();
        self.change(Action::InsertSymbol, |editor| {
            editor.selection = Selection::new(gone.start, gone.end);
            editor.insert_text(&new);
        });
        true
    }
}
