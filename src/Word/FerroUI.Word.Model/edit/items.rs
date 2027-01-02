//! The items of repeating sections: paragraphs, tables or rows that are there once for every
//! element of the data, or as often as the user wants.

use super::control::{controls_of, is_within, PlacedControl, Rewrap, Rewrapped};
use super::{Action, Editor, Selection};
use crate::content::*;
use crate::{DataBinding, Document, Path, Position, StoryId, Str};
use std::cell::Cell as Shared;
use std::sync::Arc;

/// Some of the blocks or rows of a section.
#[derive(Clone)]
enum Units {
    Blocks(Vec<Arc<Block>>),
    Rows(Vec<Arc<Row>>),
}

impl Units {
    fn rewrapped(&self, change: &dyn Fn(&Arc<Wrap>) -> Rewrapped) -> Self {
        let mut rewrap = Rewrap::new(change);
        match self {
            Self::Blocks(blocks) => {
                Self::Blocks(blocks.iter().map(|block| rewrap.block(block)).collect())
            }
            Self::Rows(rows) => Self::Rows(rows.iter().map(|row| rewrap.row(row)).collect()),
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Blocks(blocks) => blocks.len(),
            Self::Rows(rows) => rows.len(),
        }
    }

    fn append(&mut self, more: Self) {
        match (self, more) {
            (Self::Blocks(blocks), Self::Blocks(more)) => blocks.extend(more),
            (Self::Rows(rows), Self::Rows(more)) => rows.extend(more),
            _ => {}
        }
    }
}

/// A repeating section with its items.
struct Items {
    story: StoryId,
    /// The way to the first block of the section, or to the table that has the rows.
    path: Path,
    /// The first row, when the items are rows.
    row: Option<usize>,
    items: Vec<Units>,
    section: Arc<Wrap>,
    binding: Option<DataBinding>,
}

fn is_item(kind: &WrapKind) -> bool {
    matches!(kind, WrapKind::Control(control)
        if matches!(control.kind, ControlKind::RepeatingItem))
}

/// The path of an item without the number of it.
fn without_number(path: &str) -> &str {
    match path.rsplit_once('[') {
        Some((before, number)) if number.trim_end_matches(']').parse::<usize>().is_ok() => before,
        _ => path,
    }
}

/// The number of an item in the path of something in it, and what is behind it.
fn number_in<'p>(path: &'p str, section: &str) -> Option<(usize, &'p str)> {
    let rest = path.strip_prefix(section)?;
    match rest.strip_prefix('[') {
        Some(rest) => {
            let (number, rest) = rest.split_once(']')?;
            Some((number.parse().ok()?, rest))
        }
        None => rest.starts_with('/').then_some((1, rest)),
    }
}

impl Items {
    /// The path in the data that all items have before their numbers.
    fn data_path(&self) -> Option<&str> {
        self.binding
            .as_ref()
            .map(|binding| without_number(&binding.path))
    }

    /// The number that an item has in the data, by the first control in it that is bound.
    fn number(&self, item: usize) -> usize {
        let found = Shared::new(None);
        if let Some(section) = self.data_path() {
            self.items[item].rewrapped(&|wrap| {
                if Arc::ptr_eq(wrap, &self.section) {
                    return Rewrapped::Kept;
                }
                if let (None, WrapKind::Control(control)) = (found.get(), &wrap.kind) {
                    let binding = control.binding();
                    found.set(
                        binding.and_then(|binding| Some(number_in(&binding.path, section)?.0)),
                    );
                }
                Rewrapped::Same
            });
        }
        found.get().unwrap_or(item + 1)
    }

    /// An item whose controls are bound to the element with a number. As a copy it has elements
    /// of its own; the identifiers count from `id`.
    fn numbered(&self, item: usize, number: usize, id: Option<&Shared<i32>>) -> Units {
        let section = self.data_path();
        self.items[item].rewrapped(&|wrap| {
            if Arc::ptr_eq(wrap, &self.section) {
                return Rewrapped::Kept;
            }
            let WrapKind::Control(control) = &wrap.kind else {
                return match id {
                    Some(_) => Rewrapped::New(Box::new(wrap.kind.clone())),
                    None => Rewrapped::Same,
                };
            };
            let mut new = control.clone();
            if let (Some(mut binding), Some(section)) = (control.binding(), section) {
                if let Some((_, rest)) = number_in(&binding.path, section) {
                    let path: Str = format!("{section}[{number}]{rest}").into();
                    if path != binding.path {
                        binding.path = path;
                        new.set_binding(Some(&binding));
                    }
                }
            }
            match id {
                Some(id) => {
                    new.id = Some(id.get());
                    id.set(id.get().wrapping_add(1));
                }
                None if new == *control => return Rewrapped::Same,
                None => {}
            }
            Rewrapped::New(Box::new(WrapKind::Control(new)))
        })
    }
}

impl Document {
    /// The items of a repeating section.
    fn items(&self, placed: &PlacedControl) -> Option<Items> {
        if !matches!(placed.control.kind, ControlKind::RepeatingSection(_)) {
            return None;
        }
        let position = &placed.range.start;
        let story = self.story(position.story)?;
        let section = &placed.wrap;
        let item_of = |wrap: Option<&Arc<Wrap>>| {
            let inside = controls_of(wrap).take_while(|(wrap, _)| !Arc::ptr_eq(wrap, section));
            let items = inside.filter(|(wrap, _)| is_item(&wrap.kind));
            items.last().map(|(wrap, _)| Arc::as_ptr(wrap) as usize)
        };
        let mut found = Items {
            story: position.story,
            path: Path::default(),
            row: None,
            items: Vec::new(),
            section: section.clone(),
            binding: placed.control.binding(),
        };
        let add =
            |found: &mut Items, item: Option<usize>, last: &mut Option<usize>, unit: Units| {
                match found.items.last_mut() {
                    Some(known) if item.is_some() && item == *last => known.append(unit),
                    _ => found.items.push(unit),
                }
                *last = item;
            };
        let mut last = None;
        for depth in (0..=position.path.steps.len()).rev() {
            let path = position.path.at_depth(depth);
            let blocks = story.blocks_beside(&path)?;
            let at = path.index();
            let inside = |block: &&Arc<Block>| is_within(block.wrap(), section);
            if blocks.get(at).is_some_and(|block| inside(&block)) {
                for block in blocks[at..].iter().take_while(inside) {
                    let unit = Units::Blocks(vec![block.clone()]);
                    add(&mut found, item_of(block.wrap()), &mut last, unit);
                }
                found.path = path;
                return Some(found);
            }
            let Some((way, row, _)) = path.table() else {
                continue;
            };
            let rows = &story.table(&way)?.rows;
            let inside = |row: &&Arc<Row>| is_within(row.wrap.as_ref(), section);
            if rows.get(row).is_some_and(|row| inside(&row)) {
                for row in rows[row..].iter().take_while(inside) {
                    let unit = Units::Rows(vec![row.clone()]);
                    add(&mut found, item_of(row.wrap.as_ref()), &mut last, unit);
                }
                found.path = way;
                found.row = Some(row);
                return Some(found);
            }
        }
        None
    }
}

impl Editor {
    /// The section around the caret, and which of its items the caret is in.
    fn item_here(&self) -> Option<(Items, usize)> {
        let position = self.selection.range().start;
        let around = self.document.controls_at(&position);
        let section = around
            .iter()
            .find(|placed| matches!(placed.control.kind, ControlKind::RepeatingSection(_)))?;
        let items = self.document.items(section)?;
        let at = match items.row {
            Some(first) => {
                let step = position.path.steps.get(items.path.steps.len())?;
                (step.row as usize).checked_sub(first)?
            }
            None => {
                let path = position.path.at_depth(items.path.steps.len());
                path.index().checked_sub(items.path.index())?
            }
        };
        let mut count = 0;
        let item = items.items.iter().position(|item| {
            count += item.len();
            count > at
        })?;
        Some((items, item))
    }

    /// Whether the caret is in an item of a repeating section.
    pub fn is_in_item(&self) -> bool {
        self.item_here().is_some()
    }

    /// Whether the item at the caret can be deleted. One always stays.
    pub fn can_remove_item(&self) -> bool {
        self.item_here()
            .is_some_and(|(items, _)| items.items.len() > 1)
    }

    /// Puts other items into a section.
    fn put_items(&mut self, items: &Items, new: &[Units]) {
        let old: usize = items.items.iter().map(Units::len).sum();
        let Some((first, more)) = new.split_first() else {
            return;
        };
        let mut all = first.clone();
        for units in more {
            all.append(units.clone());
        }
        match (all, items.row) {
            (Units::Blocks(blocks), _) => {
                self.replace_blocks(items.story, &items.path, old, blocks);
            }
            (Units::Rows(rows), Some(row)) => {
                self.update_table(items.story, &items.path, |table| {
                    table.rows.splice(row..row + old, rows);
                });
            }
            (Units::Rows(_), None) => {}
        }
    }

    /// Adds an item to a repeating section behind the one at the caret. Its controls are empty.
    pub fn repeat_item(&mut self) -> bool {
        let Some((items, at)) = self.item_here() else {
            return false;
        };
        if !self.can_edit_selection() {
            return false;
        }
        let id = Shared::new(self.free_control());
        self.change(Action::Control, |editor| {
            let mut new = items.items.clone();
            new.insert(at + 1, items.numbered(at, items.number(at), Some(&id)));
            editor.put_items(&items, &new);
            let before: usize = new[..=at].iter().map(Units::len).sum();
            let (from, to) = (before, before + new[at + 1].len() - 1);
            let path_of = |unit: usize| match items.row {
                Some(row) => items.path.inside(row + unit, 0, 0),
                None => items.path.with_index(items.path.index() + unit),
            };
            let Some(story) = editor.document.story(items.story) else {
                return;
            };
            let last = match items.row {
                Some(row) => story.table(&items.path).and_then(|table| {
                    let cells = &table.rows.get(row + to)?.cells;
                    let cell = cells.len().checked_sub(1)?;
                    let block = cells[cell].blocks.len().checked_sub(1)?;
                    story.last_in(&items.path.inside(row + to, cell, block))
                }),
                None => story.last_in(&path_of(to)),
            };
            let (Some(first), Some(last)) = (story.first_in(&path_of(from)), last) else {
                return;
            };
            let controls = editor.document.controls_between(items.story, &first, &last);
            editor.selection = Selection::at(Position::new(items.story, first.clone(), 0));
            let has_others = |placed: &PlacedControl| {
                let other = |other: &PlacedControl| {
                    !other.is_same(placed)
                        && other.range.start >= placed.range.start
                        && other.range.end <= placed.range.end
                };
                controls.iter().filter(|one| other(one)).count() > 0
            };
            let inside = controls.iter().filter(|placed| {
                placed.range.start.path >= first
                    && placed.range.end.path <= last
                    && !has_others(placed)
            });
            for placed in inside.rev() {
                editor.empty_for_new(placed);
            }
        });
        true
    }

    /// Takes what was typed or chosen in a control away.
    fn empty_for_new(&mut self, placed: &PlacedControl) {
        match &placed.control.kind {
            ControlKind::CheckBox(check) if check.checked => {
                let check = ControlCheck {
                    checked: false,
                    ..check.clone()
                };
                self.in_place(placed, |editor| editor.put_check(placed, check));
            }
            ControlKind::Any
            | ControlKind::RichText
            | ControlKind::Text { .. }
            | ControlKind::ComboBox(_)
            | ControlKind::DropDown(_)
            | ControlKind::Date(_)
                if !placed.control.shows_placeholder =>
            {
                self.in_place(placed, |editor| editor.fill_control(placed, "", |_| {}));
            }
            _ => {}
        }
    }

    /// Takes the item at the caret out of its section, unless it is the only one.
    pub fn remove_item(&mut self) -> bool {
        let Some((items, at)) = self.item_here() else {
            return false;
        };
        if items.items.len() < 2 || !self.can_edit_selection() {
            return false;
        }
        self.change(Action::Control, |editor| {
            let mut new = items.items.clone();
            new.remove(at);
            let before: usize = new[..at.min(new.len() - 1)].iter().map(Units::len).sum();
            editor.put_items(&items, &new);
            let path = match items.row {
                Some(row) => items.path.inside(row + before, 0, 0),
                None => items.path.with_index(items.path.index() + before),
            };
            let story = editor.document.story(items.story);
            if let Some(path) = story.and_then(|story| story.first_in(&path)) {
                editor.selection = Selection::at(Position::new(items.story, path, 0));
            }
        });
        true
    }

    /// Gives the data of a section an element for every item, in their order. Returns whether
    /// something was not so.
    pub(super) fn store_items(&mut self, placed: &PlacedControl) -> bool {
        let Some(items) = self.document.items(placed) else {
            return false;
        };
        let Some((part, nodes)) = self.nodes_of(&items) else {
            return false;
        };
        let count = items.items.len();
        let numbers: Vec<usize> = (0..count).map(|item| items.number(item)).collect();
        if numbers.iter().copied().eq(1..=count) && nodes.len() == count {
            return false;
        }
        let order: Vec<usize> = numbers
            .iter()
            .map(|number| number.saturating_sub(1).min(nodes.len() - 1))
            .collect();
        self.document.arrange_data(part, &nodes, &order);
        let new: Vec<Units> = (0..count)
            .map(|item| items.numbered(item, item + 1, None))
            .collect();
        self.put_items(&items, &new);
        true
    }

    /// Gives a section an item for every element of its data. Returns whether there were more or
    /// fewer.
    pub(super) fn show_items(&mut self, placed: &PlacedControl) -> bool {
        let Some(items) = self.document.items(placed) else {
            return false;
        };
        let Some((_, nodes)) = self.nodes_of(&items) else {
            return false;
        };
        let count = items.items.len();
        if nodes.len() == count {
            return false;
        }
        let id = Shared::new(self.free_control());
        let new: Vec<Units> = (0..nodes.len())
            .map(|item| {
                let is_copy = item >= count;
                items.numbered(item.min(count - 1), item + 1, is_copy.then_some(&id))
            })
            .collect();
        self.put_items(&items, &new);
        true
    }

    /// The elements of the data that a section has an item for.
    fn nodes_of(&self, items: &Items) -> Option<(usize, Vec<crate::binding::DataNode>)> {
        let mut binding = items.binding.clone()?;
        binding.path = without_number(&binding.path).into();
        let (part, nodes) = self.document.data_items(&binding)?;
        (!nodes.is_empty() && !items.items.is_empty()).then_some((part, nodes))
    }
}
