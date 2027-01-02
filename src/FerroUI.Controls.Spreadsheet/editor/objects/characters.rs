//! The texts of shapes and charts with the commands that format cells.

use super::Objects;
use crate::colors::{from_palette, to_palette};
use crate::grid::ShapeCaret;
use crate::objects::{first_shape, markup_of};
use ferroui_controls_office::PaletteColor;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill as ShapeFill;
use ferroui_drawingml::text::{
    BodyProperties, CharacterProperties, StrikeKind, TextAlignment, TextAnchor, TextBody, TextFont, TextWrap, UnderlineKind,
};
use ferroui_openxml::{Element, Ns};
use ferroui_spreadsheet_core::style::{
    CellStyle, Exact, Fill, FontPosition, FontScheme, HorizontalAlignment, PatternType, StyleChange, Underline, VerticalAlignment,
};
use ferroui_spreadsheet_core::Workbook;
use std::sync::Arc;

/// The size of a text in a shape that does not say one, in hundredths of a point.
const USUAL_SIZE: i32 = 1_100;
/// How far raised and lowered texts are from the line, in thousandths of a percent.
const RAISED: i32 = 30_000;
const LOWERED: i32 = -25_000;

const ALIGNMENTS: [(HorizontalAlignment, TextAlignment); 5] = [
    (HorizontalAlignment::Left, TextAlignment::Left),
    (HorizontalAlignment::Center, TextAlignment::Center),
    (HorizontalAlignment::Right, TextAlignment::Right),
    (HorizontalAlignment::Justify, TextAlignment::Justify),
    (HorizontalAlignment::Distributed, TextAlignment::Distribute),
];

const ANCHORS: [(VerticalAlignment, TextAnchor); 3] = [
    (VerticalAlignment::Top, TextAnchor::Top),
    (VerticalAlignment::Center, TextAnchor::Center),
    (VerticalAlignment::Bottom, TextAnchor::Bottom),
];

/// A color of a cell for a text of a drawing. The automatic one is that of the texts of the theme.
fn drawing_color(color: ferroui_spreadsheet_core::style::Color, workbook: &Workbook) -> DrawingColor {
    let dark = ferroui_drawingml::color::SchemeColor::Slot(ferroui_drawingml::color::SchemeSlot::Dark1);
    let color = to_palette(color, |color| workbook.palette.resolve(color));
    color.to_drawing().unwrap_or_else(|| DrawingColor::scheme(dark))
}

/// The characters that are selected in a text, or the look of what is typed next.
fn characters_at(body: &TextBody, caret: &ShapeCaret) -> Arc<CharacterProperties> {
    let range = caret.range();
    let place = match range.is_empty() {
        true => range.start,
        false => body.next_caret(range.start, true),
    };
    let own = || body.paragraphs.get(place.paragraph).map(|paragraph| paragraph.properties_at(place.offset));
    caret.typed.clone().or_else(own).unwrap_or_default()
}

/// What a change of the format of cells changes of characters.
struct Characters<'a> {
    change: &'a StyleChange,
    color: Option<DrawingColor>,
}

impl Characters<'_> {
    fn is_empty(&self) -> bool {
        let Self { change, color } = self;
        let (is_font, is_line) = (change.font_name.is_some() || change.font_scheme.is_some(), change.underline.is_some());
        let is_face = change.bold.is_some() || change.italic.is_some() || change.strikethrough.is_some();
        color.is_none() && !is_font && !is_line && !is_face && change.font_size.is_none() && change.position.is_none()
    }

    fn apply(&self, characters: &mut CharacterProperties) {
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

/// Changes the text of a shape, where it has one.
pub(super) fn change_text(shape: &mut Element, change: &dyn Fn(&mut TextBody)) {
    let Some(old) = shape.child_mut(Ns::XDR, "txBody") else { return };
    let mut body = TextBody::read(old);
    change(&mut body);
    *old = body.write(Ns::XDR, "txBody");
}

impl Objects {
    /// The text of the first selected shape.
    pub(super) fn text(&self) -> Option<TextBody> {
        if self.chart().is_some() {
            return None;
        }
        if self.has_diagram() {
            return self.diagram_text();
        }
        let object = self.first().and_then(markup_of)?;
        first_shape(object.content())?.child_local("txBody").map(TextBody::read)
    }

    /// Whether what is selected has a text that can be formatted.
    pub(crate) fn has_text(&self) -> bool {
        match self.chart() {
            Some(_) => self.formatted_part().has_text(),
            None => self.text().is_some(),
        }
    }

    /// Changes the texts of the selected shapes.
    pub(super) fn change_texts(&mut self, name: &'static str, change: &dyn Fn(&mut TextBody)) {
        if self.has_diagram() {
            self.change_diagram_texts(name, false, change);
            return;
        }
        self.change_shapes(name, &|shape| change_text(shape, change));
    }

    pub(super) fn change_body(&mut self, name: &'static str, change: &dyn Fn(&mut BodyProperties)) {
        self.change_texts(name, &|body| change(Arc::make_mut(&mut body.properties)));
    }

    /// The characters of the first text, with what they are without saying it.
    pub(crate) fn characters(&self) -> Option<CharacterProperties> {
        if let Some(chart) = self.chart() {
            let part = self.formatted_part();
            return part.has_text().then(|| chart.characters_of(part));
        }
        let body = self.text()?;
        let paragraph = body.paragraphs.first()?;
        let mut characters = match (&self.chosen.caret, paragraph.runs.first(), &paragraph.end) {
            (Some(caret), ..) => CharacterProperties::clone(&characters_at(&body, caret)),
            (None, Some(run), _) => CharacterProperties::clone(&run.properties),
            (None, None, Some(end)) => CharacterProperties::clone(end),
            _ => CharacterProperties::default(),
        };
        let style = match self.has_diagram() {
            true => self.node_shape().and_then(|shape| shape.style.clone()),
            false => {
                let object = self.first().and_then(markup_of)?;
                let style = first_shape(object.content())?.child_local("style");
                style.map(ferroui_drawingml::properties::ShapeStyle::read)
            }
        };
        let color = style.and_then(|style| style.font_color);
        characters.inherit(&CharacterProperties {
            size: Some(USUAL_SIZE),
            latin: Some(TextFont::new("+mn-lt")),
            fill: color.map(ShapeFill::Solid),
            ..CharacterProperties::default()
        });
        Some(characters)
    }

    /// The format of the first text as that of a cell, for what shows the format of cells.
    pub(crate) fn cell_style(&self, mut style: CellStyle) -> Option<CellStyle> {
        let characters = self.characters()?;
        let font = &mut style.font;
        font.size = Exact(characters.points());
        if let Some(latin) = &characters.latin {
            let (name, scheme) = match &*latin.typeface {
                "+mj-lt" => (&*self.theme.fonts.major.latin, FontScheme::Major),
                "+mn-lt" => (&*self.theme.fonts.minor.latin, FontScheme::Minor),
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
        if let Some(ShapeFill::Solid(color)) = &characters.fill {
            let shown = || PaletteColor::of_color(color.resolve(&self.context().colors(None)).to_color());
            let color = from_palette(PaletteColor::from_drawing(color).unwrap_or_else(shown));
            font.color = color.unwrap_or(font.color);
        }
        style.alignment.indent = 0;
        (style.alignment.rotation, style.alignment.is_stacked) = (0, false);
        if let Some(body) = self.text() {
            let at = self.chosen.caret.as_ref().map_or(0, |caret| caret.range().start.paragraph);
            let side =
                body.paragraphs.get(at).and_then(|paragraph| paragraph.properties.alignment).unwrap_or(TextAlignment::Left);
            let side = ALIGNMENTS.iter().find(|known| known.1 == side).map_or(HorizontalAlignment::Justify, |known| known.0);
            let anchor = body.properties.anchor();
            let anchor = ANCHORS.iter().find(|known| known.1 == anchor).map_or(VerticalAlignment::Top, |known| known.0);
            (style.alignment.horizontal, style.alignment.vertical) = (side, anchor);
            style.alignment.wrap = body.properties.wraps();
        }
        Some(style)
    }

    /// Formats the texts of the selected shapes, or of a part of a chart, as a command does cells.
    pub(crate) fn format(&mut self, name: &'static str, workbook: &Workbook, change: &StyleChange) {
        if let Some(fill) = &change.fill {
            let color = match fill {
                Fill::Pattern { pattern: PatternType::None, .. } => None,
                Fill::Pattern { foreground, .. } => Some(*foreground),
                Fill::Gradient(gradient) => gradient.stops.first().map(|stop| stop.1),
            };
            self.fill(&color.map_or(ShapeFill::None, |color| ShapeFill::Solid(drawing_color(color, workbook))));
        }
        let color = change.font_color.map(|color| drawing_color(color, workbook));
        let characters = Characters { change, color };
        if self.chart().is_some() {
            if !characters.is_empty() {
                self.change_chart(name, |chart, space, part| {
                    chart.change_characters(space, part, &|own, _| characters.apply(own))
                });
            }
            return;
        }
        let side = change
            .horizontal
            .map(|side| ALIGNMENTS.iter().find(|known| known.0 == side).map_or(TextAlignment::Left, |known| known.1));
        let anchor = change.vertical.and_then(|side| ANCHORS.iter().find(|known| known.0 == side)).map(|known| known.1);
        if characters.is_empty() && side.is_none() && anchor.is_none() && change.wrap.is_none() {
            return;
        }
        let range = self.chosen.caret.as_ref().map(ShapeCaret::range);
        let is_caret = range.is_some_and(|range| range.is_empty());
        if let Some(caret) = self.chosen.caret.clone().filter(|_| is_caret && !characters.is_empty()) {
            // Nothing is selected in the text, so it is for what is typed next.
            if let Some(body) = self.text() {
                let mut typed = characters_at(&body, &caret);
                characters.apply(Arc::make_mut(&mut typed));
                self.then.push(Box::new(move |editor| editor.grid().set_typed_characters(Arc::clone(&typed))));
            }
            if side.is_none() && anchor.is_none() && change.wrap.is_none() {
                return;
            }
        }
        let change_body = |body: &mut TextBody| {
            let range = range.unwrap_or_else(|| body.all());
            if !characters.is_empty() && !is_caret {
                body.change_characters(range, |own| characters.apply(own));
            }
            if side.is_some() {
                body.change_paragraphs(range, |paragraph| paragraph.alignment = side);
            }
            if anchor.is_some() || change.wrap.is_some() {
                let properties = Arc::make_mut(&mut body.properties);
                properties.anchor = anchor.or(properties.anchor);
                if let Some(wraps) = change.wrap {
                    properties.wrap = Some(if wraps { TextWrap::Square } else { TextWrap::None });
                }
            }
        };
        if self.has_diagram() {
            self.change_diagram_texts(name, change.font_size.is_some(), &change_body);
        } else {
            self.change_texts(name, &change_body);
        }
    }
}
