//! Shapes, lines and pictures among the drawings of a worksheet: what they are as markup, and changes
//! of how they look.

use crate::DrawingObject;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill as ShapeFill;
use ferroui_drawingml::properties::{edit, ShapeProperties, ShapeStyle};
use ferroui_drawingml::text::{CharacterProperties, StrikeKind, TextAlignment, TextAnchor, TextBody, TextFont, UnderlineKind};
use ferroui_openxml::{Element, Ns};
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent};
use ferroui_spreadsheet_core::style::{
    Exact, Font, FontPosition, FontScheme, HorizontalAlignment, StyleChange, Underline, VerticalAlignment,
};
use ferroui_spreadsheet_core::Worksheet;
use std::sync::Arc;

/// The size of a text in a shape that does not say one, in hundredths of a point.
pub const USUAL_TEXT_SIZE: i32 = 1_100;
/// A name that no drawing of the worksheet has, such as `Chart 2`.
pub fn free_drawing_name(sheet: &Worksheet, stem: &str) -> Arc<str> {
    let is_free = |name: &str| sheet.drawings.iter().all(|drawing| &*drawing.name != name);
    (1..).map(|number| format!("{stem} {number}")).find(|name| is_free(name)).unwrap_or_default().into()
}

/// The object of a file that a drawing shows, where it is not a picture.
pub fn object_of(drawing: &Drawing) -> Option<&DrawingObject> {
    match &drawing.content {
        DrawingContent::Other(payload) => payload.as_any().downcast_ref(),
        DrawingContent::Picture(_) | DrawingContent::Slicer(_) | DrawingContent::Control(_) => None,
    }
}

/// Changes the shapes, lines and pictures of an object: itself, or the members of a group.
pub fn each_shape(element: &mut Element, change: &dyn Fn(&mut Element)) {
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
pub fn markup_of(drawing: &Drawing) -> Option<DrawingObject> {
    match &drawing.content {
        DrawingContent::Picture(picture) => Some(DrawingObject::of_picture(picture)),
        DrawingContent::Other(_) => object_of(drawing).cloned(),
        DrawingContent::Slicer(_) | DrawingContent::Control(_) => None,
    }
}

/// Whether a drawing is a picture, also one with effects or a border.
pub fn is_picture(drawing: &Drawing) -> bool {
    match &drawing.content {
        DrawingContent::Picture(_) => true,
        DrawingContent::Other(_) => object_of(drawing).is_some_and(|object| object.content().local == "pic"),
        DrawingContent::Slicer(_) | DrawingContent::Control(_) => false,
    }
}

pub fn change_drawing(drawing: &mut Drawing, change: &dyn Fn(&mut Element)) {
    let Some(object) = markup_of(drawing).filter(|object| object.chart().is_none()) else { return };
    drawing.content = DrawingContent::Other(Arc::new(object.with_changes(|element| each_shape(element, change))));
}

/// Changes what the properties of a shape, a line or a picture say of its look.
pub fn change_look(shape: &mut Element, change: impl FnOnce(&mut ShapeProperties)) {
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

/// The first shape, line or picture of an object: itself, or a member of a group.
pub fn first_shape(element: &Element) -> Option<&Element> {
    match &*element.local {
        "sp" | "cxnSp" | "pic" => Some(element),
        "grpSp" => element.elements().find_map(first_shape),
        "AlternateContent" => element.elements().next()?.elements().find_map(first_shape),
        _ => None,
    }
}

/// How the first selected shape looks: its own properties and the style of the theme.
pub fn look_of(drawing: Option<&Drawing>) -> (ShapeProperties, Option<ShapeStyle>, bool) {
    let Some(object) = drawing.and_then(markup_of) else { return Default::default() };
    let content = object.content();
    let properties = content.child_local("spPr").map(ShapeProperties::read).unwrap_or_default();
    (properties, content.child_local("style").map(ShapeStyle::read), content.local == "cxnSp")
}
/// How far raised and lowered texts are from the line, in thousandths of a percent.
const RAISED: i32 = 30_000;
const LOWERED: i32 = -25_000;

pub const ALIGNMENTS: [(HorizontalAlignment, TextAlignment); 5] = [
    (HorizontalAlignment::Left, TextAlignment::Left),
    (HorizontalAlignment::Center, TextAlignment::Center),
    (HorizontalAlignment::Right, TextAlignment::Right),
    (HorizontalAlignment::Justify, TextAlignment::Justify),
    (HorizontalAlignment::Distributed, TextAlignment::Distribute),
];

pub const ANCHORS: [(VerticalAlignment, TextAnchor); 3] = [
    (VerticalAlignment::Top, TextAnchor::Top),
    (VerticalAlignment::Center, TextAnchor::Center),
    (VerticalAlignment::Bottom, TextAnchor::Bottom),
];

/// What a change of the format of cells changes of characters.
#[derive(Clone, Debug)]
pub struct CharacterChange<'a> {
    pub change: &'a StyleChange,
    /// The color of the font in the drawing.
    pub color: Option<DrawingColor>,
}

impl CharacterChange<'_> {
    pub fn is_empty(&self) -> bool {
        let Self { change, color } = self;
        let (is_font, is_line) = (change.font_name.is_some() || change.font_scheme.is_some(), change.underline.is_some());
        let is_face = change.bold.is_some() || change.italic.is_some() || change.strikethrough.is_some();
        color.is_none() && !is_font && !is_line && !is_face && change.font_size.is_none() && change.position.is_none()
    }

    pub fn apply(&self, characters: &mut CharacterProperties) {
        let change = self.change;
        let font = match change.font_scheme {
            Some(FontScheme::Major) => Some("+mj-lt"),
            Some(FontScheme::Minor) => Some("+mn-lt"),
            _ => change.font_name.as_deref(),
        };
        if let Some(name) = font {
            characters.latin = Some(TextFont::new(name));
        }
        if let Some(Exact(size)) = change.font_size {
            characters.size = Some((size * 100.0).round() as i32);
        }
        if let Some(color) = &self.color {
            characters.fill = Some(ShapeFill::Solid(color.clone()));
        }
        characters.bold = change.bold.or(characters.bold);
        characters.italic = change.italic.or(characters.italic);
        if let Some(strikes) = change.strikethrough {
            characters.strike = Some(if strikes { StrikeKind::Single } else { StrikeKind::None });
        }
        if let Some(line) = change.underline {
            characters.underline = Some(match line {
                Underline::None => UnderlineKind::None,
                Underline::Single | Underline::SingleAccounting => UnderlineKind::Single,
                Underline::Double | Underline::DoubleAccounting => UnderlineKind::Double,
            });
        }
        if let Some(position) = change.position {
            characters.baseline = Some(match position {
                FontPosition::Baseline => 0,
                FontPosition::Superscript => RAISED,
                FontPosition::Subscript => LOWERED,
            });
        }
    }
}

/// The font of cells that looks like some characters, where the theme has the fonts of headings and
/// of texts that `fonts` names. The color stays that of `font`.
pub fn font_of(characters: &CharacterProperties, fonts: (&str, &str), mut font: Font) -> Font {
    font.size = Exact(characters.points());
    if let Some(latin) = &characters.latin {
        let (name, scheme) = match &*latin.typeface {
            "+mj-lt" => (fonts.0, FontScheme::Major),
            "+mn-lt" => (fonts.1, FontScheme::Minor),
            name => (name, FontScheme::None),
        };
        (font.name, font.scheme) = (name.into(), scheme);
    }
    font.bold = characters.bold == Some(true);
    font.italic = characters.italic == Some(true);
    font.strikethrough = !matches!(characters.strike, None | Some(StrikeKind::None));
    font.underline = match characters.underline {
        None | Some(UnderlineKind::None) => Underline::None,
        Some(UnderlineKind::Double) => Underline::Double,
        _ => Underline::Single,
    };
    font.position = match characters.baseline.unwrap_or(0) {
        0 => FontPosition::Baseline,
        1.. => FontPosition::Superscript,
        _ => FontPosition::Subscript,
    };
    font
}

/// Changes the text of a shape, where it has one.
pub fn change_text(shape: &mut Element, change: &dyn Fn(&mut TextBody)) {
    let Some(old) = shape.child_mut(Ns::XDR, "txBody") else { return };
    let mut body = TextBody::read(old);
    change(&mut body);
    *old = body.write(Ns::XDR, "txBody");
}
