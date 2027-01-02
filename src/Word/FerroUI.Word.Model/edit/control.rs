//! Content controls.

use super::text::{wrap_between, wrap_without};
use super::{Action, Editor, Selection};
use crate::content::*;
use crate::props::*;
use crate::{DateNames, DateTime, Document, Path, Position, Str, TextRange};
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
    wrap: Arc<Wrap>,
}

impl PlacedControl {
    /// Whether two are the same control of the same document.
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.wrap, &other.wrap)
    }
}

impl Control {
    /// The text that is shown while the control is empty.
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

fn is_within(wrap: Option<&Arc<Wrap>>, control: &Arc<Wrap>) -> bool {
    Wrap::chain(wrap).any(|wrap| Arc::ptr_eq(wrap, control))
}

/// The controls around something, from the inside out.
fn controls_of(wrap: Option<&Arc<Wrap>>) -> impl Iterator<Item = (&Arc<Wrap>, &Control)> {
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
        // Around blocks; those in a cell can be in a control around their table.
        for depth in (0..=position.path.steps.len()).rev() {
            let path = position.path.at_depth(depth);
            let Some(blocks) = story.blocks_beside(&path) else {
                continue;
            };
            let at = path.index();
            let wraps = blocks.get(at).and_then(|block| block.wrap());
            for (wrap, control) in controls_of(wraps) {
                let inside = |block: &&Arc<Block>| is_within(block.wrap(), wrap);
                let first = at - blocks[..at].iter().rev().take_while(inside).count();
                let last = at + blocks[at + 1..].iter().take_while(inside).count();
                let (Some(start), Some(end)) = (
                    story.first_in(&path.with_index(first)),
                    story.last_in(&path.with_index(last)),
                ) else {
                    continue;
                };
                let length = story.paragraph(&end).map_or(0, |last| last.len());
                found.push(PlacedControl {
                    range: TextRange {
                        start: Position::new(position.story, start, 0),
                        end: Position::new(position.story, end, length),
                    },
                    is_block: true,
                    control: control.clone(),
                    wrap: wrap.clone(),
                });
            }
        }
        found
    }

    /// The content controls of a story.
    pub fn controls(&self, id: StoryId) -> Vec<PlacedControl> {
        let Some(story) = self.story(id) else {
            return Vec::new();
        };
        let mut found: Vec<PlacedControl> = Vec::new();
        for (path, paragraph) in story.paragraphs(&story.first(), &story.last()) {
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

/// Gives elements another one in the place of one of them, each once.
struct Rewrap<'a> {
    old: &'a Arc<Wrap>,
    new: Option<&'a WrapKind>,
    known: FxHashMap<usize, Option<Arc<Wrap>>>,
}

impl Rewrap<'_> {
    fn of(&mut self, wrap: Option<&Arc<Wrap>>) -> Option<Arc<Wrap>> {
        let wrap = wrap?;
        if !is_within(Some(wrap), self.old) {
            return Some(wrap.clone());
        }
        let key = Arc::as_ptr(wrap) as usize;
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        let parent = self.of(wrap.parent.as_ref());
        let new = if Arc::ptr_eq(wrap, self.old) {
            match self.new {
                Some(kind) => Some(Wrap::new(parent, kind.clone())),
                None => parent,
            }
        } else {
            Some(Wrap::new(parent, wrap.kind.clone()))
        };
        self.known.insert(key, new.clone());
        new
    }

    fn block(&mut self, block: &Arc<Block>) -> Arc<Block> {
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
                    let row = Arc::make_mut(row);
                    row.wrap = self.of(row.wrap.as_ref());
                    for cell in &mut row.cells {
                        let cell = Arc::make_mut(cell);
                        cell.wrap = self.of(cell.wrap.as_ref());
                        for block in &mut cell.blocks {
                            *block = self.block(block);
                        }
                    }
                }
            }
            Block::Other(_) => {}
        }
        Arc::new(new)
    }
}

impl Editor {
    /// The content control at the caret or around the selection.
    pub fn control(&self) -> Option<PlacedControl> {
        let range = self.selection.range();
        let placed = self.document.control_at(&range.start)?;
        (range.end <= placed.range.end || range.is_empty()).then_some(placed)
    }

    /// Puts a content control around the selected text, or an empty one at the caret.
    pub fn insert_control(&mut self, kind: ControlKind) -> bool {
        let range = self.selection.range();
        if !self.can_edit_selection() {
            return false;
        }
        if matches!(kind, ControlKind::RepeatingSection(_)) {
            // Around the paragraphs, which are its first item.
            let id = self.free_control();
            self.change(Action::Control, |editor| {
                for (id, kind) in [(id, kind), (id + 1, ControlKind::RepeatingItem)] {
                    let control = Control {
                        kind,
                        id: Some(id),
                        ..Control::default()
                    };
                    editor.surround_blocks(&range, control);
                }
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
            ..Control::default()
        };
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
                editor.surround_blocks(&range, control);
                return;
            }
            control.shows_placeholder = false;
            let mut known: Vec<(Option<Arc<Wrap>>, Arc<Wrap>)> = Vec::new();
            let outer = {
                let Some(paragraph) = editor.paragraph_at(&range.start) else {
                    return;
                };
                common_wrap(paragraph, &range)
            };
            let new = Wrap::new(outer.clone(), WrapKind::Control(control));
            editor.update_paragraph(range.start.story, &range.start.path, |paragraph| {
                let span = super::span(range.start.offset, range.end.offset);
                paragraph.change_runs(span, &mut |run| {
                    let found = known.iter().find(|(old, _)| same_wrap(old, &run.wrap));
                    let wrap = match found {
                        Some((_, new)) => new.clone(),
                        None => {
                            // What is around single runs goes inside.
                            let mut inner = new.clone();
                            for wrap in Wrap::outside_in(run.wrap.as_ref()) {
                                if !is_within(outer.as_ref(), wrap) {
                                    inner = Wrap::new(Some(inner), wrap.kind.clone());
                                }
                            }
                            known.push((run.wrap.clone(), inner.clone()));
                            inner
                        }
                    };
                    run.wrap = Some(wrap);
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

    fn put_control(&mut self, at: &Position, mut control: Control) {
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
                let text = control.placeholder_text();
                let wrap = Wrap::new(outer, WrapKind::Control(control));
                piece.push_units(text, &props, Content::Text, Some(wrap));
            }
        }
        let end = self.put_piece(at, &piece);
        self.selection = Selection::new(at.clone(), end);
    }

    /// Puts a control around whole blocks.
    fn surround_blocks(&mut self, range: &TextRange, control: Control) {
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
        let new = Wrap::new(blocks[from].wrap().cloned(), WrapKind::Control(control));
        let blocks = blocks[from..=to]
            .iter()
            .map(|block| {
                let mut block = (**block).clone();
                block.set_wrap(Some(new.clone()));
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

    fn rewrap(&mut self, placed: &PlacedControl, control: Option<Control>) {
        let id = placed.range.start.story;
        let Some(story) = self.document.story(id).cloned() else {
            return;
        };
        let kind = control.map(WrapKind::Control);
        let mut rewrap = Rewrap {
            old: &placed.wrap,
            new: kind.as_ref(),
            known: FxHashMap::default(),
        };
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

    fn fill_control(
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
            control.placeholder_text()
        } else {
            text
        };
        if placed.is_block {
            self.rewrap(placed, Some(control));
            let at = self.cut(&placed.range);
            let end = self.put_text(&at, shown, &props);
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
        piece.push_units(shown, &props, Content::Text, Some(wrap));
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
        let (font, unit) = check_symbol(&check);
        let font = font.clone();
        self.change(Action::Control, |editor| {
            let text = String::from_utf16_lossy(&[unit]);
            editor.fill_control(placed, &text, |control| {
                control.kind = ControlKind::CheckBox(check);
            });
            let end = editor.selection.focus.clone();
            let at = end.offset.saturating_sub(1) as usize;
            editor.update_paragraph(end.story, &end.path, |paragraph| {
                paragraph.change_runs(at..at + 1, &mut |run| {
                    run.props = Arc::new(with_font(&run.props, &font));
                });
            });
        });
        true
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

    // ----- Repeated sections -----

    /// Whether the caret is in an item of a repeating section.
    pub fn is_in_item(&self) -> bool {
        let position = self.selection.range().start;
        let Some(story) = self.document.story(position.story) else {
            return false;
        };
        (0..=position.path.steps.len()).any(|depth| {
            let path = position.path.at_depth(depth);
            let block = story.block(&path).and_then(|block| block.wrap());
            let row = path.table().and_then(|(table, row, _)| {
                let table = story.table(&table)?;
                table.rows.get(row)?.wrap.as_ref()
            });
            Wrap::chain(block)
                .chain(Wrap::chain(row))
                .any(|wrap| is_item(&wrap.kind))
        })
    }

    /// Adds an item to a repeating section behind the one at the caret.
    pub fn repeat_item(&mut self) -> bool {
        let position = self.selection.range().start;
        let id = position.story;
        let Some(story) = self.document.story(id).cloned() else {
            return false;
        };
        if !self.can_edit_selection() {
            return false;
        }
        for depth in (0..=position.path.steps.len()).rev() {
            let path = position.path.at_depth(depth);
            let Some(blocks) = story.blocks_beside(&path) else {
                continue;
            };
            let at = path.index();
            let item = Wrap::chain(blocks[at].wrap()).find(|wrap| is_item(&wrap.kind));
            if let Some(item) = item.cloned() {
                let inside = |block: &&Arc<Block>| is_within(block.wrap(), &item);
                let first = at - blocks[..at].iter().rev().take_while(inside).count();
                let last = at + blocks[at + 1..].iter().take_while(inside).count();
                let mut rewrap = Rewrap {
                    old: &item,
                    new: Some(&item.kind),
                    known: FxHashMap::default(),
                };
                let copy: Vec<Arc<Block>> = blocks[first..=last]
                    .iter()
                    .map(|block| rewrap.block(block))
                    .collect();
                self.change(Action::Control, |editor| {
                    let behind = path.with_index(last + 1);
                    editor.replace_blocks(id, &behind, 0, copy);
                    if let Some(content) = editor.document.story(id) {
                        let path = content.nearest(&behind);
                        editor.selection = Selection::at(Position::new(id, path, 0));
                    }
                });
                return true;
            }
            // Rows of a table can be the items.
            let Some((table_path, row, _)) = path.table() else {
                continue;
            };
            let is_row = story.table(&table_path).is_some_and(|table| {
                Wrap::chain(table.rows[row].wrap.as_ref()).any(|wrap| is_item(&wrap.kind))
            });
            if is_row {
                return self.insert_rows(true);
            }
        }
        false
    }
}

fn is_item(kind: &WrapKind) -> bool {
    matches!(kind, WrapKind::Control(control)
        if matches!(control.kind, ControlKind::RepeatingItem))
}

/// The elements that all runs of a range are in.
fn common_wrap(paragraph: &Paragraph, range: &TextRange) -> Option<Arc<Wrap>> {
    let (from, to) = (range.start.offset as usize, range.end.offset as usize);
    let mut runs = paragraph
        .spans()
        .filter(|(start, run)| *start < to && start + run.length as usize > from)
        .map(|(_, run)| run);
    let first = runs.next()?.wrap.clone();
    let runs: Vec<&Run> = runs.collect();
    let common = Wrap::chain(first.as_ref())
        .find(|wrap| runs.iter().all(|run| is_within(run.wrap.as_ref(), wrap)))
        .cloned();
    // A tracked insertion stays around the single runs.
    wrap_without(common, &|kind| matches!(kind, WrapKind::Revision(_)))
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
