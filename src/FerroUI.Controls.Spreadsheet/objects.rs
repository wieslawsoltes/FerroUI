//! What the drawings of a worksheet are as markup, and changes of how they look.

use crate::charts::object_of;
use ferroui_drawingml::properties::{edit, ShapeProperties, ShapeStyle};
use ferroui_openxml::{Element, Ns};
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent};
use ferroui_spreadsheet_xlsx::DrawingObject;
use std::rc::Rc;
use std::sync::Arc;

/// A change of the markup of one shape, line or picture.
pub(crate) type Change = Rc<dyn Fn(&mut Element)>;

/// Changes the shapes, lines and pictures of an object: itself, or the members of a group.
pub(crate) fn each_shape(element: &mut Element, change: &dyn Fn(&mut Element)) {
    match &*element.local {
        "sp" | "cxnSp" | "pic" => change(element),
        "grpSp" => element.elements_mut().for_each(|member| each_shape(member, change)),
        "AlternateContent" => {
            element
                .elements_mut()
                .next()
                .into_iter()
                .flat_map(Element::elements_mut)
                .for_each(|member| each_shape(member, change));
        }
        _ => {}
    }
}

/// What a drawing shows as markup: for a picture, the one that is written for it.
pub(crate) fn markup_of(drawing: &Drawing) -> Option<DrawingObject> {
    match &drawing.content {
        DrawingContent::Picture(picture) => Some(DrawingObject::of_picture(picture)),
        DrawingContent::Other(_) => object_of(drawing).cloned(),
        DrawingContent::Slicer(_) | DrawingContent::Control(_) => None,
    }
}

/// Whether a drawing is a picture, also one with effects or a border.
pub(crate) fn is_picture(drawing: &Drawing) -> bool {
    match &drawing.content {
        DrawingContent::Picture(_) => true,
        DrawingContent::Other(_) => object_of(drawing).is_some_and(|object| object.content().local == "pic"),
        DrawingContent::Slicer(_) | DrawingContent::Control(_) => false,
    }
}

pub(crate) fn change_drawing(drawing: &mut Drawing, change: &dyn Fn(&mut Element)) {
    let Some(object) = markup_of(drawing).filter(|object| object.chart().is_none()) else { return };
    drawing.content = DrawingContent::Other(Arc::new(object.with_changes(|element| each_shape(element, change))));
}

pub(crate) fn on_properties(change: impl Fn(&mut Element) + 'static) -> Change {
    Rc::new(move |element: &mut Element| {
        if let Some(properties) = element.child_mut(Ns::XDR, "spPr") {
            change(properties);
        }
    })
}

/// Changes what the properties of a shape, a line or a picture say of its look.
pub(crate) fn change_look(shape: &mut Element, change: impl FnOnce(&mut ShapeProperties)) {
    let Some(element) = shape.child_mut(Ns::XDR, "spPr") else { return };
    let old = ShapeProperties::read(element);
    let mut new = old.clone();
    change(&mut new);
    if let Some(geometry) = new.geometry.as_ref().filter(|_| new.geometry != old.geometry) {
        edit::set_geometry(element, geometry.write());
    }
    if new.fill != old.fill {
        edit::set_fill(element, new.fill.as_ref());
    }
    if new.line != old.line {
        edit::set_line(element, new.line.as_deref());
    }
    if new.effects != old.effects {
        edit::set_effects(element, new.effects.as_deref());
    }
    if (&new.scene, &new.shape) != (&old.scene, &old.shape) {
        edit::set_three_d(element, new.scene.as_deref(), new.shape.as_deref());
    }
}

/// The same for a gallery.
pub(crate) fn on_look(change: impl Fn(&mut ShapeProperties) + 'static) -> Change {
    Rc::new(move |shape: &mut Element| change_look(shape, &change))
}

/// The first shape, line or picture of an object: itself, or a member of a group.
pub(crate) fn first_shape(element: &Element) -> Option<&Element> {
    match &*element.local {
        "sp" | "cxnSp" | "pic" => Some(element),
        "grpSp" => element.elements().find_map(first_shape),
        "AlternateContent" => element.elements().next()?.elements().find_map(first_shape),
        _ => None,
    }
}

/// How the first selected shape looks: its own properties and the style of the theme.
pub(crate) fn look_of(drawing: Option<&Drawing>) -> (ShapeProperties, Option<ShapeStyle>, bool) {
    let Some(object) = drawing.and_then(markup_of) else { return Default::default() };
    let content = object.content();
    let properties = content.child_local("spPr").map(ShapeProperties::read).unwrap_or_default();
    (properties, content.child_local("style").map(ShapeStyle::read), content.local == "cxnSp")
}
