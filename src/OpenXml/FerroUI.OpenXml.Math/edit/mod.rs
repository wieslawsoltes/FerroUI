//! Changes of equations at a caret or a selection.
//!
//! Every change gives the place where the caret or the selection is after it. A change that
//! would put arguments deeper into each other than [`MAX_DEPTH`] does nothing.

mod grid;
mod template;
mod typing;

pub use template::Template;

use crate::model::*;
use crate::position::{is_mark, Position, Selection};
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

impl Math {
    /// The argument a position is in, and the offset as far as there is content.
    fn place(&self, position: &Position) -> Position {
        self.nearest(position)
    }

    /// The look that new text gets at a position: that of the text before it, or behind it at
    /// the start, or of the object it is in.
    fn look_at(&self, position: &Position) -> Run {
        let mut look = Run::default();
        let Some(argument) = self.argument(position) else {
            return look;
        };
        let is_name = position.outside().is_some_and(|(outer, number)| {
            self.object(&outer)
                .is_some_and(|object| object.kind.role(number) == Role::Name)
        });
        let before = position
            .offset
            .checked_sub(1)
            .and_then(|offset| argument.item_at(offset));
        let behind = argument.item_at(position.offset);
        let found = before.or(behind).map(|(index, _)| &argument.items[index]);
        match found {
            Some(Item::Run(run)) => {
                let is_inside = before.is_some()
                    && before.map(|(index, _)| index) == behind.map(|(index, _)| index);
                let own = &run.properties;
                // An upright letter or a literal sign alone says nothing of the next one.
                let is_upright = own.style == Some(LetterStyle::Plain) && !is_name;
                look.format = run.format.clone();
                if is_inside || own.is_normal || !is_upright && !own.is_literal {
                    look.properties = RunProperties {
                        line_break: None,
                        align: false,
                        ..own.clone()
                    };
                }
            }
            Some(Item::Object(object)) => look.format = run_format(object.control.as_deref()),
            _ => {
                let outer = position
                    .outside()
                    .and_then(|(outer, _)| self.object(&outer));
                let control = argument
                    .control
                    .as_deref()
                    .or(outer.and_then(|object| object.control.as_deref()));
                look.format = run_format(control);
            }
        }
        if is_name && look.properties == RunProperties::default() {
            look.properties.style = Some(LetterStyle::Plain);
        }
        look
    }

    /// Puts items in the place of a selection, and gives the place behind them.
    pub fn insert_items(&mut self, selection: &Selection, items: Vec<Item>) -> Position {
        let depth = items
            .iter()
            .filter_map(Item::object)
            .flat_map(|object| &object.arguments)
            .map(Argument::depth)
            .max();
        if selection.range().start.path.len() + 1 + depth.unwrap_or(0) > MAX_DEPTH {
            return self.place(&selection.focus);
        }
        let at = self.delete(selection);
        let length: usize = items.iter().map(Item::length).sum();
        if let Some(argument) = self.argument_mut(&at) {
            let index = argument.split_at(at.offset);
            argument.items.splice(index..index, items);
            argument.join();
        }
        at.at(at.offset + length)
    }

    /// Puts text in the place of a selection. It gets the look of the text around it, and is
    /// not built up.
    pub fn insert_text(&mut self, selection: &Selection, text: &str) -> Position {
        let text: String = text
            .chars()
            .filter(|character| !character.is_control())
            .collect();
        let at = self.delete(selection);
        let look = self.look_at(&at);
        self.insert_items(&at.into(), vec![Run { text, ..look }.into()])
    }

    /// What a selection covers, for the clipboard.
    pub fn copy(&self, selection: &Selection) -> Argument {
        let range = selection.range();
        let items = self
            .argument(&range.start)
            .map(|argument| argument.slice(range.start.offset, range.end));
        items.unwrap_or_default().into()
    }

    /// Deletes what a selection covers.
    pub fn delete(&mut self, selection: &Selection) -> Position {
        let range = selection.range();
        let at = self.place(&range.start);
        if range.is_empty() {
            return self.place(&selection.focus);
        }
        if let Some(argument) = self.argument_mut(&at) {
            // The start comes first, as a cut moves the index of what is behind it.
            let start = argument.split_at(range.start.offset);
            let end = argument.split_at(range.end);
            let behind = argument.items.split_off(end);
            let covered = argument.items.split_off(start);
            // Marks of the document such as bookmarks are not seen and stay.
            argument.items.extend(
                covered
                    .into_iter()
                    .filter(|item| item.length() == 0 && !matches!(item, Item::Run(_))),
            );
            argument.items.extend(behind);
            argument.join();
        }
        at
    }

    /// Deletes what the key Backspace does: the selection, or the character before the caret. An
    /// object with content is selected first, so that it takes a second key to lose it.
    pub fn delete_before(&mut self, selection: &Selection) -> Selection {
        if !selection.is_empty() {
            return self.delete(selection).into();
        }
        let at = self.place(&selection.focus);
        let Some(argument) = self.argument(&at) else {
            return at.into();
        };
        if at.offset == 0 {
            return self.delete_at_start(&at);
        }
        if let Some(object) = argument.object_at(at.offset - 1) {
            let whole = Selection {
                anchor: at.at(at.offset - 1),
                focus: at,
            };
            return if is_blank(object) {
                self.delete(&whole).into()
            } else {
                whole
            };
        }
        let mut start = at.offset - 1;
        while start > 0 && argument.character_at(start).is_some_and(is_mark) {
            start -= 1;
        }
        self.delete(&Selection {
            anchor: at.at(start),
            focus: at,
        })
        .into()
    }

    /// Deletes what the key Delete does: the selection, or the character behind the caret.
    pub fn delete_behind(&mut self, selection: &Selection) -> Selection {
        if !selection.is_empty() {
            return self.delete(selection).into();
        }
        let at = self.place(&selection.focus);
        let Some(argument) = self.argument(&at) else {
            return at.into();
        };
        if at.offset >= argument.length() {
            let is_last = at.path.is_empty() && at.equation + 1 >= self.equations.len();
            return match self.next(&at) {
                Some(next) if at.path.is_empty() && !is_last => {
                    self.join_equations(next.equation);
                    at.into()
                }
                Some(next) => next.into(),
                None => at.into(),
            };
        }
        if let Some(object) = argument.object_at(at.offset) {
            let whole = Selection {
                anchor: at.clone(),
                focus: at.at(at.offset + 1),
            };
            return if is_blank(object) {
                self.delete(&whole).into()
            } else {
                whole
            };
        }
        let mut end = at.offset + 1;
        while argument.character_at(end).is_some_and(is_mark) {
            end += 1;
        }
        self.delete(&Selection {
            anchor: at.at(end),
            focus: at,
        })
        .into()
    }

    /// Backspace at the start of an argument.
    fn delete_at_start(&mut self, at: &Position) -> Selection {
        let Some((outer, number)) = at.outside() else {
            let Some(before) = at.equation.checked_sub(1) else {
                return at.clone().into();
            };
            let end = self.equations.get(before).map_or(0, Argument::length);
            self.join_equations(at.equation);
            return Position::new(before, end).into();
        };
        let Some(object) = self.object(&outer) else {
            return at.clone().into();
        };
        if is_blank(object) {
            return self
                .delete(&Selection {
                    anchor: outer.clone(),
                    focus: outer.at(outer.offset + 1),
                })
                .into();
        }
        let is_empty = object.arguments.get(number).is_none_or(Argument::is_empty);
        if is_empty {
            if let Some(items) = self
                .object_mut(&outer)
                .and_then(|object| without_part(object, number))
            {
                let length: usize = items.iter().map(Item::length).sum();
                let whole = Selection {
                    anchor: outer.clone(),
                    focus: outer.at(outer.offset + 1),
                };
                self.insert_items(&whole, items);
                return outer.at(outer.offset + length).into();
            }
        }
        match self.previous(at) {
            // At the first argument the object is selected.
            Some(before) if before == outer => Selection {
                focus: outer.at(outer.offset + 1),
                anchor: outer,
            },
            Some(before) => self.nearest(&before).into(),
            None => at.clone().into(),
        }
    }

    /// Puts an equation behind the one before it.
    fn join_equations(&mut self, equation: usize) {
        if equation == 0 || equation >= self.equations.len() {
            return;
        }
        let next = self.equations.remove(equation);
        let before = &mut self.equations[equation - 1];
        before.items.extend(next.items);
        before.join();
    }

    /// Divides an equation on a line of its own into two at a position outside of any object.
    /// `None` for another position, and for an equation in the text.
    pub fn split_equation(&mut self, position: &Position) -> Option<Position> {
        if !self.is_display || !position.path.is_empty() {
            return None;
        }
        let equation = self.equations.get_mut(position.equation)?;
        let index = equation.split_at(position.offset);
        let items = equation.items.split_off(index);
        let next = Argument {
            items,
            size: equation.size,
            control: equation.control.clone(),
        };
        self.equations.insert(position.equation + 1, next);
        Some(Position::new(position.equation + 1, 0))
    }

    /// Makes a line begin at a position, or takes the break there away. Word has breaks before
    /// operators only, and outside of objects. Gives whether there is something to break at.
    pub fn set_line_break(&mut self, position: &Position, line_break: Option<Break>) -> bool {
        let Some(argument) = self.argument_mut(position) else {
            return false;
        };
        let index = argument.split_at(position.offset);
        match argument.items.get_mut(index) {
            Some(Item::Run(run)) => {
                run.properties.line_break = line_break;
                argument.join();
                true
            }
            Some(Item::Object(object)) => match &mut object.kind {
                Kind::Box(properties) => {
                    properties.line_break = line_break;
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// Calls `change` for all runs that a selection covers, with those inside of objects.
    pub fn change_runs(&mut self, selection: &Selection, change: &mut dyn FnMut(&mut Run)) {
        self.change_items(selection, &mut |item| match item {
            Item::Run(run) => change(run),
            Item::Object(object) => {
                for argument in &mut object.arguments {
                    argument.visit_mut(&mut |argument| {
                        for item in &mut argument.items {
                            if let Item::Run(run) = item {
                                change(run);
                            }
                        }
                    });
                }
            }
            Item::Other(_) => {}
        });
    }

    fn change_items(&mut self, selection: &Selection, change: &mut dyn FnMut(&mut Item)) {
        let range = selection.range();
        if range.is_empty() {
            return;
        }
        if let Some(argument) = self.argument_mut(&range.start) {
            let start = argument.split_at(range.start.offset);
            let end = argument.split_at(range.end);
            argument.items[start..end].iter_mut().for_each(change);
            argument.join();
        }
    }

    /// Gives letters an alphabet and a style.
    pub fn set_style(
        &mut self,
        selection: &Selection,
        alphabet: Option<Alphabet>,
        style: Option<LetterStyle>,
    ) {
        self.change_runs(selection, &mut |run| {
            (run.properties.alphabet, run.properties.style) = (alphabet, style);
        });
    }

    /// Makes runs text that is no mathematics, or mathematics again.
    pub fn set_normal_text(&mut self, selection: &Selection, is_normal: bool) {
        self.change_runs(selection, &mut |run| run.properties.is_normal = is_normal);
    }

    /// Changes the formatting of the document for all that a selection covers: the properties of
    /// runs (`w:rPr`, `a:rPr`), and those of what objects draw themselves.
    pub fn change_formats(
        &mut self,
        selection: &Selection,
        change: &mut dyn FnMut(Option<&Element>) -> Option<Element>,
    ) {
        self.change_items(selection, &mut |item| match item {
            Item::Run(run) => run.format = change(run.format.as_deref()).map(Arc::new),
            Item::Object(object) => change_object(object, change),
            Item::Other(_) => {}
        });
    }
}

fn change_object(
    object: &mut MathObject,
    change: &mut dyn FnMut(Option<&Element>) -> Option<Element>,
) {
    let format = change(
        object
            .control
            .as_deref()
            .and_then(|control| control.child_local("rPr")),
    );
    object.control = format.as_ref().map(control_with);
    for argument in &mut object.arguments {
        for item in &mut argument.items {
            match item {
                Item::Run(run) => run.format = change(run.format.as_deref()).map(Arc::new),
                Item::Object(object) => change_object(object, change),
                Item::Other(_) => {}
            }
        }
    }
}

/// The properties of a run in `m:ctrlPr`.
fn run_format(control: Option<&Element>) -> Option<Arc<Element>> {
    control?
        .child_local("rPr")
        .map(|format| Arc::new(format.clone()))
}

/// `m:ctrlPr` with the properties of a run.
fn control_with(format: &Element) -> Arc<Element> {
    let mut control = Element::new(Ns::M, "ctrlPr");
    control.push(format.clone());
    Arc::new(control)
}

/// Whether all arguments of an object are empty.
fn is_blank(object: &MathObject) -> bool {
    object.arguments.iter().all(Argument::is_empty)
}

/// Takes an argument away from an object that can be without it. Gives what is in the place of
/// the object then. `None` when the object needs the argument.
fn without_part(object: &mut MathObject, number: usize) -> Option<Vec<Item>> {
    let with = |kind: Kind, arguments: Vec<Argument>, control: Option<Arc<Element>>| {
        Some(vec![MathObject {
            control,
            ..MathObject::new(kind, arguments)
        }
        .into()])
    };
    let control = object.control.clone();
    let mut take = |number: usize| {
        object
            .arguments
            .get_mut(number)
            .map(std::mem::take)
            .unwrap_or_default()
    };
    match (&object.kind, number) {
        (Kind::Superscript | Kind::Subscript | Kind::LowerLimit | Kind::UpperLimit, 1) => {
            Some(take(0).items)
        }
        (Kind::SubSuperscript(_), 1) => with(Kind::Superscript, vec![take(0), take(2)], control),
        (Kind::SubSuperscript(_), 2) => with(Kind::Subscript, vec![take(0), take(1)], control),
        (Kind::Radical(_), 0) => with(
            Kind::Radical(RadicalProperties {
                hide_degree: Some(true),
            }),
            vec![Argument::default(), take(1)],
            control,
        ),
        (Kind::Nary(properties), 0 | 1) => {
            let mut properties = properties.clone();
            if number == 0 {
                properties.hide_lower = Some(true);
            } else {
                properties.hide_upper = Some(true);
            }
            with(
                Kind::Nary(properties),
                vec![take(0), take(1), take(2)],
                control,
            )
        }
        (Kind::Delimiter(_) | Kind::EquationArray(_), _) if object.arguments.len() > 1 => {
            let mut rest = object.clone();
            rest.arguments.remove(number);
            Some(vec![rest.into()])
        }
        _ => None,
    }
}
