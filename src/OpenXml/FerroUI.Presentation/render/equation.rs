//! Equations in the text of a slide.

use crate::model::SheetContext;
use ferroui_document_text::InlineObject;
use ferroui_drawingml::color::{DrawingColor, Rgba, SchemeColor};
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::ThemeContext;
use ferroui_drawingml::text::{CharacterProperties, ObjectInput, StrikeKind, TextObject, TextObjects, UnderlineKind};
use ferroui_geometry::{Matrix, Point};
use ferroui_openxml::{Element, Ns};
use ferroui_openxml_math::{Formats, LayoutOptions, Math, MathContext, MathDefaults, MathLayout, RunFormat};
use std::any::Any;
use std::rc::Rc;
use std::sync::LazyLock;

/// The settings of equations in presentations, which no file can change. The lines after the first
/// one begin where that begins.
static DEFAULTS: LazyLock<MathDefaults> =
    LazyLock::new(|| MathDefaults { wrap_indent: Some(0), ..MathDefaults::default() });

/// An equation that is laid out in a text.
pub struct LaidEquation {
    pub math: Math,
    pub layout: MathLayout,
}

impl TextObject for LaidEquation {
    fn room(&self) -> InlineObject {
        InlineObject { width: self.layout.width, ascent: self.layout.ascent, descent: self.layout.descent }
    }

    fn draw(&self, scene: &mut Scene, origin: Point) {
        scene.transformed(self.layout.scene(), Matrix::create_translation(origin.x, origin.y));
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The equation in an element of a text (`a14:m`).
pub(crate) fn equation_in(element: &Element) -> Option<&Element> {
    let is_equation = |child: &&Element| child.is(Ns::M, "oMath") || child.is(Ns::M, "oMathPara");
    element.is(Ns::A14, "m").then(|| element.elements().find(is_equation))?
}

/// Lays out the equations of a sheet, with its theme.
pub(crate) struct Equations<'a> {
    pub math: &'a MathContext,
    pub context: &'a SheetContext,
    /// Shows a dotted box where something is missing, for who edits it.
    pub shows_empty: bool,
}

impl TextObjects for Equations<'_> {
    fn lay_out(&self, input: &ObjectInput<'_>) -> Option<Rc<dyn TextObject>> {
        let math = Math::read(equation_in(input.element)?);
        let looks = Looks { input, theme: self.context.theme_context() };
        let options = LayoutOptions {
            formats: &looks,
            defaults: &DEFAULTS,
            placeholders: self.shows_empty,
            width: if math.is_display { input.width } else { f64::INFINITY },
            ..LayoutOptions::new(looks.look(input.properties))
        };
        let layout = self.math.lay_out(&math, &options);
        Some(Rc::new(LaidEquation { math, layout }))
    }
}

/// What runs of an equation look like, with what the text around it and the theme give them.
struct Looks<'a> {
    input: &'a ObjectInput<'a>,
    theme: ThemeContext<'a>,
}

impl Looks<'_> {
    fn look(&self, properties: &CharacterProperties) -> RunFormat {
        let color = |color: &DrawingColor| self.theme.resolve(color);
        let text = || color(&DrawingColor::scheme(SchemeColor::Text1));
        let fill = match &properties.fill {
            Some(Fill::Solid(own)) => color(own),
            Some(Fill::Gradient(gradient)) => gradient.stops.first().map_or_else(text, |stop| color(&stop.color)),
            Some(Fill::None) => Rgba { alpha: 0.0, ..Rgba::BLACK },
            _ => text(),
        };
        let latin = properties.latin.as_ref().map_or("+mn-lt", |font| &font.typeface);
        let family = self.input.fonts.resolve(latin, None).unwrap_or("Calibri");
        RunFormat {
            is_bold: properties.bold == Some(true),
            is_italic: properties.italic == Some(true),
            underline: !matches!(properties.underline, None | Some(UnderlineKind::None)),
            strike: !matches!(properties.strike, None | Some(StrikeKind::None)),
            highlight: properties.highlight.as_ref().map(color),
            ..RunFormat::new(properties.points() * 96.0 / 72.0 * self.input.scale, fill, family)
        }
    }
}

impl Formats for Looks<'_> {
    fn resolve(&self, properties: &Element, _base: &RunFormat) -> RunFormat {
        let mut own = CharacterProperties::read(properties);
        own.inherit(self.input.properties);
        self.look(&own)
    }
}
