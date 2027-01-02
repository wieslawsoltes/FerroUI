//! Content controls.

use super::text::{wrap_between, wrap_without};
use super::{Action, CellRange, Editor, Selection};
use crate::content::*;
use crate::props::*;
use crate::{DataBinding, DateNames, DateTime, Document, Path, Position, Str, TextRange};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// The text of a control without content.
const PLACEHOLDER: &str = "Click or tap here to enter text.";
const PLACEHOLDER_CHOICE: &str = "Choose an item.";
const PLACEHOLDER_DATE: &str = "Click or tap to enter a date.";

/// A content control in the text.
#[derive(Clone, Debug)]
pub struct PlacedControl {
    /// What is in it.
    pub range: TextRange,
    /// It holds whole paragraphs or tables.
    pub is_block: bool,
    pub control: Control,
    pub(super) wrap: Arc<Wrap>,
}

impl PlacedControl {
    /// Whether two are the same control of the same document.
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.wrap, &other.wrap)
    }
}

impl Control {
    /// The text that is shown while the control is empty, when the document has no other one.
    pub fn placeholder_text(&self) -> &'static str {
        match self.kind {
            ControlKind::ComboBox(_) | ControlKind::DropDown(_) => PLACEHOLDER_CHOICE,
            ControlKind::Date(_) => PLACEHOLDER_DATE,
            _ => PLACEHOLDER,
        }
    }

    /// Its text is typed, and not chosen or ticked.
    pub fn takes_text(&self) -> bool {
        !matches!(
            self.kind,
            ControlKind::DropDown(_)
                | ControlKind::CheckBox(_)
                | ControlKind::Picture
                | ControlKind::Group
        )
    }
}

pub(super) fn is_within(wrap: Option<&Arc<Wrap>>, control: &Arc<Wrap>) -> bool {
    Wrap::chain(wrap).any(|wrap| Arc::ptr_eq(wrap, control))
}

/// The controls around something, from the inside out.
pub(super) fn controls_of(
    wrap: Option<&Arc<Wrap>>,
) -> impl Iterator<Item = (&Arc<Wrap>, &Control)> {
    Wrap::chain(wrap).filter_map(|wrap| match &wrap.kind {
        WrapKind::Control(control) => Some((wrap, control)),
        _ => None,
    })
}

/// The text of a control inside of a paragraph.
fn inline_range(paragraph: &Paragraph, control: &Arc<Wrap>) -> Option<(usize, usize)> {
    let mut range = None;
    for (start, run) in paragraph.spans() {
        if is_within(run.wrap.as_ref(), control) {
            let end = start + run.length as usize;
            range = Some((range.map_or(start, |(first, _)| first), end));
        }
    }
    range
}

/// The first and the last of some things in a row that are in the same element as one of them.
pub(super) fn beside<'w>(
    count: usize,
    at: usize,
    control: &Arc<Wrap>,
    wrap: &dyn Fn(usize) -> Option<&'w Arc<Wrap>>,
) -> (usize, usize) {
    let inside = |at: &usize| is_within(wrap(*at), control);
    let first = at - (0..at).rev().take_while(inside).count();
    let last = at + (at + 1..count).take_while(inside).count();
    (first, last)
}

impl Story {
    fn placed_blocks(
        &self,
        id: StoryId,
        start: Option<Path>,
        end: Option<Path>,
        wrap: &Arc<Wrap>,
        control: &Control,
    ) -> Option<PlacedControl> {
        let end = end?;
        let length = self.paragraph(&end).map_or(0, |last| last.len());
        Some(PlacedControl {
            range: TextRange {
                start: Position::new(id, start?, 0),
                end: Position::new(id, end, length),
            },
            is_block: true,
            control: control.clone(),
            wrap: wrap.clone(),
        })
    }
}

impl Document {
    /// The innermost content control at a place.
    pub fn control_at(&self, position: &Position) -> Option<PlacedControl> {
        self.controls_at(position).into_iter().next()
    }

    /// The content controls around a place, from the inside out.
    pub fn controls_at(&self, position: &Position) -> Vec<PlacedControl> {
        let mut found: Vec<PlacedControl> = Vec::new();
        let Some(story) = self.story(position.story) else {
            return found;
        };
        let Some(paragraph) = story.paragraph(&position.path) else {
            return found;
        };
        let offset = position.offset as usize;
        let here = wrap_between(paragraph, offset)
            .or_else(|| paragraph.run_of(offset).and_then(|run| run.wrap.clone()));
        for (wrap, control) in controls_of(here.as_ref()) {
            let Some((start, end)) = inline_range(paragraph, wrap) else {
                continue;
            };
            found.push(PlacedControl {
                range: TextRange {
                    start: position.with_offset(start),
                    end: position.with_offset(end),
                },
                is_block: false,
                control: control.clone(),
                wrap: wrap.clone(),
            });
        }
        // Around blocks, and around the cells and rows that they are in.
        for depth in (0..=position.path.steps.len()).rev() {
            let path = position.path.at_depth(depth);
            let Some(blocks) = story.blocks_beside(&path) else {
                continue;
            };
            let mut add = |placed: Option<PlacedControl>| found.extend(placed);
            let at = path.index();
            let block_wrap = |at: usize| blocks.get(at)?.wrap();
            for (wrap, control) in controls_of(block_wrap(at)) {
                let (first, last) = beside(blocks.len(), at, wrap, &block_wrap);
                let start = story.first_in(&path.with_index(first));
                let end = story.last_in(&path.with_index(last));
                add(story.placed_blocks(position.story, start, end, wrap, control));
            }
            let Some((way, row, cell)) = path.table() else {
                continue;
            };
            let Some(table) = story.table(&way) else {
                continue;
            };
            let corner = |row: usize, cell: usize| way.inside(row, cell, 0);
            let end_of = |row: usize, cell: usize| {
                let blocks = &table.rows.get(row)?.cells.get(cell)?.blocks;
                story.last_in(&way.inside(row, cell, blocks.len().checked_sub(1)?))
            };
            let cells = &table.rows[row].cells;
            let cell_wrap = |at: usize| cells.get(at)?.wrap.as_ref();
            for (wrap, control) in controls_of(cell_wrap(cell)) {
                let (first, last) = beside(cells.len(), cell, wrap, &cell_wrap);
                let start = story.first_in(&corner(row, first));
                let end = end_of(row, last);
                add(story.placed_blocks(position.story, start, end, wrap, control));
            }
            let row_wrap = |at: usize| table.rows.get(at)?.wrap.as_ref();
            for (wrap, control) in controls_of(row_wrap(row)) {
                let (first, last) = beside(table.rows.len(), row, wrap, &row_wrap);
                let start = story.first_in(&corner(first, 0));
                let end = end_of(last, table.rows[last].cells.len().saturating_sub(1));
                add(story.placed_blocks(position.story, start, end, wrap, control));
            }
        }
        found
    }

    /// The content controls of a story.
    pub fn controls(&self, id: StoryId) -> Vec<PlacedControl> {
        let Some(story) = self.story(id) else {
            return Vec::new();
        };
        self.controls_between(id, &story.first(), &story.last())
    }

    /// The content controls that are around or in some of the blocks of a story.
    pub(super) fn controls_between(
        &self,
        id: StoryId,
        from: &Path,
        to: &Path,
    ) -> Vec<PlacedControl> {
        let Some(story) = self.story(id) else {
            return Vec::new();
        };
        let mut found: Vec<PlacedControl> = Vec::new();
        for (path, paragraph) in story.paragraphs(from, to) {
            let mut add = |placed: Vec<PlacedControl>| {
                // Those around others come first.
                for placed in placed.into_iter().rev() {
                    if !found
                        .iter()
                        .rev()
                        .take(64)
                        .any(|known| known.is_same(&placed))
                    {
                        found.push(placed);
                    }
                }
            };
            let place = |offset: usize| Position::new(id, path.clone(), offset);
            if path.steps.is_empty() && paragraph.wrap.is_none() && paragraph.runs.len() < 2 {
                let plain = paragraph.runs.iter().all(|run| run.wrap.is_none());
                if plain {
                    continue;
                }
            }
            if Wrap::control(paragraph.wrap.as_ref()).is_some() || !path.steps.is_empty() {
                add(self.block_controls_at(&place(0)));
            }
            for (start, run) in paragraph.spans() {
                if Wrap::control(run.wrap.as_ref()).is_some() {
                    add(self.controls_at(&place(start + run.length as usize)));
                }
            }
        }
        found
    }

    fn block_controls_at(&self, position: &Position) -> Vec<PlacedControl> {
        let mut placed = self.controls_at(position);
        placed.retain(|placed| placed.is_block);
        placed
    }
}

/// What becomes of an element that content is in.
pub(super) enum Rewrapped {
    /// It is the same, unless one around it is another.
    Same,
    /// It and those around it stay as they are.
    Kept,
    Gone,
    New(Box<WrapKind>),
}

/// Changes the elements that content is in, each once.
pub(super) struct Rewrap<'a> {
    change: &'a dyn Fn(&Arc<Wrap>) -> Rewrapped,
    known: FxHashMap<usize, Option<Arc<Wrap>>>,
}

impl<'a> Rewrap<'a> {
    pub fn new(change: &'a dyn Fn(&Arc<Wrap>) -> Rewrapped) -> Self {
        Self {
            change,
            known: FxHashMap::default(),
        }
    }

    fn of(&mut self, wrap: Option<&Arc<Wrap>>) -> Option<Arc<Wrap>> {
        let wrap = wrap?;
        let key = Arc::as_ptr(wrap) as usize;
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        let change = (self.change)(wrap);
        let new = if matches!(change, Rewrapped::Kept) {
            Some(wrap.clone())
        } else {
            let parent = self.of(wrap.parent.as_ref());
            let is_same = match (&parent, &wrap.parent) {
                (Some(new), Some(old)) => Arc::ptr_eq(new, old),
                (None, None) => true,
                _ => false,
            };
            match change {
                Rewrapped::Gone => parent,
                Rewrapped::New(kind) => Some(Wrap::new(parent, *kind)),
                _ if is_same => Some(wrap.clone()),
                _ => Some(Wrap::new(parent, wrap.kind.clone())),
            }
        };
        self.known.insert(key, new.clone());
        new
    }

    pub fn block(&mut self, block: &Arc<Block>) -> Arc<Block> {
        let mut new = (**block).clone();
        let wrap = self.of(new.wrap());
        new.set_wrap(wrap);
        match &mut new {
            Block::Paragraph(paragraph) => {
                for run in &mut paragraph.runs {
                    run.wrap = self.of(run.wrap.as_ref());
                }
                paragraph.normalize();
            }
            Block::Table(table) => {
                for row in &mut table.rows {
                    *row = self.row(row);
                }
            }
            Block::Other(_) => {}
        }
        Arc::new(new)
    }

    pub fn row(&mut self, row: &Arc<Row>) -> Arc<Row> {
        let mut row = (**row).clone();
        row.wrap = self.of(row.wrap.as_ref());
        for cell in &mut row.cells {
            let cell = Arc::make_mut(cell);
            cell.wrap = self.of(cell.wrap.as_ref());
            for block in &mut cell.blocks {
                *block = self.block(block);
            }
        }
        Arc::new(row)
    }
}

impl Editor {
    /// The content control at the caret or around the selection.
    pub fn control(&self) -> Option<PlacedControl> {
        let range = self.selection.range();
        let around = self.document.controls_at(&range.start).into_iter();
        let mut around = around.filter(|placed| range.is_empty() || range.end <= placed.range.end);
        around.next()
    }

    /// Puts a content control around the selected text, or an empty one at the caret.
    pub fn insert_control(&mut self, kind: ControlKind) -> bool {
        self.insert_control_with(kind, None, None)
    }

    /// Puts a control with a title and with the data that it shows into the text.
    pub(super) fn insert_control_with(
        &mut self,
        kind: ControlKind,
        title: Option<Str>,
        binding: Option<&DataBinding>,
    ) -> bool {
        let range = self.selection.range();
        if !self.can_edit_selection() {
            return false;
        }
        let cells = self.selection.cell_range(&self.document);
        // In one cell it is around the paragraphs.
        let cells = cells.filter(|_| !range.start.path.is_beside(&range.end.path));
        let is_around = matches!(
            kind,
            ControlKind::RepeatingSection(_)
                | ControlKind::Any
                | ControlKind::RichText
                | ControlKind::Group
        );
        if let Some(cells) = &cells {
            let table = self.document.story(cells.story);
            let table = table.and_then(|story| story.table(&cells.table));
            if !is_around || !table.is_some_and(|table| cells.is_whole_rows(table)) {
                return false;
            }
        }
        if matches!(kind, ControlKind::RepeatingSection(_)) {
            // Around the paragraphs or the rows, which are its first item.
            let id = self.free_control();
            self.change(Action::Control, |editor| {
                let mut section = Control {
                    kind,
                    id: Some(id),
                    title,
                    ..Control::default()
                };
                section.set_binding(binding);
                let item = Control {
                    kind: ControlKind::RepeatingItem,
                    id: Some(id + 1),
                    ..Control::default()
                };
                editor.surround(&range, cells.as_ref(), section);
                editor.surround(&range, cells.as_ref(), item);
            });
            return true;
        }
        let is_choice = !matches!(
            kind,
            ControlKind::Any
                | ControlKind::RichText
                | ControlKind::Text { .. }
                | ControlKind::Group
        );
        let mut control = Control {
            kind,
            id: Some(self.free_control()),
            title,
            ..Control::default()
        };
        control.set_binding(binding);
        self.change(Action::Control, |editor| {
            let whole = range.start.path != range.end.path
                || (!range.is_empty()
                    && range.start.offset == 0
                    && editor
                        .paragraph_at(&range.end)
                        .is_some_and(|paragraph| paragraph.len() == range.end.offset as usize)
                    && !matches!(control.kind, ControlKind::Text { .. }));
            if range.is_empty() || is_choice {
                editor.delete_selected();
                let at = editor.selection.focus.clone();
                editor.put_control(&at, control);
                return;
            }
            if whole {
                editor.surround(&range, cells.as_ref(), control);
                return;
            }
            control.shows_placeholder = false;
            let outer = {
                let Some(paragraph) = editor.paragraph_at(&range.start) else {
                    return;
                };
                common_wrap(paragraph, &range)
            };
            let mut around = Around::new(outer, control);
            editor.update_paragraph(range.start.story, &range.start.path, |paragraph| {
                let span = super::span(range.start.offset, range.end.offset);
                paragraph.change_runs(span, &mut |run| {
                    run.wrap = Some(around.of(&run.wrap));
                });
            });
        });
        true
    }

    pub(super) fn free_control(&self) -> i32 {
        // Any number that no other control has will do.
        let mut id = (self.version.wrapping_mul(2_654_435_761) % 1_000_000_007) as i32 + 1;
        let used: Vec<i32> = self
            .document
            .shown_stories()
            .into_iter()
            .flat_map(|story| self.document.controls(story))
            .filter_map(|placed| placed.control.id)
            .collect();
        while used.contains(&id) {
            id += 1;
        }
        id
    }

    pub(super) fn put_control(&mut self, at: &Position, mut control: Control) {
        let outer = self.wrap_at(at);
        let typing = self.typing_props();
        let mut piece = Paragraph::default();
        match &control.kind {
            ControlKind::CheckBox(check) => {
                let (font, unit) = check_symbol(check);
                let props = Arc::new(with_font(&typing, font));
                let wrap = Wrap::new(outer, WrapKind::Control(control));
                piece.push_units(
                    &String::from_utf16_lossy(&[unit]),
                    &props,
                    Content::Text,
                    Some(wrap),
                );
            }
            _ => {
                control.shows_placeholder = true;
                let props = Arc::new(RunProps {
                    style: self.need_style("Placeholder Text"),
                    ..RunProps::default()
                });
                let text = self.document.placeholder(&control);
                let wrap = Wrap::new(outer, WrapKind::Control(control));
                piece.push_units(&text, &props, Content::Text, Some(wrap));
            }
        }
        let end = self.put_piece(at, &piece);
        self.selection = Selection::new(at.clone(), end);
    }

    /// Puts a control around whole blocks or rows.
    fn surround(&mut self, range: &TextRange, rows: Option<&CellRange>, control: Control) {
        if let Some(cells) = rows {
            let (first, last) = cells.rows;
            self.update_table(cells.story, &cells.table, |table| {
                let last = last.min(table.rows.len().saturating_sub(1));
                let rows = &mut table.rows[first..=last];
                let outer = common(rows.iter().map(|row| row.wrap.as_ref()));
                let mut around = Around::new(outer, control);
                for row in rows {
                    let row = Arc::make_mut(row);
                    row.wrap = Some(around.of(&row.wrap));
                }
            });
            return;
        }
        let story = range.start.story;
        let Some(content) = self.document.story(story).cloned() else {
            return;
        };
        let depth = (0..=range.start.path.steps.len())
            .rev()
            .find(|depth| {
                range.end.path.steps.len() >= *depth
                    && range
                        .start
                        .path
                        .at_depth(*depth)
                        .is_beside(&range.end.path.at_depth(*depth))
            })
            .unwrap_or(0);
        let first = range.start.path.at_depth(depth);
        let last = range.end.path.at_depth(depth);
        let Some(blocks) = content.blocks_beside(&first) else {
            return;
        };
        let (from, to) = (first.index(), last.index());
        let blocks = &blocks[from..=to];
        let mut around = Around::new(common(blocks.iter().map(|block| block.wrap())), control);
        let blocks = blocks
            .iter()
            .map(|block| {
                let mut block = (**block).clone();
                block.set_wrap(Some(around.of(&block.wrap().cloned())));
                Arc::new(block)
            })
            .collect();
        self.replace_blocks(story, &first, to - from + 1, blocks);
    }

    /// Changes the properties of a control.
    pub fn change_control(
        &mut self,
        placed: &PlacedControl,
        change: impl FnOnce(&mut Control),
    ) -> bool {
        if self.read_only {
            return false;
        }
        let mut control = placed.control.clone();
        change(&mut control);
        self.change(Action::Control, |editor| {
            editor.rewrap(placed, Some(control));
        });
        true
    }

    /// Takes a control away and leaves what is in it.
    pub fn remove_control(&mut self, placed: &PlacedControl) -> bool {
        let locked = matches!(
            placed.control.lock,
            Some(ControlLock::Control | ControlLock::Both)
        );
        if self.read_only || locked {
            return false;
        }
        self.change(Action::Control, |editor| editor.rewrap(placed, None));
        true
    }

    pub(super) fn rewrap(&mut self, placed: &PlacedControl, control: Option<Control>) {
        let id = placed.range.start.story;
        let Some(story) = self.document.story(id).cloned() else {
            return;
        };
        let change = |wrap: &Arc<Wrap>| match &control {
            _ if !Arc::ptr_eq(wrap, &placed.wrap) => Rewrapped::Same,
            Some(control) => Rewrapped::New(Box::new(WrapKind::Control(control.clone()))),
            None => Rewrapped::Gone,
        };
        let mut rewrap = Rewrap::new(&change);
        let first = placed.range.start.path.at_depth(0).index();
        let last = placed.range.end.path.at_depth(0).index();
        let blocks = story.blocks[first..=last]
            .iter()
            .map(|block| rewrap.block(block))
            .collect();
        self.replace_blocks(id, &Path::top(first), last - first + 1, blocks);
    }

    /// Replaces what a control holds by text.
    pub fn set_control_text(&mut self, placed: &PlacedControl, text: &str) -> bool {
        let locked = matches!(
            placed.control.lock,
            Some(ControlLock::Content | ControlLock::Both)
        );
        if self.read_only || locked {
            return false;
        }
        self.change(Action::Control, |editor| {
            editor.fill_control(placed, text, |_| {});
        });
        true
    }

    pub(super) fn fill_control(
        &mut self,
        placed: &PlacedControl,
        text: &str,
        change: impl FnOnce(&mut Control),
    ) {
        let start = placed.range.start.clone();
        let Some(paragraph) = self.paragraph_at(&start) else {
            return;
        };
        let mut control = placed.control.clone();
        let old = paragraph
            .run_of(start.offset as usize)
            .map(|run| run.props.clone())
            .unwrap_or_default();
        let empty = text.is_empty();
        let props = match (empty, control.shows_placeholder) {
            (true, _) => Arc::new(RunProps {
                style: self.need_style("Placeholder Text"),
                ..RunProps::default()
            }),
            (false, true) => control.props.clone().unwrap_or_default(),
            (false, false) => old,
        };
        control.shows_placeholder = empty;
        change(&mut control);
        let shown = if empty {
            self.document.placeholder(&control)
        } else {
            text.to_owned()
        };
        if placed.is_block {
            self.rewrap(placed, Some(control));
            let at = self.cut(&placed.range);
            let end = self.put_text(&at, &shown, &props);
            self.selection = if empty {
                Selection::new(at, end)
            } else {
                Selection::at(end)
            };
            return;
        }
        let parent = placed.wrap.parent.clone();
        let wrap = Wrap::new(parent, WrapKind::Control(control));
        let wrap = match self.inserted(None) {
            Some(revision) => Wrap::new(Some(wrap), revision.kind.clone()),
            None => wrap,
        };
        let gap = if self.tracks_changes() && !placed.control.shows_placeholder {
            self.erase(&placed.range)
        } else {
            let start = self.cut(&placed.range);
            super::text::Gap {
                end: start.clone(),
                start,
            }
        };
        let mut piece = Paragraph::default();
        piece.push_units(&shown, &props, Content::Text, Some(wrap));
        let end = self.put_piece(&gap.end, &piece);
        self.selection = if empty {
            Selection::new(gap.end, end)
        } else {
            Selection::at(end)
        };
    }

    /// Chooses an item of a list.
    pub fn choose_item(&mut self, placed: &PlacedControl, item: usize) -> bool {
        let (ControlKind::ComboBox(list) | ControlKind::DropDown(list)) = &placed.control.kind
        else {
            return false;
        };
        let Some((text, value)) = list.items.get(item).cloned() else {
            return false;
        };
        if self.read_only {
            return false;
        }
        let text = if value.is_empty() {
            Str::default()
        } else {
            text
        };
        self.change(Action::Control, |editor| {
            editor.fill_control(placed, &text, |control| {
                if let ControlKind::ComboBox(list) | ControlKind::DropDown(list) = &mut control.kind
                {
                    list.last_value = Some(value);
                }
            });
        });
        true
    }

    /// Sets the date of a date control.
    pub fn set_control_date(
        &mut self,
        placed: &PlacedControl,
        date: DateTime,
        names: &dyn DateNames,
    ) -> bool {
        let ControlKind::Date(own) = &placed.control.kind else {
            return false;
        };
        if self.read_only {
            return false;
        }
        let format = own.format.as_deref().unwrap_or("M/d/yyyy");
        let text = date.format(format, names);
        let value = format!(
            "{:04}-{:02}-{:02}T00:00:00Z",
            date.year, date.month, date.day
        );
        self.change(Action::Control, |editor| {
            editor.fill_control(placed, &text, |control| {
                if let ControlKind::Date(date) = &mut control.kind {
                    date.value = Some(value.as_str().into());
                }
            });
        });
        true
    }

    /// Ticks a check box, or takes the tick away.
    pub fn toggle_check(&mut self, placed: &PlacedControl) -> bool {
        let ControlKind::CheckBox(check) = &placed.control.kind else {
            return false;
        };
        let locked = matches!(
            placed.control.lock,
            Some(ControlLock::Content | ControlLock::Both)
        );
        if self.read_only || locked {
            return false;
        }
        let mut check = check.clone();
        check.checked = !check.checked;
        self.change(Action::Control, |editor| editor.put_check(placed, check));
        true
    }

    pub(super) fn put_check(&mut self, placed: &PlacedControl, check: ControlCheck) {
        let (font, unit) = check_symbol(&check);
        let font = font.clone();
        let text = String::from_utf16_lossy(&[unit]);
        self.fill_control(placed, &text, |control| {
            control.kind = ControlKind::CheckBox(check);
        });
        let end = self.selection.focus.clone();
        let at = end.offset.saturating_sub(1) as usize;
        self.update_paragraph(end.story, &end.path, |paragraph| {
            paragraph.change_runs(at..at + 1, &mut |run| {
                run.props = Arc::new(with_font(&run.props, &font));
            });
        });
    }

    // ----- Placeholders -----

    /// Selects the whole placeholder when the caret is in one.
    pub fn select_placeholder(&mut self) -> bool {
        let Some(placed) = self.control() else {
            return false;
        };
        if !placed.control.shows_placeholder {
            return false;
        }
        self.select_range(placed.range);
        true
    }

    /// Takes a placeholder away that text is typed in, and returns the format of that text.
    pub(super) fn leave_placeholder(&mut self) -> Option<Arc<RunProps>> {
        if self.is_behind(&self.selection.focus) {
            return None;
        }
        let placed = self.control()?;
        if !placed.control.shows_placeholder || !placed.control.takes_text() {
            return None;
        }
        let mut control = placed.control.clone();
        control.shows_placeholder = false;
        let props = control.props.clone().unwrap_or_else(|| {
            // The look of the placeholder without what makes it one.
            let run = self
                .paragraph_at(&placed.range.start)
                .and_then(|paragraph| {
                    let run = paragraph.run_of(placed.range.start.offset as usize)?;
                    Some((*run.props).clone())
                });
            let style = self.document.styles.by_name("Placeholder Text");
            let style = style.map(|style| style.id.clone());
            let mut props = run.unwrap_or_default();
            if props.style == style {
                props.style = None;
            }
            Arc::new(props)
        });
        // One letter stays, so that the control does; the typed text goes behind it.
        self.rewrap(&placed, Some(control));
        let start = placed.range.start.clone();
        let rest = TextRange {
            start: start.with_offset(start.offset as usize + 1),
            end: placed.range.end.clone(),
        };
        self.cut(&rest);
        self.selection = Selection::at(rest.start);
        Some(props)
    }

    /// Whether a place is the end of a control that new text goes behind.
    pub(super) fn is_behind(&self, position: &Position) -> bool {
        self.behind.as_ref() == Some(position)
    }

    /// Takes the letter away that [`leave_placeholder`](Self::leave_placeholder) left.
    pub(super) fn end_placeholder(&mut self, at: &Position) {
        let start = at.with_offset(at.offset as usize - 1);
        let path = self.selection.focus.path.clone();
        let offset = self.selection.focus.offset as usize;
        self.cut(&TextRange {
            start,
            end: at.clone(),
        });
        let moved = offset - usize::from(path == at.path);
        self.selection = Selection::at(Position::new(at.story, path, moved));
    }

    /// Deletes all of the text of a control and shows its placeholder. Nothing happens when the
    /// range is not exactly that.
    pub(super) fn empty_control(&mut self, range: &TextRange) -> bool {
        let inside = range.start.with_offset(range.start.offset as usize + 1);
        let Some(placed) = self.document.control_at(&inside) else {
            return false;
        };
        let fits = placed.range == *range
            && !placed.is_block
            && placed.control.takes_text()
            && !self.tracks_changes();
        if !fits {
            return false;
        }
        if placed.control.shows_placeholder {
            return false;
        }
        self.fill_control(&placed, "", |_| {});
        true
    }
}

/// The innermost element that all of them are in.
fn common<'a>(mut wraps: impl Iterator<Item = Option<&'a Arc<Wrap>>>) -> Option<Arc<Wrap>> {
    let first = wraps.next()?;
    let others: Vec<_> = wraps.collect();
    Wrap::chain(first)
        .find(|wrap| others.iter().all(|other| is_within(*other, wrap)))
        .cloned()
}

/// The elements that all runs of a range are in.
fn common_wrap(paragraph: &Paragraph, range: &TextRange) -> Option<Arc<Wrap>> {
    let (from, to) = (range.start.offset as usize, range.end.offset as usize);
    let runs = paragraph
        .spans()
        .filter(|(start, run)| *start < to && start + run.length as usize > from);
    let common = common(runs.map(|(_, run)| run.wrap.as_ref()));
    // A tracked insertion stays around the single runs.
    wrap_without(common, &|kind| matches!(kind, WrapKind::Revision(_)))
}

/// A control that is put around content. What is around single parts of it goes inside.
struct Around {
    outer: Option<Arc<Wrap>>,
    new: Arc<Wrap>,
    known: Vec<(Option<Arc<Wrap>>, Arc<Wrap>)>,
}

impl Around {
    fn new(outer: Option<Arc<Wrap>>, control: Control) -> Self {
        Self {
            new: Wrap::new(outer.clone(), WrapKind::Control(control)),
            outer,
            known: Vec::new(),
        }
    }

    /// What is around a part after the change.
    fn of(&mut self, old: &Option<Arc<Wrap>>) -> Arc<Wrap> {
        if let Some((_, new)) = self.known.iter().find(|(known, _)| same_wrap(known, old)) {
            return new.clone();
        }
        let mut new = self.new.clone();
        for wrap in Wrap::outside_in(old.as_ref()) {
            if !is_within(self.outer.as_ref(), wrap) {
                new = Wrap::new(Some(new), wrap.kind.clone());
            }
        }
        self.known.push((old.clone(), new.clone()));
        new
    }
}

fn check_symbol(check: &ControlCheck) -> (&Str, u16) {
    let (font, unit) = if check.checked {
        &check.checked_symbol
    } else {
        &check.unchecked_symbol
    };
    (font, *unit)
}

fn with_font(props: &RunProps, font: &Str) -> RunProps {
    let mut props = props.clone();
    let font = FontRef::Name(font.clone());
    props.font_ascii = Some(font.clone());
    props.font_high_ansi = Some(font.clone());
    props.font_east_asia = Some(font);
    props
}
