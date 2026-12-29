//! The styles of a control theme as data.
//!
//! The markup compiler writes a control theme as a table: its setters, and its nested styles with their selectors as
//! steps ([`SelectorStep`]) and their setters. The theme keeps the table and makes an object of a part of it when somebody
//! needs that part: the style engine the setters of the theme and of each nested style that matches an element, by the
//! steps (`engine::table`), and who reads the nested styles of the theme all of them, with their selectors. A nested style
//! has one object for as long as the theme lives, whoever has it made first, so what the engine made rules of is what an
//! application finds and changes.
//!
//! A style that was read as an object can be changed in every way: from then on the engine asks the objects
//! ([`Rows::is_read`]).

use super::engine::compile::{Matched, Open};
use super::engine::table::{evaluate, last_compound, split, First, NestedIn};
use super::style_base::{Found, StyleSource};
use super::{ControlTheme, IStyle, Selector, SelectorMatchResult, Setter, SetterBase, Style, StyleBase};
use crate::{BoxedValue, FerroProperty, Ref, StyledElement, TypeIdentity};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The definition of a registered property, as generated code names it: one function per property and generated file,
/// shared by its tables.
pub type PropertyFn = fn() -> &'static FerroProperty;

/// One step of a selector chain: the call of `Selectors` that builds it, with the selector so far as its previous
/// selector.
#[derive(Clone, Copy)]
pub enum SelectorStep {
    /// `Selectors::nesting(previous)` (`^`).
    Nesting,
    /// `Selectors::class(previous, name)` (`.name`, `:pseudo-class`).
    Class(&'static str),
    /// `Selectors::name(previous, name)` (`#name`).
    Name(&'static str),
    /// `Selectors::template(previous)` (`/template/`).
    Template,
    /// `Selectors::child(previous)` (`>`).
    Child,
    /// `Selectors::descendant(previous)` (a space).
    Descendant,
    /// `Selectors::of_type_identity(previous, identity)`: exactly the class.
    OfType(&'static TypeIdentity),
    /// `Selectors::is_type_identity(previous, identity)` (`:is(Type)`): the class or a derived
    /// one.
    Is(&'static TypeIdentity),
    /// `Selectors::nth_child(previous, step, offset)`.
    NthChild(i32, i32),
    /// `Selectors::nth_last_child(previous, step, offset)`.
    NthLastChild(i32, i32),
    /// `Selectors::not(previous, argument)`, the argument built after the selector so far.
    Not { argument: &'static [SelectorStep] },
    /// `Selectors::or([..])` of the alternatives, built in order. It starts a chain: generated
    /// code calls it without a previous selector.
    Or { alternatives: &'static [&'static [SelectorStep]] },
    /// `Selectors::property_equals_untyped(previous, property, value)`, the property before the
    /// value.
    PropertyEquals { property: PropertyFn, value: fn() -> BoxedValue },
}

/// The members of a style in a table.
pub trait StyleData {
    /// Gives each setter of the style in its order, made now; `None` for one whose value needs the place the theme was
    /// loaded at, which was made then ([`StyleTable::add_setter`]).
    fn setters(&'static self, add: &mut dyn FnMut(Option<Rc<Setter>>));
    /// The selector of the steps.
    fn selector(&self, steps: &'static [SelectorStep]) -> Option<Selector>;
}

/// A style of a table.
#[derive(Clone, Copy)]
pub struct StyleRow {
    pub data: &'static dyn StyleData,
    /// Its selector, no steps for none.
    pub steps: &'static [SelectorStep],
    /// The number of the style it is nested in.
    pub parent: u32,
    pub has_setters: bool,
}

/// A row as the table keeps it.
#[derive(Clone, Copy)]
struct Row {
    data: &'static dyn StyleData,
    steps: &'static [SelectorStep],
    parent: u32,
    /// Where the last compound of the selector begins: what it asks of an element first.
    last: u16,
    has_setters: bool,
}

impl Row {
    fn new(row: StyleRow) -> Self {
        Self { data: row.data, steps: row.steps, parent: row.parent, last: last_compound(row.steps) as u16, has_setters: row.has_setters }
    }
}

/// The styles of a table: the theme, then those nested in it in their order, each before those nested in itself.
pub(super) struct Rows {
    rows: RefCell<Vec<Row>>,
    /// The setters that were made when the theme was loaded, by their style and in their order.
    made: RefCell<Vec<(u32, Rc<Setter>)>>,
    /// Somebody has the nested styles as objects, or changed the selector of one.
    is_read: Cell<bool>,
}

impl Rows {
    /// The selector of a nested style and the style it is nested in; `None` for the theme.
    pub fn nested(&self, row: u32) -> Option<(&'static [SelectorStep], u32)> {
        let nested = self.row(row);
        (row != 0).then_some((nested.steps, nested.parent))
    }

    fn row(&self, row: u32) -> Row {
        self.rows.borrow()[row as usize]
    }

    /// The numbers of the styles nested in a style, without those nested in them.
    fn nested_in(&self, row: u32) -> impl Iterator<Item = u32> + '_ {
        (1..self.rows.borrow().len() as u32).filter(move |nested| self.row(*nested).parent == row)
    }
}

/// Where a style of a table has its setters, its selector and its nested styles from.
struct TableStyle {
    rows: Rc<Rows>,
    row: u32,
    /// The styles nested in it that have an object, by their numbers.
    nested: RefCell<Vec<(Ref<Style>, Rc<TableStyle>)>>,
}

impl TableStyle {
    /// The object of a style nested in `style`, which this is the source of, at any depth.
    fn object(&self, style: &StyleBase, row: u32) -> Ref<Style> {
        let parent = self.rows.row(row).parent;
        if parent != self.row {
            let above = self.object(style, parent);
            let source = self.known(parent).expect("the style was made").1;
            return source.object(&above, row);
        }
        if let Some((known, _)) = self.known(row) {
            return known;
        }
        let source = Rc::new(TableStyle { rows: self.rows.clone(), row, nested: RefCell::default() });
        let made = Style::of_table(source.clone(), style);
        let mut nested = self.nested.borrow_mut();
        let place = nested.partition_point(|(_, known)| known.row < row);
        nested.insert(place, (made.clone(), source));
        made
    }

    fn known(&self, row: u32) -> Option<(Ref<Style>, Rc<TableStyle>)> {
        // The styles nested in one have the numbers between it and the next beside it.
        let nested = self.nested.borrow();
        let (style, source) = &nested[nested.partition_point(|(_, known)| known.row <= row).checked_sub(1)?];
        if source.row == row {
            return Some((style.clone(), source.clone()));
        }
        source.known(row)
    }
}

impl StyleSource for TableStyle {
    fn load(&self, style: &StyleBase) {
        let mut made = self.rows.made.borrow().iter().filter(|(row, _)| *row == self.row).map(|(_, setter)| setter.clone()).collect::<Vec<_>>().into_iter();
        let mut setters: Vec<Rc<dyn SetterBase>> = Vec::new();
        self.rows.row(self.row).data.setters(&mut |setter| {
            setters.extend(setter.or_else(|| made.next()).map(|setter| setter as Rc<dyn SetterBase>));
        });
        style.begin_setters(setters);
    }

    fn has_setters(&self) -> bool {
        self.rows.row(self.row).has_setters
    }

    fn stays(&self) -> bool {
        true
    }

    fn has_nested(&self) -> bool {
        // The first one follows the style that it is nested in.
        self.rows.rows.borrow().get(self.row as usize + 1).is_some_and(|next| next.parent == self.row)
    }

    fn nested(&self, style: &StyleBase) -> Vec<Rc<dyn IStyle>> {
        self.rows.is_read.set(true);
        let object = |row| {
            let nested = self.object(style, row);
            // The collection sorts them by what their selectors ask for.
            nested.selector();
            nested.into()
        };
        self.rows.nested_in(self.row).map(object).collect()
    }

    fn made(&self, visit: &mut dyn FnMut(&Ref<Style>)) {
        self.nested.borrow().iter().for_each(|(style, _)| visit(style));
    }

    fn selector(&self) -> Option<Selector> {
        let row = self.rows.row(self.row);
        row.data.selector(row.steps)
    }

    fn selector_changed(&self) {
        self.rows.is_read.set(true);
    }

    fn matching(&self, theme: &ControlTheme, element: &StyledElement, found: &mut Found<'_>) -> Option<Result<(), Open>> {
        if self.rows.is_read.get() {
            return None;
        }
        let mut first = First::new(theme, element);
        for (at, row) in self.rows.rows.borrow().iter().enumerate().skip(1).filter(|(_, row)| row.has_setters) {
            if first.rules_out(row.steps, row.last as usize, row.parent) {
                debug_assert!(first.is_right(row.steps, NestedIn { theme, rows: &self.rows, row: row.parent }));
                continue;
            }
            #[cfg(test)]
            super::engine::table::WALKED.set(super::engine::table::WALKED.get() + 1);
            let matched = evaluate(row.steps, element, false, NestedIn { theme, rows: &self.rows, row: row.parent });
            if matched.as_ref().is_ok_and(|(result, _)| *result < SelectorMatchResult::Sometimes) {
                continue;
            }
            let matched = match matched {
                Ok((_, when)) => Matched::When(when),
                // It asks what a property is, or for more, where its selector is built.
                Err(Open) => match split(row.steps, element, NestedIn { theme, rows: &self.rows, row: row.parent }) {
                    Ok(None) => continue,
                    Ok(Some(split)) => Matched::Split(split),
                    Err(Open) => Matched::Open,
                },
            };
            let style = self.object(theme, at as u32);
            let can_share = !matches!(row.steps.last(), Some(SelectorStep::Or { .. }));
            if let Err(open) = found(&style, matched, can_share) {
                return Some(Err(open));
            }
        }
        Some(Ok(()))
    }
}

#[cfg(test)]
#[path = "style_table_tests.rs"]
mod tests;

/// A table that a control theme has its styles from.
pub struct StyleTable(Rc<TableStyle>);

impl StyleTable {
    /// Gives `theme` a table with the setters of `data`. The nested styles are added next ([`nest`](Self::nest)).
    pub fn new(theme: &Ref<ControlTheme>, data: &'static dyn StyleData, has_setters: bool) -> Self {
        let rows = vec![Row::new(StyleRow { data, steps: &[], parent: 0, has_setters })];
        let rows = Rc::new(Rows { rows: RefCell::new(rows), made: RefCell::default(), is_read: Cell::new(false) });
        let table = Rc::new(TableStyle { rows, row: 0, nested: RefCell::default() });
        theme.set_source(table.clone());
        Self(table)
    }

    /// Adds a nested style, after the one it is nested in, and gives its number. The number of the theme is 0.
    pub fn nest(&self, row: StyleRow) -> u32 {
        let mut rows = self.0.rows.rows.borrow_mut();
        rows.push(Row::new(row));
        rows.len() as u32 - 1
    }

    /// The object of a nested style, by its number.
    pub fn style(&self, theme: &Ref<ControlTheme>, number: u32) -> Ref<Style> {
        self.0.object(theme, number)
    }

    /// Adds a setter whose value was made while the theme is loaded: the next of the style that `StyleData::setters`
    /// gives nothing for.
    pub fn add_setter(&self, number: u32, setter: Rc<Setter>) {
        self.0.rows.made.borrow_mut().push((number, setter));
    }
}
