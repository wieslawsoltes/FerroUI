//! Editing in equations. While the caret is in one, the caret of the text stands in front of it, and
//! the [`Selection`] says where it is in the equation. Every change puts the equation into the
//! document at once, so undo brings back both.

use super::{Editor, Merge, Motion, Selection, TextPlace, TextSelection};
use crate::model::Shape;
use crate::render::{equation_in, LaidEquation};
use ferroui_drawingml::text::{
    CharacterProperties, LaidObject, Paragraph, Run as TextRun, RunContent, TextBody, TextFont, TextPosition,
};
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_openxml::{Element, Ns};
use ferroui_openxml_math::{
    Alphabet, Argument, Item, Justification, LetterStyle, Math, Position, Run, Selection as Part, Template,
};
use std::sync::Arc;

/// The font that equations ask for.
const FONT: &str = "Cambria Math";

/// What is selected in an equation.
#[derive(Clone, Debug, PartialEq)]
pub struct EquationSelection {
    /// The place in front of the equation, where the caret of the text is meanwhile.
    pub at: TextPosition,
    pub part: Part,
    /// Where the caret is kept from left to right while it goes up and down.
    pub goal: Option<f64>,
    /// What text looks like in an equation that was begun here and has none yet.
    pub look: Option<Arc<CharacterProperties>>,
}

impl Selection {
    /// What is selected in the equation that is edited.
    pub fn equation(&self) -> Option<&EquationSelection> {
        let text = self.text.filter(TextSelection::is_caret)?;
        self.equation.as_ref().filter(|equation| equation.at == text.focus)
    }
}

/// The form an equation is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquationForm {
    /// As it is printed.
    Professional,
    /// On one line, as it is typed.
    Linear,
    Latex,
}

/// What to draw around an equation that is edited, in the coordinates of its shape.
#[derive(Clone, Debug, Default)]
pub struct EquationMarks {
    pub frame: Rect,
    pub selected: Vec<Rect>,
    /// From the shape to the sheet.
    pub transform: Matrix,
}

/// The equation that is edited.
struct Edited {
    place: TextPlace,
    at: TextPosition,
    math: Math,
    part: Part,
    goal: Option<f64>,
    look: Option<Arc<CharacterProperties>>,
}

/// The equation behind a place of a text.
fn element_at(body: &TextBody, at: TextPosition) -> Option<&Arc<Element>> {
    let mut start = 0;
    for run in &body.paragraphs.get(at.paragraph)?.runs {
        if start == at.offset {
            if let RunContent::Other(element) = &run.content {
                return equation_in(element).map(|_| element);
            }
        }
        if start > at.offset {
            break;
        }
        start += run.len();
    }
    None
}

/// The text of equations around `part`: the argument with the caret when nothing is selected.
fn covered(math: &Math, part: &Part) -> Part {
    if !part.is_empty() {
        return part.clone();
    }
    let length = math.argument(&part.focus).map_or(0, Argument::length);
    Part { anchor: part.focus.at(0), focus: part.focus.at(length) }
}

/// All of each equation.
fn wholes(math: &Math) -> impl Iterator<Item = Part> {
    let lengths: Vec<usize> = math.equations.iter().map(Argument::length).collect();
    let whole =
        |(equation, length)| Part { anchor: Position::new(equation, 0), focus: Position::new(equation, length) };
    lengths.into_iter().enumerate().map(whole)
}

/// How many objects are in equations.
fn objects(math: &Math) -> usize {
    let mut count = 0;
    for equation in &math.equations {
        equation.visit(&mut |argument| count += argument.items.iter().filter_map(Item::object).count());
    }
    count
}

/// Gives the text of an equation that says nothing of its looks the font for equations, and what
/// the text around it has.
fn with_fonts(math: &mut Math, around: &CharacterProperties) {
    let mut own = CharacterProperties {
        latin: Some(TextFont::new(FONT)),
        italic: Some(true),
        click: None,
        hover: None,
        ..around.clone()
    };
    (own.east_asian, own.complex, own.symbol) = (None, None, None);
    let plain = own.write("rPr");
    for part in wholes(math) {
        math.change_formats(&part, &mut |known| Some(known.cloned().unwrap_or_else(|| plain.clone())));
    }
}

/// The element of a text with an equation in it.
fn element_of(math: &Math) -> Element {
    Element::new(Ns::A14, "m").with_declaration(Ns::A14).with_child(math.to_element())
}

fn style_of(bold: bool, italic: bool) -> LetterStyle {
    match (bold, italic) {
        (false, false) => LetterStyle::Plain,
        (true, false) => LetterStyle::Bold,
        (false, true) => LetterStyle::Italic,
        (true, true) => LetterStyle::BoldItalic,
    }
}

fn is_style(style: Option<LetterStyle>) -> (bool, bool) {
    match style {
        Some(LetterStyle::Plain) => (false, false),
        Some(LetterStyle::Bold) => (true, false),
        None | Some(LetterStyle::Italic) => (false, true),
        Some(LetterStyle::BoldItalic) => (true, true),
    }
}

impl Editor {
    fn edited_equation(&self) -> Option<Edited> {
        let selection = self.state.selection.equation()?;
        let place = self.state.selection.text_place()?;
        let body = self.text_body(place)?;
        let math = Math::read(equation_in(element_at(&body, selection.at)?)?);
        let part = Part { anchor: math.nearest(&selection.part.anchor), focus: math.nearest(&selection.part.focus) };
        Some(Edited { place, at: selection.at, math, part, goal: selection.goal, look: selection.look.clone() })
    }

    /// Whether the caret is in an equation.
    pub fn is_in_equation(&self) -> bool {
        self.edited_equation().is_some()
    }

    /// The equation with the caret, and what of it is selected.
    pub fn equation(&self) -> Option<(Math, Part)> {
        self.edited_equation().map(|edited| (edited.math, edited.part))
    }

    /// The equation behind a place of a text.
    pub fn equation_at(&self, place: TextPlace, at: TextPosition) -> Option<Math> {
        let body = self.text_body(place)?;
        Some(Math::read(equation_in(element_at(&body, at)?)?))
    }

    /// Calls `read` with the equation that is edited as it is laid out.
    pub(super) fn with_laid<T>(&self, read: impl FnOnce(&LaidEquation, &LaidObject) -> T) -> Option<T> {
        let edited = self.state.selection.equation()?;
        let view = self.text_view(self.state.selection.text_place()?)?;
        let object = view.layout()?.object_at(edited.at)?;
        let equation = object.object.as_any().downcast_ref::<LaidEquation>()?;
        Some(read(equation, &object))
    }

    /// The ends of the caret on the sheet, when a text is edited.
    pub fn caret_line(&self) -> Option<(Point, Point)> {
        let (place, text, _) = self.edited_text()?;
        let view = self.text_view(place)?;
        let layout = view.layout()?;
        let focus = self.state.selection.equation().map(|equation| equation.part.focus.clone());
        let inner = focus.and_then(|focus| {
            self.with_laid(|equation, object| {
                let caret = equation.layout.caret(&focus)?;
                let point = |y: f64| Point::new(object.origin.x + caret.x, object.origin.y + y) * layout.transform;
                Some((point(caret.top), point(caret.bottom)))
            })?
        });
        let (from, to) = inner.or_else(|| layout.caret(text.focus, text.trailing))?;
        let to_sheet = view.to_sheet();
        Some((from * to_sheet, to * to_sheet))
    }

    /// The frame of the equation with the caret, and what is selected in it.
    pub fn equation_marks(&self) -> Option<EquationMarks> {
        let edited = self.edited_equation()?;
        let view = self.text_view(edited.place)?;
        let layout = view.layout()?;
        self.with_laid(|equation, object| {
            let place = |rect: Rect| {
                Rect::new(object.origin.x + rect.x, object.origin.y + rect.y, rect.width, rect.height)
                    .transform_to_aabb(layout.transform)
            };
            // An equation with a line for itself is not as wide as that.
            let lines = equation.layout.lines.iter();
            let boxes = lines
                .map(|line| Rect::new(line.x, line.baseline - line.ascent, line.width, line.ascent + line.descent));
            let frame = boxes.reduce(|one, two| one.union(two)).unwrap_or_else(|| equation.layout.bounds());
            EquationMarks {
                frame: place(frame),
                selected: equation.layout.selection(&edited.part).into_iter().map(place).collect(),
                transform: view.to_sheet(),
            }
        })
    }

    /// Puts the caret into the equation behind a place.
    pub fn enter_equation(&mut self, place: TextPlace, at: TextPosition, part: Part) -> bool {
        if self.equation_at(place, at).is_none() {
            return false;
        }
        let mut selection = Selection::text(place, TextSelection::caret(at));
        selection.equation = Some(EquationSelection { at, part, goal: None, look: None });
        self.select(selection);
        true
    }

    /// The equation at a point of the sheet, and the place in it.
    pub fn equation_hit(&self, place: TextPlace, point: Point) -> Option<(TextPosition, Position)> {
        let view = self.text_view(place)?;
        let own = point * view.to_sheet().try_invert()?;
        let (object, own) = view.layout()?.hit_object(own)?;
        let equation = object.object.as_any().downcast_ref::<LaidEquation>()?;
        Some((object.position, equation.layout.hit(own)))
    }

    /// The place in the equation with the caret that is nearest to a point of the sheet.
    pub fn equation_position(&self, point: Point) -> Option<Position> {
        let view = self.text_view(self.state.selection.text_place()?)?;
        let layout = view.layout()?;
        let own = point * view.to_sheet().try_invert()? * layout.transform.try_invert()?;
        self.with_laid(|equation, object| {
            equation.layout.hit(Point::new(own.x - object.origin.x, own.y - object.origin.y))
        })
    }

    /// Selects something else in the equation with the caret.
    pub fn select_in_equation(&mut self, part: Part) {
        self.select_part(part, None);
    }

    fn select_part(&mut self, part: Part, goal: Option<f64>) {
        let mut selection = self.state.selection.clone();
        if let Some(equation) = &mut selection.equation {
            (equation.part, equation.goal) = (part, goal);
        }
        self.select(selection);
    }

    /// Lets go of the equation, and puts the caret in front of it or behind it.
    pub fn leave_equation(&mut self, behind: bool) -> bool {
        let Some(edited) = self.edited_equation() else { return false };
        let at = TextPosition { offset: edited.at.offset + usize::from(behind), ..edited.at };
        self.set_text_selection(TextSelection::caret(at));
        true
    }

    /// Puts an equation in the place of the one with the caret.
    fn put_equation(&mut self, edited: &Edited, math: &Math, part: Part) -> bool {
        let (place, at) = (edited.place, edited.at);
        let look = edited.look.clone();
        let is_done = self.change_body(place, |body| {
            let around = look.clone().unwrap_or_else(|| body.paragraphs[at.paragraph].properties_at(at.offset));
            let mut math = math.clone();
            with_fonts(&mut math, &around);
            let paragraph = Arc::make_mut(&mut body.paragraphs[at.paragraph]);
            let mut start = 0;
            for run in &mut paragraph.runs {
                if start == at.offset {
                    *run = TextRun::object(element_of(&math));
                    return true;
                }
                start += run.len();
            }
            false
        });
        self.state.selection.equation = Some(EquationSelection { at, part, goal: None, look });
        is_done == Some(true)
    }

    /// Changes the equation with the caret. `change` gives what is selected after it.
    fn change_equation(
        &mut self,
        name: &'static str,
        merge: Option<Merge>,
        change: impl FnOnce(&mut Math, &Part) -> Part,
    ) -> bool {
        let Some(edited) = self.edited_equation() else { return false };
        let mut math = edited.math.clone();
        let part = change(&mut math, &edited.part);
        if math == edited.math {
            self.select_in_equation(part);
            return true;
        }
        self.run(name, merge, |editor| editor.put_equation(&edited, &math, part))
    }

    /// Puts an equation at the caret, in the place of the selected text, which becomes what is in it.
    /// Where no text is edited, it goes into the selected shape, or into a box of its own. In an
    /// equation it is put into that.
    pub fn insert_equation(&mut self, math: Option<Math>) -> bool {
        if self.is_in_equation() {
            let Some(math) = math else { return self.leave_equation(true) };
            let items: Vec<Item> = math.equations.into_iter().flat_map(|equation| equation.items).collect();
            return self.change_equation("Insert Equation", None, |known, part| known.insert_items(part, items).into());
        }
        self.run("Insert Equation", None, |editor| {
            if editor.state.selection.text.is_none() && !editor.edit_selected(false) {
                let mut shape = Shape::drawn_text_box(editor.middle((1_828_800, 369_332)), false);
                shape.text_mut().paragraphs = vec![Arc::new(Paragraph::default())];
                let Some(id) = editor.insert_shape("Insert Equation", shape, "TextBox") else { return false };
                editor.edit_shape(TextPlace { shape: id, cell: None }, false);
            }
            let Some((place, selection, body)) = editor.edited_text() else { return false };
            let range = selection.to_range();
            let paragraph = &body.paragraphs[range.start.paragraph];
            let is_short = range.start.paragraph == range.end.paragraph;
            let is_alone = is_short && range.start.offset == 0 && range.end.offset == paragraph.len();
            let text = if is_short { body.text_in(range) } else { String::new() };
            let mut math = math.unwrap_or_else(|| match text.trim() {
                "" => Math::new(Argument::default(), false),
                text => Math::from_linear(text, false),
            });
            math.is_display = is_alone || math.equations.len() > 1;
            if math.is_display && math.justification.is_none() {
                math.justification = Some(Justification::CenterGroup);
            }
            let typed = editor.typed.clone();
            let end = math.end();
            let mut look = None;
            let at = editor.change_body(place, |body| {
                let at = body.delete(range);
                let around = typed.unwrap_or_else(|| body.paragraphs[at.paragraph].properties_at(at.offset));
                with_fonts(&mut math, &around);
                look = Some(around);
                let runs = vec![TextRun::object(element_of(&math))];
                body.insert_paragraphs(at, &[Arc::new(Paragraph { runs, ..Paragraph::default() })]);
                at
            });
            let Some(at) = at else { return false };
            editor.state.selection = Selection {
                equation: Some(EquationSelection { at, part: end.into(), goal: None, look }),
                ..Selection::text(place, TextSelection::caret(at))
            };
            true
        })
    }

    /// Puts a fraction, a root or another structure at the caret, around what is selected. Outside
    /// of an equation it begins one.
    pub fn insert_equation_template(&mut self, template: &Template) -> bool {
        self.run("Insert Structure", None, |editor| {
            (editor.is_in_equation() || editor.insert_equation(None))
                && editor
                    .change_equation("Insert Structure", None, |math, part| math.insert_template(part, template).into())
        })
    }

    /// Puts a sign at the caret. Outside of an equation it begins one.
    pub fn insert_equation_sign(&mut self, sign: &str) -> bool {
        self.run("Insert Symbol", None, |editor| {
            (editor.is_in_equation() || editor.insert_equation(None))
                && editor.change_equation("Insert Symbol", None, |math, part| math.insert_text(part, sign).into())
        })
    }

    /// Types in the equation: a space or an operator builds up what is in front of it.
    pub(super) fn type_in_equation(&mut self, text: &str) -> bool {
        for letter in text.chars() {
            let Some(edited) = self.edited_equation() else { return false };
            // What is built up goes back to what was typed with one undo.
            let mut typed = edited.math.clone();
            typed.insert_text(&edited.part, letter.encode_utf8(&mut [0; 4]));
            let mut built = edited.math.clone();
            let place = built.type_character(&edited.part, letter);
            let merge = (objects(&typed) == objects(&built)).then_some(Merge::Typing);
            self.change_equation("Typing", merge, |math, _| {
                *math = built;
                place.into()
            });
        }
        true
    }

    pub(super) fn delete_in_equation(&mut self, forward: bool) -> bool {
        let Some(edited) = self.edited_equation() else { return false };
        if edited.math.equations.iter().all(Argument::is_empty) {
            return self.run("Delete", None, |editor| {
                let at = edited.at;
                let end = TextPosition { offset: at.offset + 1, ..at };
                let range = ferroui_drawingml::text::TextRange::new(at, end);
                let is_done = editor.change_body(edited.place, |body| body.delete(range)).is_some();
                editor.state.selection.text = Some(TextSelection::caret(at));
                editor.state.selection.equation = None;
                is_done
            });
        }
        let merge = if forward { Merge::DeletingForward } else { Merge::DeletingBack };
        self.change_equation("Delete", Some(merge), |math, part| match forward {
            true => math.delete_behind(part),
            false => math.delete_before(part),
        })
    }

    /// The key Enter: another row, another equation below, or a new paragraph behind the equation.
    pub(super) fn break_in_equation(&mut self, is_line: bool) -> bool {
        let Some(edited) = self.edited_equation() else { return false };
        let focus = edited.part.focus.clone();
        if edited.math.grid_around(&focus).is_some() {
            return self
                .change_equation("Insert Row", None, |math, _| math.insert_row(&focus, true).unwrap_or(focus).into());
        }
        let length = edited.math.equations[focus.equation].length();
        let is_inside = focus.offset > 0 && focus.offset < length;
        if edited.math.is_display && focus.path.is_empty() && (is_line || is_inside) {
            return self.change_equation("Typing", None, |math, _| math.split_equation(&focus).unwrap_or(focus).into());
        }
        self.leave_equation(true);
        self.insert_break(is_line)
    }

    /// Moves the caret in the equation, and out of it at its ends.
    pub(super) fn move_in_equation(&mut self, motion: Motion, forward: bool, extends: bool) -> bool {
        let Some(edited) = self.edited_equation() else { return false };
        let (math, part) = (&edited.math, &edited.part);
        let focus = &part.focus;
        let go = |editor: &mut Self, to: Position| {
            let anchor = if extends { part.anchor.clone() } else { to.clone() };
            editor.select_in_equation(Part { anchor, focus: to });
            true
        };
        match motion {
            Motion::Character | Motion::Word => {
                if !extends && !part.is_empty() {
                    let range = part.range();
                    let to = if forward { range.start.at(range.end) } else { range.start };
                    return go(self, to);
                }
                let step = |from: &Position| if forward { math.next(from) } else { math.previous(from) };
                let mut to = step(focus);
                if motion == Motion::Word {
                    // As far as letters or digits go on.
                    let letter = |at: &Position| {
                        let offset = if forward { at.offset } else { at.offset.checked_sub(1)? };
                        math.argument(at)?.character_at(offset).filter(|one| one.is_alphanumeric())
                    };
                    while let Some(at) = to.as_ref().filter(|at| at.path == focus.path && letter(at).is_some()) {
                        to = step(at);
                    }
                }
                match to {
                    Some(to) => go(self, to),
                    None if extends => {
                        // All of the equation is selected, and the selection goes on in the text.
                        let end = TextPosition { offset: edited.at.offset + 1, ..edited.at };
                        let (anchor, focus) = if forward { (edited.at, end) } else { (end, edited.at) };
                        self.set_text_selection(TextSelection { anchor, focus, ..TextSelection::default() });
                        true
                    }
                    None => self.leave_equation(forward),
                }
            }
            Motion::LineEdge => {
                let length = |at: &Position| math.argument(at).map_or(0, Argument::length);
                let offset = if forward { length(focus) } else { 0 };
                if focus.offset == offset && !focus.path.is_empty() {
                    // Once more goes to the edge of the whole equation.
                    let edge = Position::new(focus.equation, 0);
                    let end = length(&edge);
                    return go(self, edge.at(if forward { end } else { 0 }));
                }
                go(self, focus.at(offset))
            }
            Motion::Line => {
                let goal = edited.goal;
                let next = self.with_laid(|equation, _| {
                    let x = goal.or_else(|| Some(equation.layout.caret(focus)?.x))?;
                    let to = match forward {
                        true => equation.layout.below(focus, x),
                        false => equation.layout.above(focus, x),
                    };
                    Some((to?, x))
                });
                match next.flatten() {
                    Some((to, x)) => {
                        let anchor = if extends { part.anchor.clone() } else { to.clone() };
                        self.select_part(Part { anchor, focus: to }, Some(x));
                        true
                    }
                    None => {
                        self.leave_equation(forward);
                        self.move_caret(motion, forward, extends)
                    }
                }
            }
            Motion::Paragraph | Motion::Text => {
                self.leave_equation(forward);
                self.move_caret(motion, forward, extends)
            }
        }
    }

    /// The equation beside the caret in a text.
    fn equation_beside(&self, forward: bool) -> Option<(TextPlace, TextPosition, Math)> {
        let (place, selection, _) = self.edited_text().filter(|(_, text, _)| text.is_caret())?;
        let at = selection.focus;
        let at = TextPosition { offset: if forward { at.offset } else { at.offset.checked_sub(1)? }, ..at };
        Some((place, at, self.equation_at(place, at)?))
    }

    /// Selects an equation beside the caret, so the next key deletes it.
    pub(super) fn select_beside(&mut self, forward: bool) -> bool {
        let Some((_, at, _)) = self.equation_beside(forward) else { return false };
        let behind = TextPosition { offset: at.offset + 1, ..at };
        self.set_text_selection(TextSelection { anchor: at, focus: behind, ..TextSelection::default() });
        true
    }

    /// Puts the caret into an equation beside it, when there is one.
    pub(super) fn enter_beside(&mut self, forward: bool) -> bool {
        let Some((place, at, math)) = self.equation_beside(forward) else { return false };
        let edge = if forward { math.start() } else { math.end() };
        self.enter_equation(place, at, edge.into())
    }

    /// Goes to the next empty place of the equation, or to the next argument where there is none.
    pub(super) fn next_in_equation(&mut self, forward: bool) -> bool {
        let Some(Edited { math, part, .. }) = self.edited_equation() else { return false };
        let step = |from: &Position| if forward { math.next(from) } else { math.previous(from) };
        let mut places = std::iter::successors(step(&part.focus), step);
        let is_empty =
            |place: &Position| !place.path.is_empty() && math.argument(place).is_some_and(Argument::is_empty);
        let is_other = |place: &Position| (place.equation, &place.path) != (part.focus.equation, &part.focus.path);
        let to = places.clone().find(is_empty).or_else(|| places.find(is_other));
        match to {
            Some(to) => {
                self.select_in_equation(to.into());
                true
            }
            None => self.leave_equation(forward),
        }
    }

    /// Selects all of the equation. `false` when it is selected already.
    pub(super) fn select_equation(&mut self) -> bool {
        let Some(Edited { math, part, .. }) = self.edited_equation() else { return false };
        let all = Part { anchor: math.start(), focus: math.end() };
        if part == all {
            return false;
        }
        self.select_in_equation(all);
        true
    }

    /// Selects all of the argument with the caret, such as a numerator.
    pub fn select_argument(&mut self) {
        if let Some(Edited { math, part, .. }) = self.edited_equation() {
            self.select_in_equation(covered(&math, &Part::from(part.focus)));
        }
    }

    /// What is selected in the equation, as an equation of its own.
    pub(super) fn copy_in_equation(&self) -> Option<TextBody> {
        let Edited { math, part, .. } = self.edited_equation()?;
        if part.is_empty() {
            return None;
        }
        let mut body = TextBody::new("");
        let run = TextRun::object(element_of(&Math::new(math.copy(&part), false)));
        body.paragraphs = vec![Arc::new(Paragraph { runs: vec![run], ..Paragraph::default() })];
        Some(body)
    }

    /// Puts copied text into the equation: equations as what they are, other text as it is typed.
    pub(super) fn paste_in_equation(&mut self, body: &TextBody) -> bool {
        let mut items = Vec::new();
        for run in body.paragraphs.iter().flat_map(|paragraph| &paragraph.runs) {
            match &run.content {
                RunContent::Other(element) => {
                    let math = equation_in(element).map(Math::read).unwrap_or_default();
                    items.extend(math.equations.into_iter().flat_map(|equation| equation.items));
                }
                _ => items.extend(Argument::from_linear(&run.text).items),
            }
        }
        self.change_equation("Paste", None, |math, part| math.insert_items(part, items).into())
    }

    /// What the selected part of the equation has in common, with what it inherits from `base`.
    pub(super) fn equation_format(&self, base: &CharacterProperties) -> Option<CharacterProperties> {
        let Edited { mut math, part, .. } = self.edited_equation()?;
        let part = covered(&math, &part);
        let mut common: Option<CharacterProperties> = None;
        math.change_runs(&part, &mut |run| {
            let mut own = run.format.as_deref().map(CharacterProperties::read).unwrap_or_default();
            if !run.properties.is_normal {
                let (bold, italic) = is_style(run.properties.style);
                (own.bold, own.italic) = (Some(bold), Some(italic));
            }
            own.inherit(base);
            match &mut common {
                Some(common) => common.keep_common(&own),
                None => common = Some(own),
            }
        });
        common.or_else(|| {
            let mut own = CharacterProperties { italic: Some(true), ..CharacterProperties::default() };
            own.latin = Some(TextFont::new(FONT));
            own.inherit(base);
            Some(own)
        })
    }

    /// Changes the look of the selected part of the equation, or of all of it with only a caret.
    pub(super) fn format_equation(
        &mut self,
        name: &'static str,
        base: &CharacterProperties,
        change: &dyn Fn(&mut CharacterProperties, &CharacterProperties),
    ) -> bool {
        self.change_equation(name, None, |math, part| {
            let parts: Vec<Part> = if part.is_empty() { wholes(math).collect() } else { vec![part.clone()] };
            for covered in parts {
                math.change_formats(&covered, &mut |known| {
                    let mut own = known.map(CharacterProperties::read).unwrap_or_default();
                    let mut resolved = own.clone();
                    resolved.inherit(base);
                    change(&mut own, &resolved);
                    Some(own.write("rPr"))
                });
                math.change_runs(&covered, &mut |run| {
                    let (bold, italic) = is_style(run.properties.style);
                    let before = CharacterProperties { bold: Some(bold), italic: Some(italic), ..Default::default() };
                    let mut after = before.clone();
                    change(&mut after, &before);
                    if (after.bold, after.italic) != (before.bold, before.italic) && !run.properties.is_normal {
                        let style = style_of(after.bold == Some(true), after.italic == Some(true));
                        run.properties.style = (style != LetterStyle::Italic).then_some(style);
                    }
                });
            }
            part.clone()
        })
    }

    /// Calls `change` for the selected runs of the equation, or for all of the argument with the
    /// caret.
    fn change_letters(&mut self, name: &'static str, change: &mut dyn FnMut(&mut Run)) -> bool {
        self.change_equation(name, None, |math, part| {
            let covered = covered(math, part);
            math.change_runs(&covered, change);
            part.clone()
        })
    }

    fn first_run<T>(&self, read: impl FnOnce(&Run) -> T) -> Option<T> {
        let Edited { mut math, part, .. } = self.edited_equation()?;
        let part = covered(&math, &part);
        let mut read = Some(read);
        let mut result = None;
        math.change_runs(&part, &mut |run| {
            if let Some(read) = read.take() {
                result = Some(read(run));
            }
        });
        result
    }

    /// Whether the selected part of the equation is text, and no mathematics.
    pub fn is_equation_text(&self) -> bool {
        self.first_run(|run| run.properties.is_normal) == Some(true)
    }

    pub fn toggle_equation_text(&mut self) -> bool {
        let is_normal = !self.is_equation_text();
        self.change_letters("Normal Text", &mut |run| run.properties.is_normal = is_normal)
    }

    /// The alphabet of the selected letters, such as the one with double strokes.
    pub fn equation_alphabet(&self) -> Option<Alphabet> {
        self.first_run(|run| run.properties.alphabet).flatten()
    }

    pub fn set_equation_alphabet(&mut self, alphabet: Option<Alphabet>) -> bool {
        self.change_letters("Math Alphabet", &mut |run| run.properties.alphabet = alphabet)
    }

    /// Writes the equation with the caret in another form. What is written in one line can be
    /// changed like text, and is built up again with [`EquationForm::Professional`].
    pub fn set_equation_form(&mut self, form: EquationForm) -> bool {
        self.change_equation("Equation Form", None, |math, part| {
            let equation = part.focus.equation;
            match form {
                EquationForm::Professional => {
                    let own = math.equations.get(equation).cloned().unwrap_or_default();
                    let text = Math::new(own, false).text();
                    if text.contains('\\') {
                        let looks = first_format(&math.equations[equation]);
                        math.equations[equation] = Argument::from_latex(&text);
                        put_format(math, equation, looks.as_ref());
                    } else {
                        math.build_up(equation);
                    }
                }
                EquationForm::Linear => math.build_down(equation),
                EquationForm::Latex => {
                    if let Some(known) = math.equations.get(equation) {
                        let (text, looks) = (known.to_latex(), first_format(known));
                        math.equations[equation] = Item::from(Run::new(text)).into();
                        put_format(math, equation, looks.as_ref());
                    }
                }
            }
            let length = math.equations.get(equation).map_or(0, Argument::length);
            Position::new(equation, length).into()
        })
    }

    /// Whether the equation with the caret has lines for itself.
    pub fn is_equation_display(&self) -> Option<bool> {
        self.edited_equation().map(|edited| edited.math.is_display)
    }

    /// Gives the equation a paragraph for itself, or puts it into the line of the text.
    pub fn set_equation_display(&mut self, is_display: bool) -> bool {
        self.change_equation("Change to Display", None, |math, part| {
            math.is_display = is_display;
            math.justification = is_display.then_some(math.justification).flatten();
            if is_display && math.justification.is_none() {
                math.justification = Some(Justification::CenterGroup);
            }
            part.clone()
        })
    }

    /// Whether the caret is in a matrix, or in equations below each other.
    pub fn is_in_equation_grid(&self) -> bool {
        self.edited_equation().is_some_and(|edited| edited.math.grid_around(&edited.part.focus).is_some())
    }

    /// Puts another row or column beside the one with the caret.
    pub fn insert_equation_cells(&mut self, is_column: bool, is_behind: bool) -> bool {
        self.is_in_equation_grid()
            && self.change_equation("Insert Cells", None, |math, part| {
                let to = match is_column {
                    true => math.insert_column(&part.focus, is_behind),
                    false => math.insert_row(&part.focus, is_behind),
                };
                to.map_or_else(|| part.clone(), Part::from)
            })
    }

    /// Takes the row or the column with the caret away.
    pub fn delete_equation_cells(&mut self, is_column: bool) -> bool {
        self.is_in_equation_grid()
            && self.change_equation("Delete Cells", None, |math, part| {
                let to = if is_column { math.delete_column(&part.focus) } else { math.delete_row(&part.focus) };
                to.map_or_else(|| part.clone(), Part::from)
            })
    }

    /// Aligns an equation with lines for itself.
    pub fn align_equation(&mut self, justification: Justification) -> bool {
        self.change_equation("Align Text", None, |math, part| {
            math.justification = Some(justification);
            part.clone()
        })
    }
}

fn first_format(equation: &Argument) -> Option<Element> {
    let mut found = None;
    equation.visit(&mut |argument| {
        for item in &argument.items {
            if let (None, Item::Run(run)) = (&found, item) {
                found = run.format.as_deref().cloned();
            }
        }
    });
    found
}

/// Gives all of an equation one look.
fn put_format(math: &mut Math, equation: usize, format: Option<&Element>) {
    let length = math.equations[equation].length();
    let whole = Part { anchor: Position::new(equation, 0), focus: Position::new(equation, length) };
    math.change_formats(&whole, &mut |_| format.cloned());
}
