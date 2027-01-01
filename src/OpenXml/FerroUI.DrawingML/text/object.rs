//! What stands in a text and is no text, such as an equation. This crate does not know how it looks:
//! whoever does gives its [`TextObjects`] to the layout.

use super::CharacterProperties;
use crate::drawing::Scene;
use crate::theme::FontScheme;
use ferroui_document_text::InlineObject;
use ferroui_geometry::Point;
use ferroui_openxml::xml::Node;
use ferroui_openxml::{Element, Ns};
use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;

/// An object of a text that is laid out for its place.
pub trait TextObject {
    /// The room it takes on its line.
    fn room(&self) -> InlineObject;

    /// Draws it with its left edge at `origin`, which is on the baseline.
    fn draw(&self, scene: &mut Scene, origin: Point);

    /// The object itself, for those who know what it is.
    fn as_any(&self) -> &dyn Any;
}

/// An object to lay out.
#[derive(Clone, Copy)]
pub struct ObjectInput<'a> {
    pub element: &'a Arc<Element>,
    /// What its text has when it says nothing itself.
    pub properties: &'a CharacterProperties,
    pub fonts: &'a FontScheme,
    /// How large it is of its own size, in a text that shrinks to fit into its shape.
    pub scale: f64,
    /// The width of the lines; infinite in a text that does not wrap.
    pub width: f64,
}

/// Lays out the objects of a text.
pub trait TextObjects {
    /// `None` for an object that is not known, whose letters are shown.
    fn lay_out(&self, input: &ObjectInput<'_>) -> Option<Rc<dyn TextObject>>;
}

/// The properties of text in an object, which are those of its first run that has some.
pub(super) fn properties_of(element: &Element) -> CharacterProperties {
    let mut found = None;
    element.visit(&mut |child| {
        if found.is_none() && child.is(Ns::A, "rPr") {
            found = Some(CharacterProperties::read(child));
        }
    });
    found.unwrap_or_default()
}

/// Changes the properties of all text in an object.
pub(super) fn change_properties(element: &mut Element, change: &mut dyn FnMut(&mut CharacterProperties)) {
    for child in element.elements_mut() {
        change_properties(child, change);
    }
    if element.is(Ns::A, "rPr") {
        let mut properties = CharacterProperties::read(element);
        change(&mut properties);
        *element = properties.write("rPr");
    } else if element.is(Ns::M, "r") && element.child(Ns::A, "rPr").is_none() {
        let mut properties = CharacterProperties::default();
        change(&mut properties);
        let own = properties.write("rPr");
        let before = element.children.iter().position(|child| match child {
            Node::Element(child) => !child.is(Ns::M, "rPr"),
            _ => false,
        });
        let index = before.unwrap_or(element.children.len());
        element.children.insert(index, Node::Element(own));
    }
}
