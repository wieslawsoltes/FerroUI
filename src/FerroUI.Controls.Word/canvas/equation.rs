//! Editing inside of equations. The equation with the caret is held here, with its own caret
//! and selection; each change of it is put into the document at once. Meanwhile the caret of
//! the document stands in front of the equation.

use super::pointer::Keys;
use super::{Motion, WordCanvas};
use crate::characters;
use crate::commands::WordCommand;
use crate::look::Kept;
use crate::session::{SessionChange, WordSession};
use crate::typing;
use ferroui_base::input::{Key, KeyEventArgs, KeyModifiers};
use ferroui_base::{Point, Rect};
use ferroui_openxml::{Element, Ns};
use ferroui_word_layout::equations::{
    Alphabet, Argument, Item, Justification as Side, LetterStyle, Math, Position as Place, Run,
    Selection as Part, Template,
};
use ferroui_word_layout::{Caret, EquationHit, EquationPlace, Patch};
use ferroui_word_model::edit::{Action, Editor, Fragment, Selection};
use ferroui_word_model::{Document, FontRef, Position, RunProps};
use std::sync::Arc;

/// The font that equations ask for.
const FONT: &str = "Cambria Math";

/// The equation that is edited.
#[derive(Clone)]
pub(super) struct EquationEdit {
    /// In front of the character that stands for it.
    at: Position,
    element: Arc<Element>,
    math: Math,
    part: Part,
    /// Where the caret is kept while it goes up and down.
    goal: Option<f64>,
}

/// All of each equation.
fn wholes(math: &Math) -> Vec<Part> {
    let whole = |(equation, argument): (usize, &Argument)| Part {
        anchor: Place::new(equation, 0),
        focus: Place::new(equation, argument.length()),
    };
    math.equations.iter().enumerate().map(whole).collect()
}

/// How many objects are in equations.
fn objects(math: &Math) -> usize {
    let mut count = 0;
    for equation in &math.equations {
        equation.visit(&mut |argument| {
            count += argument.items.iter().filter_map(Item::object).count();
        });
    }
    count
}

/// Gives the text of an equation that has no font the one for equations.
fn with_fonts(math: &mut Math, document: &Document) {
    let mut plain: Option<Option<Element>> = None;
    for part in wholes(math) {
        math.change_formats(&part, &mut |known| {
            if known.is_some_and(|known| known.child(Ns::W, "rFonts").is_some()) {
                return known.cloned();
            }
            let Some(known) = known else {
                let make = || font_of(RunProps::default(), document);
                return plain.get_or_insert_with(make).clone();
            };
            font_of(RunProps::read(known), document)
        });
    }
}

fn font_of(mut props: RunProps, document: &Document) -> Option<Element> {
    let font = Some(FontRef::Name(FONT.into()));
    props.font_ascii.clone_from(&font);
    props.font_high_ansi = font;
    props.to_element(document)
}

/// The equation that a selection of the document has, when it has nothing else.
fn selected(editor: &Editor) -> Option<Position> {
    let range = editor.selection().range();
    let is_one = range.start.path == range.end.path
        && range.end.offset == range.start.offset.checked_add(1)?;
    (is_one && editor.document().equation_at(&range.start).is_some()).then_some(range.start)
}

impl WordCanvas {
    /// Whether the caret is in an equation.
    pub fn is_in_equation(&self) -> bool {
        self.equation.borrow().is_some()
    }

    /// The equation with the caret, and what of it is selected.
    pub fn equation(&self) -> Option<(Math, Part)> {
        let edit = self.equation.borrow();
        edit.as_ref()
            .map(|edit| (edit.math.clone(), edit.part.clone()))
    }

    /// Puts the caret into the equation behind a position.
    pub fn enter_equation(&self, at: &Position, part: Part) -> bool {
        if self.is_read_only() {
            return false;
        }
        let element = self.read(|editor| {
            let equation = editor.document().equation_at(at)?;
            Some(equation.element.clone())
        });
        let Some(element) = element.flatten() else {
            return false;
        };
        let math = Math::read(&element);
        let part = Part {
            anchor: math.nearest(&part.anchor),
            focus: math.nearest(&part.focus),
        };
        *self.equation.borrow_mut() = Some(EquationEdit {
            at: at.clone(),
            element,
            math,
            part,
            goal: None,
        });
        self.edit(|editor| editor.set_caret(at.clone()));
        self.equation_changed();
        true
    }

    /// Puts the caret into an equation beside it, when there is one.
    pub(super) fn enter_beside(&self, from: &Position, forward: bool) -> bool {
        let Some(at) = self.equation_beside(from, forward) else {
            return false;
        };
        let edge = self.read(|editor| {
            let math = Math::read(&editor.document().equation_at(&at)?.element);
            Some(if forward { math.start() } else { math.end() })
        });
        edge.flatten()
            .is_some_and(|edge| self.enter_equation(&at, edge.into()))
    }

    fn equation_beside(&self, from: &Position, forward: bool) -> Option<Position> {
        let at = if forward {
            from.clone()
        } else {
            from.with_offset((from.offset as usize).checked_sub(1)?)
        };
        self.read(|editor| editor.document().equation_at(&at).is_some())
            .unwrap_or(false)
            .then_some(at)
    }

    /// Selects an equation beside the caret, which a second key for deleting takes away.
    pub(super) fn select_equation_beside(&self, forward: bool) -> bool {
        let caret = self.read(|editor| {
            let selection = editor.selection();
            selection.is_caret().then(|| selection.focus.clone())
        });
        let at = caret
            .flatten()
            .and_then(|from| self.equation_beside(&from, forward));
        let Some(at) = at else {
            return false;
        };
        let end = at.with_offset(at.offset as usize + 1);
        self.edit(|editor| editor.select(Selection::new(at, end)));
        true
    }

    /// Lets go of the equation, and puts the caret in front of it or behind it.
    pub fn leave_equation(&self, behind: bool) -> bool {
        let Some(edit) = self.equation.take() else {
            return false;
        };
        let offset = edit.at.offset as usize + usize::from(behind);
        self.edit(|editor| editor.set_caret(edit.at.with_offset(offset)));
        self.equation_changed();
        true
    }

    /// Lets go of the equation without another caret.
    pub(super) fn forget_equation(&self) {
        if self.equation.take().is_some() {
            self.share_equation();
            self.overlay.invalidate_visual();
        }
    }

    /// Lets the commands that only know the document find the caret.
    fn share_equation(&self) {
        let here = self.equation.borrow();
        let here = here
            .as_ref()
            .map(|edit| (edit.at.clone(), edit.part.clone()));
        self.read(|editor| {
            if let Some(kept) = Kept::of(editor) {
                *kept.equation.borrow_mut() = here;
            }
        });
    }

    /// Follows a change that was not made here, as by undo.
    pub(super) fn check_equation(&self, session: &WordSession) {
        let Some(mut edit) = self.equation.take() else {
            return;
        };
        let (element, part) = session.read(|editor| {
            let selection = editor.selection();
            let is_here = selection.is_caret() && selection.focus == edit.at;
            let equation = editor.document().equation_at(&edit.at);
            let element = equation
                .filter(|_| is_here)
                .map(|equation| equation.element.clone());
            // The change can have moved the caret.
            let known = Kept::of(editor).map(|kept| kept.equation.borrow().clone());
            let part = known.flatten().filter(|(at, _)| *at == edit.at);
            (element, part.map(|(_, part)| part))
        });
        let Some(element) = element else {
            self.share_equation();
            return;
        };
        if !Arc::ptr_eq(&element, &edit.element) {
            edit.math = Math::read(&element);
            edit.element = element;
            let part = part.unwrap_or(edit.part);
            edit.part = Part {
                anchor: edit.math.nearest(&part.anchor),
                focus: edit.math.nearest(&part.focus),
            };
        }
        *self.equation.borrow_mut() = Some(edit);
        self.share_equation();
    }

    /// Tells everybody that the caret is at another place, which the document does not know.
    fn equation_changed(&self) {
        self.share_equation();
        if let Some(session) = self.session() {
            session.raise(SessionChange {
                selection: true,
                ..SessionChange::default()
            });
        }
    }

    fn select_in_equation(&self, part: Part) {
        if let Some(edit) = &mut *self.equation.borrow_mut() {
            edit.part = part;
            edit.goal = None;
        }
        self.share_equation();
        self.edit(Editor::interrupt_typing);
        self.equation_changed();
    }

    /// Changes the equation with the caret, and returns whether there is one. `typed` says for
    /// typed letters whether a new word begins.
    fn change_equation(
        &self,
        typed: Option<bool>,
        change: impl FnOnce(&mut Math, &Part) -> Part,
    ) -> bool {
        let Some(mut edit) = self.equation.borrow().clone() else {
            return false;
        };
        let Some(session) = self.session() else {
            return false;
        };
        let old = edit.math.clone();
        let part = change(&mut edit.math, &edit.part);
        if edit.math == old {
            self.select_in_equation(part);
            return true;
        }
        session.read(|editor| with_fonts(&mut edit.math, editor.document()));
        let (at, element) = (edit.at.clone(), Arc::new(edit.math.to_element()));
        edit.part = part;
        edit.goal = None;
        edit.element = element.clone();
        let before = self.equation.replace(Some(edit));
        self.share_equation();
        let is_done = session.edit(|editor| editor.set_equation(&at, element, typed));
        if !is_done {
            *self.equation.borrow_mut() = before;
            self.share_equation();
        }
        is_done
    }

    /// Puts an equation in the place of the selected text, which becomes what is in it. In an
    /// empty paragraph it has the line for itself.
    pub fn insert_equation(&self, math: Option<Math>) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        if self.is_read_only() {
            return false;
        }
        if self.is_in_equation() {
            return match math {
                Some(math) => {
                    let items = math.equations.into_iter().flat_map(|one| one.items);
                    let items: Vec<Item> = items.collect();
                    self.change_equation(None, |known, part| known.insert_items(part, items).into())
                }
                None => self.leave_equation(true),
            };
        }
        if math.is_none() && self.open_selected_equation() {
            return true;
        }
        let (text, is_alone) = session.read(|editor| {
            let selection = editor.selection();
            let range = selection.range();
            let is_short = range.start.path == range.end.path;
            let text = editor.document().text_of(&range);
            let paragraph = editor.document().paragraph(&range.start);
            let is_whole = paragraph.is_some_and(|paragraph| {
                is_short && (range.end.offset - range.start.offset) as usize == paragraph.len()
            });
            (
                (is_short && !selection.is_caret()).then_some(text),
                is_whole,
            )
        });
        let mut math = math.unwrap_or_else(|| match text {
            Some(text) => Math::from_linear(text.trim(), false),
            None => Math::new(Argument::default(), false),
        });
        math.is_display = is_alone || math.equations.len() > 1;
        session.read(|editor| with_fonts(&mut math, editor.document()));
        let end = math.end();
        let element = Arc::new(math.to_element());
        match session.edit(|editor| editor.insert_equation(element)) {
            Some(at) => self.enter_equation(&at, end.into()),
            None => false,
        }
    }

    /// Puts a fraction, a root or another structure at the caret, around what is selected.
    /// Outside of an equation it begins one.
    pub fn insert_template(&self, template: &Template) -> bool {
        if !self.is_in_equation() && !self.insert_equation(None) {
            return false;
        }
        self.change_equation(None, |math, part| {
            math.insert_template(part, template).into()
        })
    }

    /// Types a sign, in an equation or in the text.
    pub fn insert_sign(&self, sign: &str) -> bool {
        if !self.is_in_equation() && !self.insert_equation(None) {
            return false;
        }
        self.change_equation(None, |math, part| math.insert_text(part, sign).into())
    }

    /// Types in the equation: a space or an operator builds up what is in front of it.
    pub(super) fn type_in_equation(&self, text: &str) -> bool {
        if !self.is_in_equation() {
            return false;
        }
        for letter in text.chars() {
            let edit = self.equation.borrow().clone();
            let Some(edit) = edit else { break };
            let before = edit
                .part
                .focus
                .offset
                .checked_sub(1)
                .and_then(|offset| edit.math.argument(&edit.part.focus)?.character_at(offset));
            let begins = letter.is_alphanumeric() && !before.is_some_and(char::is_alphanumeric);
            // What is built up goes back to what was typed with one undo.
            let mut typed = edit.math.clone();
            typed.insert_text(&edit.part, letter.encode_utf8(&mut [0; 4]));
            let mut built = edit.math.clone();
            let place = built.type_character(&edit.part, letter);
            if objects(&typed) == objects(&built) {
                self.change_equation(Some(begins), |math, _| {
                    *math = built;
                    place.into()
                });
            } else {
                self.change_equation(None, |math, _| {
                    *math = built;
                    place.into()
                });
            }
        }
        true
    }

    // ----- Keys -----

    /// What the keys do in an equation.
    pub(super) fn equation_key(&self, e: &KeyEventArgs, word: KeyModifiers) -> bool {
        let Some(edit) = self.equation.borrow().clone() else {
            return false;
        };
        let shift = e.key_modifiers.contains(KeyModifiers::SHIFT);
        let others = e.key_modifiers & !(KeyModifiers::SHIFT | word);
        if !others.is_empty() {
            return false;
        }
        let word = e.key_modifiers.intersects(word);
        let focus = &edit.part.focus;
        let argument = |place: &Place| edit.math.argument(place).map_or(0, Argument::length);
        match e.key {
            Key::Left | Key::Right if !word => {
                let forward = e.key == Key::Right;
                self.step_in_equation(&edit, forward, shift);
            }
            Key::Home | Key::End if !word => {
                let end = argument(focus);
                let offset = if e.key == Key::End { end } else { 0 };
                let to = if focus.offset == offset && !focus.path.is_empty() {
                    // Once more goes to the edge of the whole equation.
                    let end = edit.math.equations[focus.equation].length();
                    Place::new(focus.equation, if offset == 0 { 0 } else { end })
                } else {
                    focus.at(offset)
                };
                self.move_in_equation(&edit, to, shift);
            }
            Key::Up | Key::Down => {
                let up = e.key == Key::Up;
                let place = self.equation_place(&edit.at);
                let caret = place.as_ref().and_then(|place| place.caret(focus));
                let x = edit.goal.or(caret.map(|caret| caret.place.rect.x));
                let to = place
                    .zip(x)
                    .and_then(|(place, x)| place.beside(focus, x, up));
                match to {
                    Some(to) => {
                        self.move_in_equation(&edit, to, shift);
                        if let Some(edit) = &mut *self.equation.borrow_mut() {
                            edit.goal = x;
                        }
                    }
                    None => {
                        self.leave_equation(!up);
                        self.move_caret(Motion::Line, !up, shift);
                    }
                }
            }
            Key::Tab => self.go_to_place(&edit, !shift),
            Key::Back | Key::Delete => {
                if edit.math.equations.iter().all(Argument::is_empty) {
                    self.forget_equation();
                    self.edit(|editor| editor.delete_equation(&edit.at));
                    return true;
                }
                let is_back = e.key == Key::Back;
                self.change_equation(None, |math, part| {
                    if is_back {
                        math.delete_before(part)
                    } else {
                        math.delete_behind(part)
                    }
                });
            }
            Key::Enter if word => return false,
            Key::Enter => self.enter_in_equation(&edit, shift),
            Key::Escape => {
                self.leave_equation(true);
            }
            _ => return false,
        }
        true
    }

    fn move_in_equation(&self, edit: &EquationEdit, to: Place, extends: bool) {
        let anchor = if extends {
            edit.part.anchor.clone()
        } else {
            to.clone()
        };
        self.select_in_equation(Part { anchor, focus: to });
    }

    fn step_in_equation(&self, edit: &EquationEdit, forward: bool, extends: bool) {
        let part = &edit.part;
        if !extends && !part.is_empty() {
            let range = part.range();
            let to = if forward {
                range.start.at(range.end)
            } else {
                range.start
            };
            return self.move_in_equation(edit, to, false);
        }
        let to = if forward {
            edit.math.next(&part.focus)
        } else {
            edit.math.previous(&part.focus)
        };
        match to {
            Some(to) => self.move_in_equation(edit, to, extends),
            None if extends => {
                // The whole equation is selected, and the selection goes on in the text.
                let end = edit.at.with_offset(edit.at.offset as usize + 1);
                let (from, to) = if forward {
                    (edit.at.clone(), end)
                } else {
                    (end, edit.at.clone())
                };
                self.forget_equation();
                self.edit(|editor| editor.select(Selection::new(from, to)));
            }
            None => {
                self.leave_equation(forward);
            }
        }
    }

    /// Goes to the next empty place, or to the next argument where there is none.
    fn go_to_place(&self, edit: &EquationEdit, forward: bool) {
        let math = &edit.math;
        let step = |from: &Place| {
            if forward {
                math.next(from)
            } else {
                math.previous(from)
            }
        };
        let mut places = std::iter::successors(step(&edit.part.focus), step);
        let is_empty = |place: &Place| {
            !place.path.is_empty() && math.argument(place).is_some_and(Argument::is_empty)
        };
        let is_other = |place: &Place| {
            (place.equation, &place.path) != (edit.part.focus.equation, &edit.part.focus.path)
        };
        let to = places
            .clone()
            .find(is_empty)
            .or_else(|| places.find(is_other));
        match to {
            Some(to) => self.move_in_equation(edit, to, false),
            None => {
                self.leave_equation(forward);
            }
        }
    }

    /// The key Enter: another row, another equation below, or a new paragraph.
    fn enter_in_equation(&self, edit: &EquationEdit, shift: bool) {
        let focus = &edit.part.focus;
        if edit.math.grid_around(focus).is_some() {
            self.change_equation(None, |math, part| {
                let place = math.insert_row(&part.focus, true);
                place.unwrap_or_else(|| part.focus.clone()).into()
            });
            return;
        }
        let can_split = edit.math.is_display && focus.path.is_empty();
        let is_inside =
            focus.offset > 0 && focus.offset < edit.math.equations[focus.equation].length();
        if can_split && (shift || is_inside) {
            self.change_equation(None, |math, part| {
                let place = math.split_equation(&part.focus);
                place.unwrap_or_else(|| part.focus.clone()).into()
            });
            return;
        }
        self.leave_equation(true);
        if let Some(session) = self.session() {
            let options = session.correct_options();
            session.edit(|editor| typing::type_paragraph(editor, &options));
        }
    }

    // ----- Commands -----

    /// Runs a command on the equation with the caret, where it means something there.
    pub(crate) fn run_in_equation(&self, command: WordCommand) -> Option<bool> {
        use WordCommand as Is;
        let edit = self.equation.borrow().clone()?;
        Some(match command {
            Is::Bold | Is::Italic => {
                let known = self.letter_style();
                let (bold, italic) = match known {
                    LetterStyle::Plain => (false, false),
                    LetterStyle::Bold => (true, false),
                    LetterStyle::Italic => (false, true),
                    LetterStyle::BoldItalic => (true, true),
                };
                let (bold, italic) = match command {
                    Is::Bold => (!bold, italic),
                    _ => (bold, !italic),
                };
                let style = match (bold, italic) {
                    (false, false) => LetterStyle::Plain,
                    (true, false) => LetterStyle::Bold,
                    (false, true) => LetterStyle::Italic,
                    (true, true) => LetterStyle::BoldItalic,
                };
                // Text that is no mathematics has it from its properties for text.
                let over = match command {
                    Is::Bold => RunProps {
                        bold: Some(bold),
                        ..RunProps::default()
                    },
                    _ => RunProps {
                        italic: Some(italic),
                        ..RunProps::default()
                    },
                };
                let document = self.read(|editor| editor.document().clone())?;
                self.change_letters(&mut |run| {
                    run.properties.style = Some(style);
                    if run.properties.is_normal {
                        let known = run.format.as_deref();
                        let mut props = known.map(RunProps::read).unwrap_or_default();
                        props.apply(&over);
                        run.format = props.to_element(&document).map(Arc::new);
                    }
                })
            }
            Is::EquationText => {
                let is_normal = self.is_equation_text();
                self.change_letters(&mut |run| run.properties.is_normal = !is_normal)
            }
            Is::SelectAll => {
                let all = Part {
                    anchor: edit.math.start(),
                    focus: edit.math.end(),
                };
                if edit.part == all {
                    return None;
                }
                self.select_in_equation(all);
                true
            }
            Is::Copy | Is::Cut => {
                if edit.part.is_empty() {
                    return Some(false);
                }
                let part = edit.math.copy(&edit.part);
                let text = part.to_linear();
                let element = Arc::new(Math::new(part, false).to_element());
                let fragment = Fragment::from_equation(element);
                let is_copied = self.keep(Some(fragment), Some(&text));
                if is_copied && command == Is::Cut {
                    self.change_equation(None, |math, part| math.delete(part).into());
                }
                is_copied
            }
            Is::EquationProfessional => self.change_equation(None, |math, part| {
                math.build_up(part.focus.equation);
                math.end().into()
            }),
            Is::EquationLinear => self.change_equation(None, |math, part| {
                math.build_down(part.focus.equation);
                math.end().into()
            }),
            Is::EquationDisplay => return Some(self.set_display(&edit, !edit.math.is_display)),
            Is::InsertEquationRow => self.change_equation(None, |math, part| {
                let place = math.insert_row(&part.focus, true);
                place.unwrap_or_else(|| part.focus.clone()).into()
            }),
            Is::InsertEquationColumn => self.change_equation(None, |math, part| {
                let place = math.insert_column(&part.focus, true);
                place.unwrap_or_else(|| part.focus.clone()).into()
            }),
            Is::DeleteEquationRow => self.change_equation(None, |math, part| {
                let place = math.delete_row(&part.focus);
                place.unwrap_or_else(|| part.focus.clone()).into()
            }),
            Is::DeleteEquationColumn => self.change_equation(None, |math, part| {
                let place = math.delete_column(&part.focus);
                place.unwrap_or_else(|| part.focus.clone()).into()
            }),
            Is::AlignLeft | Is::AlignCenter | Is::AlignRight if edit.math.is_display => {
                let side = match command {
                    Is::AlignLeft => Side::Left,
                    Is::AlignCenter => Side::Center,
                    _ => Side::Right,
                };
                self.change_equation(None, |math, part| {
                    math.justification = Some(side);
                    part.clone()
                })
            }
            Is::FontDialog => {
                self.select_whole_equation();
                return None;
            }
            _ if command.formats_text() => self.on_whole_equation(|| self.run(command)),
            _ if command.inserts() => {
                self.leave_equation(true);
                return None;
            }
            _ => return None,
        })
    }

    /// Selects the equation with the caret as an object of the text.
    fn select_whole_equation(&self) -> bool {
        let Some(edit) = self.equation.take() else {
            return false;
        };
        let end = edit.at.with_offset(edit.at.offset as usize + 1);
        self.edit(|editor| editor.select(Selection::new(edit.at, end)));
        true
    }

    /// Runs a change for the selected text on all of the equation with the caret.
    pub(super) fn on_whole_equation<T>(&self, change: impl FnOnce() -> T) -> T {
        let edit = self.equation.borrow().clone();
        self.select_whole_equation();
        let result = change();
        if let Some(edit) = edit {
            self.enter_equation(&edit.at, edit.part);
        }
        result
    }

    /// Gives an equation its own lines, or puts it into the text.
    fn set_display(&self, edit: &EquationEdit, on: bool) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let mut math = edit.math.clone();
        if !on && math.equations.len() > 1 {
            return false;
        }
        math.is_display = on;
        let element = Arc::new(math.to_element());
        self.forget_equation();
        let at = session.edit(|editor| {
            editor.change(Action::Object, |editor| {
                editor.set_equation(&edit.at, element, None);
                if on {
                    editor.isolate_equation(&edit.at)
                } else {
                    Some(edit.at.clone())
                }
            })
        });
        at.is_some_and(|at| self.enter_equation(&at, edit.part.clone()))
    }

    /// Something of the first letters that are selected, or of those in front of the caret.
    fn run_here<T>(&self, read: impl FnOnce(&Run) -> T) -> Option<T> {
        let edit = self.equation.borrow();
        let edit = edit.as_ref()?;
        let range = edit.part.range();
        let argument = edit.math.argument(&range.start)?;
        let offset = if range.is_empty() {
            range.start.offset.saturating_sub(1)
        } else {
            range.start.offset
        };
        let (index, _) = argument.item_at(offset)?;
        match &argument.items[index] {
            Item::Run(run) => Some(read(run)),
            _ => None,
        }
    }

    /// The style of the letters that are selected.
    pub fn letter_style(&self) -> LetterStyle {
        let style = self.run_here(|run| run.properties.style).flatten();
        style.unwrap_or(LetterStyle::Italic)
    }

    /// Whether the selected part of the equation is text, and no mathematics.
    pub(crate) fn is_equation_text(&self) -> bool {
        self.run_here(|run| run.properties.is_normal) == Some(true)
    }

    /// Gives the selected letters an alphabet, as the one with double strokes.
    pub fn set_alphabet(&self, alphabet: Option<Alphabet>) -> bool {
        self.change_letters(&mut |run| run.properties.alphabet = alphabet)
    }

    /// Changes the selected letters, or all of the argument where nothing is selected.
    fn change_letters(&self, change: &mut dyn FnMut(&mut Run)) -> bool {
        self.change_equation(None, |math, part| {
            let whole = Part {
                anchor: part.focus.at(0),
                focus: part
                    .focus
                    .at(math.argument(&part.focus).map_or(0, Argument::length)),
            };
            let covered = if part.is_empty() { &whole } else { part };
            math.change_runs(covered, change);
            part.clone()
        })
    }

    /// Gives the selected text properties, also that in an equation, in a part of a chart or in a
    /// graphic.
    pub fn format_text(&self, over: &RunProps) -> bool {
        self.edit(|editor| characters::format_text(editor, over)) == Some(true)
    }

    /// Puts copied content into the equation with the caret, when there is one.
    pub(crate) fn paste_in_equation(&self, fragment: &Fragment) -> bool {
        if !self.is_in_equation() {
            return false;
        }
        let items: Vec<Item> = match fragment.equation() {
            Some(equation) => {
                let math = Math::read(&equation.element);
                math.equations
                    .into_iter()
                    .flat_map(|one| one.items)
                    .collect()
            }
            None => Argument::from_linear(fragment.text().trim()).items,
        };
        self.change_equation(None, |math, part| math.insert_items(part, items).into())
    }

    // ----- Places -----

    pub(super) fn equation_place(&self, at: &Position) -> Option<EquationPlace> {
        let near = self.focus_page.get();
        self.session()?
            .locate(|_, locator| locator.equation(at, near))
    }

    /// The caret in the equation.
    pub(super) fn equation_caret(&self) -> Option<Caret> {
        let edit = self.equation.borrow().clone()?;
        self.equation_place(&edit.at)?.caret(&edit.part.focus)
    }

    /// The frame around the equation with the caret, in the control: one for each line.
    pub(super) fn equation_frames(&self) -> Vec<Rect> {
        let edit = self.equation.borrow().clone();
        let place = edit.and_then(|edit| Some((self.equation_place(&edit.at)?, edit)));
        let Some((place, edit)) = place else {
            return Vec::new();
        };
        let all = wholes(&edit.math);
        let covered = all.iter().flat_map(|whole| place.selection(whole));
        let mut areas: Vec<(usize, Patch)> = covered
            .filter(|(_, patch)| patch.rect.width > 0.0)
            .collect();
        if areas.is_empty() {
            areas = place.areas();
        }
        let mut frames: Vec<Rect> = Vec::new();
        for (page, patch) in areas {
            let area = self.to_canvas_rect(page, patch.bounds()).inflate(3.0);
            // The parts of a line, and the lines of equations under each other.
            match frames.last_mut().filter(|last| last.intersects(area)) {
                Some(last) => *last = last.union(area),
                None => frames.push(area),
            }
        }
        frames
    }

    /// The selected part of the equation with the caret, on the pages.
    pub(super) fn equation_marks(&self) -> Vec<(usize, Patch)> {
        let edit = self.equation.borrow().clone();
        let Some(edit) = edit.filter(|edit| !edit.part.is_empty()) else {
            return Vec::new();
        };
        let place = self.equation_place(&edit.at);
        place.map_or_else(Vec::new, |place| place.selection(&edit.part))
    }

    /// A press with the pointer on an equation.
    pub(super) fn press_equation(&self, hit: &EquationHit, clicks: i32, keys: Keys) -> bool {
        if self.is_read_only() {
            return false;
        }
        let known = self.equation.borrow().clone();
        let known = known.filter(|edit| edit.at == hit.position);
        let part = match (clicks, &known) {
            (0 | 1, Some(edit)) if keys.shift => Part {
                anchor: edit.part.anchor.clone(),
                focus: hit.at.clone(),
            },
            (0 | 1, _) => hit.at.clone().into(),
            (_, Some(edit)) if clicks == 2 => {
                let end = edit.math.argument(&hit.at).map_or(0, Argument::length);
                Part {
                    anchor: hit.at.at(0),
                    focus: hit.at.at(end),
                }
            }
            (_, Some(edit)) => Part {
                anchor: edit.math.start(),
                focus: edit.math.end(),
            },
            _ => hit.at.clone().into(),
        };
        match known {
            Some(_) => {
                self.select_in_equation(part);
                true
            }
            None => self.enter_equation(&hit.position, part),
        }
    }

    /// Selects in the equation up to a point while the pointer is dragged. Outside of it the
    /// equation is selected as a whole with the text.
    pub(super) fn drag_in_equation(&self, at: Point) -> Option<Position> {
        let edit = self.equation.borrow().clone()?;
        let (page, hit) = self.text_at(at)?;
        let point = self.to_page(page, at);
        let is_here = hit
            .equation
            .as_ref()
            .is_some_and(|hit| hit.position == edit.at);
        if !is_here && hit.position != edit.at {
            self.forget_equation();
            return Some(edit.at);
        }
        let place = self.equation_place(&edit.at)?;
        let focus = place.hit(page, point)?;
        self.select_in_equation(Part {
            anchor: edit.part.anchor.clone(),
            focus,
        });
        None
    }

    /// Whether a command for equations can be run now.
    pub(crate) fn can_edit_equation(&self, command: WordCommand) -> bool {
        let edit = self.equation.borrow();
        let Some(edit) = edit.as_ref() else {
            return false;
        };
        match command {
            WordCommand::InsertEquationRow
            | WordCommand::InsertEquationColumn
            | WordCommand::DeleteEquationRow
            | WordCommand::DeleteEquationColumn => {
                edit.math.grid_around(&edit.part.focus).is_some()
            }
            _ => true,
        }
    }

    pub(crate) fn has_selected_equation(&self) -> bool {
        self.read(selected).flatten().is_some()
    }

    /// Puts the caret into the equation that is selected as a whole.
    pub(crate) fn open_selected_equation(&self) -> bool {
        let at = self.read(selected).flatten();
        at.is_some_and(|at| self.enter_beside(&at, true))
    }

    // ----- Input methods -----

    /// Shows what an input method has until now in the equation with the caret. `base` is the
    /// equation without it.
    pub(super) fn compose_in_equation(&self, base: &EquationEdit, text: &str) {
        let mut edit = base.clone();
        let end = edit.math.insert_text(&edit.part, text);
        if let Some(session) = self.session() {
            session.read(|editor| with_fonts(&mut edit.math, editor.document()));
        }
        edit.part = end.into();
        edit.element = Arc::new(edit.math.to_element());
        let (at, element) = (edit.at.clone(), edit.element.clone());
        *self.equation.borrow_mut() = Some(edit);
        self.edit(|editor| {
            editor.update_gesture(Action::Typing, |editor| {
                editor.set_equation(&at, element, None)
            })
        });
    }
}
