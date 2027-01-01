//! Shapes with equations in their text. A reader of the first edition of the format does not know
//! them, so such a shape is saved twice: as it is, and with something else in place of its
//! equations. PowerPoint puts a picture there, which is kept as long as the text is not changed;
//! after that the letters of the equation stand for it.

use super::{Shape, ShapeContent};
use crate::render::equation_in;
use ferroui_drawingml::table::Table;
use ferroui_drawingml::text::{RunContent, TextBody};
use ferroui_drawingml::transform::Transform2D;
use ferroui_openxml::xml::Node;
use ferroui_openxml::{compatibility, Element, Ns};
use ferroui_openxml_math::Math;
use std::sync::Arc;

/// The text with equations as the file had it, and the shape without them.
#[derive(Debug, PartialEq)]
pub(super) struct Equations {
    text: Option<Arc<TextBody>>,
    table: Option<Arc<Table>>,
    fallback: Element,
    /// The transform in the file, to see whether the fallback has to be moved.
    transform: Option<Transform2D>,
}

fn has_equation(text: &TextBody) -> bool {
    let mut runs = text.paragraphs.iter().flat_map(|paragraph| &paragraph.runs);
    runs.any(|run| matches!(&run.content, RunContent::Other(element) if element.is(Ns::A14, "m")))
}

/// Puts the linear form of equations in their place.
fn write_out(element: &mut Element) {
    for child in element.elements_mut() {
        match equation_in(child) {
            Some(equation) => {
                let mut properties = None;
                child.visit(&mut |one| {
                    if properties.is_none() && one.is(Ns::A, "rPr") {
                        properties = Some(one.clone());
                    }
                });
                let text = Element::new(Ns::A, "t").with_text(Math::read(equation).to_linear());
                let mut run = Element::new(Ns::A, "r");
                run.children.extend(properties.map(Node::Element));
                *child = run.with_child(text);
            }
            None => write_out(child),
        }
    }
}

impl Equations {
    /// The form of a shape in `mc:AlternateContent` that has equations.
    pub fn choice(alternate: &Element) -> Option<&Element> {
        let choices = alternate.elements().filter(|branch| branch.is(Ns::MC, "Choice"));
        choices.into_iter().find(|branch| branch.descendant(Ns::A14, "m").is_some())
    }

    /// Keeps what else the file has for a shape. The shapes of a group keep their own.
    pub fn of(shape: &Shape, alternate: &Element) -> Option<Self> {
        let table = match &shape.content {
            ShapeContent::Shape => None,
            ShapeContent::Table(table) => Some(Arc::clone(table)),
            _ => return None,
        };
        let fallback = compatibility::fallback(alternate)?.clone();
        Some(Self { text: shape.text.clone(), table, fallback, transform: shape.transform() })
    }

    fn is_of(&self, shape: &Shape) -> bool {
        let same_text = match (&self.text, &shape.text) {
            (Some(one), Some(two)) => Arc::ptr_eq(one, two),
            (one, two) => one.is_none() && two.is_none(),
        };
        let same_table = match (&self.table, &shape.content) {
            (Some(one), ShapeContent::Table(two)) => Arc::ptr_eq(one, two),
            (one, _) => one.is_none(),
        };
        same_text && same_table
    }
}

impl Shape {
    /// Whether there is an equation in the text of the shape or in a cell of its table.
    pub fn has_equation(&self) -> bool {
        match &self.content {
            ShapeContent::Table(table) => {
                let mut cells = table.rows.iter().flat_map(|row| &row.cells);
                cells.any(|cell| cell.text.as_deref().is_some_and(has_equation))
            }
            _ => self.text.as_deref().is_some_and(has_equation),
        }
    }

    /// The element of a shape with equations, with the one for readers that do not know them.
    pub(super) fn write_equations(&self, element: Element) -> Element {
        let known = self.equations.as_deref().filter(|known| known.is_of(self));
        let fallback = match known {
            Some(known) => {
                let mut fallback = known.fallback.clone();
                let to = self.transform();
                fallback.elements_mut().for_each(|other| self.move_other_form(other, known.transform, to));
                fallback
            }
            None => {
                let mut plain = element.clone();
                write_out(&mut plain);
                return compatibility::alternate(Ns::A14, element, Some(plain));
            }
        };
        let mut written = compatibility::alternate(Ns::A14, element, None);
        written.push(fallback);
        written
    }
}
