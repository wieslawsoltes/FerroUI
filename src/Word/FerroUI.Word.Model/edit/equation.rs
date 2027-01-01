//! Equations as objects of the text. What is in them is changed by the program that lays them
//! out.

use super::{Action, Editor, Selection};
use crate::content::{Content, Equation, Object};
use crate::{Document, Position, RunProps, TextRange};
use ferroui_openxml::xml::Node;
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

impl Document {
    /// The equation behind a position.
    pub fn equation_at(&self, at: &Position) -> Option<&Equation> {
        match &**self.paragraph(at)?.object_at(at.offset as usize)? {
            Object::Equation(equation) => Some(equation),
            _ => None,
        }
    }
}

/// The letters of an equation have a style of their own, which follows the one of the text when
/// that changes.
fn set_letters(run: &mut Element, old: &RunProps, new: &RunProps) {
    if (old.bold, old.italic) == (new.bold, new.italic) {
        return;
    }
    let known = run.child(Ns::M, "rPr");
    let style = known
        .and_then(|known| known.child_val(Ns::M, "sty"))
        .unwrap_or("i");
    let (mut bold, mut italic) = (style.contains('b'), style.contains('i'));
    if old.bold != new.bold {
        bold = new.bold == Some(true);
    }
    if old.italic != new.italic {
        italic = new.italic == Some(true);
    }
    let style = match (bold, italic) {
        (true, true) => "bi",
        (true, false) => "b",
        (false, true) => "i",
        (false, false) => "p",
    };
    if run.child(Ns::M, "rPr").is_none() {
        let own = Node::Element(Element::new(Ns::M, "rPr"));
        run.children.insert(0, own);
    }
    let Some(own) = run.child_mut(Ns::M, "rPr") else {
        return;
    };
    match own.child_mut(Ns::M, "sty") {
        Some(known) => known.set_attr(Ns::M, "val", style),
        None => {
            let mut new = Element::new(Ns::M, "sty");
            new.set_attr(Ns::M, "val", style);
            let behind = ["brk", "aln"];
            let place = own.children.iter().position(|node| {
                matches!(node, Node::Element(child) if behind.contains(&child.local.as_str()))
            });
            let place = place.unwrap_or(own.children.len());
            own.children.insert(place, Node::Element(new));
        }
    }
}

impl Equation {
    /// The same equation with other properties for all text in it. The fonts stay: only those
    /// with signs for mathematics can show it.
    pub fn with_format(
        &self,
        document: &Document,
        change: &mut dyn FnMut(&mut RunProps),
    ) -> Equation {
        let mut element = (*self.element).clone();
        element.visit_mut(&mut |element| {
            if !element.is(Ns::M, "r") && !element.is(Ns::M, "ctrlPr") {
                return;
            }
            let known = element.child(Ns::W, "rPr");
            let old = known.map(RunProps::read).unwrap_or_default();
            let mut props = old.clone();
            change(&mut props);
            if element.is(Ns::M, "r") {
                set_letters(element, &old, &props);
            }
            props.font_ascii = old.font_ascii;
            props.font_high_ansi = old.font_high_ansi;
            props.font_east_asia = old.font_east_asia;
            props.font_complex = old.font_complex;
            let Some(new) = props.to_element(document) else {
                return;
            };
            if let Some(known) = element.child_mut(Ns::W, "rPr") {
                *known = new;
                return;
            }
            // They stand behind the properties that only equations have.
            let own = element
                .children
                .iter()
                .position(|node| matches!(node, Node::Element(child) if child.is(Ns::M, "rPr")));
            let index = own.map_or(0, |index| index + 1);
            element.children.insert(index, Node::Element(new));
        });
        Equation {
            element: Arc::new(element),
        }
    }
}

impl Editor {
    /// Puts an equation in the place of the selection, and the caret in front of it. Gives its
    /// position.
    pub fn insert_equation(&mut self, element: Arc<Element>) -> Option<Position> {
        let object = Object::Equation(Equation { element });
        if !self.insert_object(object, Action::InsertObject) {
            return None;
        }
        let end = self.selection.focus.clone();
        let at = end.with_offset((end.offset as usize).checked_sub(1)?);
        self.set_caret(at.clone());
        Some(at)
    }

    /// Puts another equation in the place of the one behind a position. `typed` says for what is
    /// typed letter by letter whether a new word begins; letters are undone as words.
    pub fn set_equation(
        &mut self,
        at: &Position,
        element: Arc<Element>,
        typed: Option<bool>,
    ) -> bool {
        let range = TextRange::new(at.clone(), at.with_offset(at.offset as usize + 1));
        if self.document.equation_at(at).is_none() || !self.can_edit(&range) {
            return false;
        }
        let object = Content::Object(Arc::new(Object::Equation(Equation { element })));
        let offset = at.offset as usize;
        let action = match typed {
            Some(_) => Action::Typing,
            None => Action::Object,
        };
        self.change(action, |editor| {
            editor.update_paragraph(at.story, &at.path, |paragraph| {
                paragraph.change_runs(offset..offset + 1, &mut |run| {
                    run.content = object.clone();
                });
            });
            if let (Some(word), Some(record)) = (typed, &mut editor.open) {
                record.join(1, word);
            }
        });
        true
    }

    /// What is typed next is undone apart from what was typed until now.
    pub fn interrupt_typing(&mut self) {
        self.history.interrupt();
    }

    /// Takes the equation behind a position away.
    pub fn delete_equation(&mut self, at: &Position) -> bool {
        if self.document.equation_at(at).is_none() {
            return false;
        }
        let end = at.with_offset(at.offset as usize + 1);
        self.select(Selection::new(at.clone(), end));
        self.delete_forward(None)
    }

    /// Gives the equation behind a position a paragraph of its own, where the text before and
    /// behind it does not stand in. Gives the position it has then.
    pub fn isolate_equation(&mut self, at: &Position) -> Option<Position> {
        self.document.equation_at(at)?;
        self.change(Action::Object, |editor| {
            let props = editor.typing_props();
            let length = editor.paragraph_at(at)?.len();
            let end = at.offset as usize + 1;
            if end < length {
                editor.split_paragraph(&at.with_offset(end), &props);
            }
            let at = if at.offset > 0 {
                editor.split_paragraph(at, &props)
            } else {
                at.clone()
            };
            editor.selection = Selection::at(at.clone());
            Some(at)
        })
    }
}
