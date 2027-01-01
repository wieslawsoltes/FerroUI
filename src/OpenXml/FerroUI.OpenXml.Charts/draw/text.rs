//! The texts of a chart: what they inherit, and their layout.

use super::Canvas;
use crate::model::ChartText;
use ferroui_drawingml::drawing::{Group, Scene};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::text::{
    BodyProperties, CharacterProperties, Field, ListStyle, Paragraph, ParagraphProperties, TextAlignment, TextBody,
    TextFont, TextInput, TextLayout, TextWrap, VerticalText,
};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_openxml::units::emu_to_pixels;
use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;

/// A width that no line reaches.
const UNLIMITED: f64 = 1e5;

/// How a text looks, after everything it inherits.
#[derive(Clone, Debug, Default)]
pub(crate) struct TextLook {
    pub characters: CharacterProperties,
    /// The turn in degrees clockwise; `None` where the text may be turned to fit.
    pub turn: Option<f64>,
    pub is_stacked: bool,
    pub alignment: Option<TextAlignment>,
}

/// A text in lines. Its box starts at the origin.
#[derive(Clone, Default)]
pub(crate) struct Block {
    pub scene: Rc<Scene>,
    pub size: Size,
}

/// The characters that the first paragraph of a text says for all.
fn characters(body: &TextBody) -> Option<&CharacterProperties> {
    body.paragraphs.first()?.properties.characters.as_deref()
}

/// The turn of a text in degrees, from its angle and its direction.
fn turn_of(properties: &BodyProperties) -> Option<f64> {
    // An angle beyond every turn stands for the automatic one.
    let angle = properties.rotation.map(|angle| f64::from(angle) / 60_000.0).filter(|angle| angle.abs() <= 360.0);
    match properties.vertical() {
        VerticalText::Rotated90 | VerticalText::EastAsian => Some(angle.unwrap_or(0.0) + 90.0),
        VerticalText::Rotated270 => Some(angle.unwrap_or(0.0) - 90.0),
        _ => angle,
    }
}

impl TextLook {
    /// The look with what a text body says for the whole text over it.
    pub fn with(&self, body: Option<&TextBody>) -> Self {
        let Some(body) = body else { return self.clone() };
        let mut look = self.clone();
        if let Some(own) = characters(body) {
            look.characters.apply(own);
        }
        look.turn = turn_of(&body.properties).or(look.turn);
        look.is_stacked |=
            matches!(body.properties.vertical(), VerticalText::Stacked | VerticalText::StackedRightToLeft);
        look.alignment =
            body.paragraphs.first().and_then(|paragraph| paragraph.properties.alignment).or(look.alignment);
        look
    }

    pub fn with_bold(mut self) -> Self {
        self.characters.bold = Some(true);
        self
    }
}

/// What the texts of a chart have that say nothing.
pub(crate) fn base_look(color: ferroui_drawingml::color::DrawingColor) -> TextLook {
    TextLook {
        characters: CharacterProperties {
            size: Some(1000),
            fill: Some(Fill::Solid(color)),
            latin: Some(TextFont::new("+mn-lt")),
            east_asian: Some(TextFont::new("+mn-ea")),
            complex: Some(TextFont::new("+mn-cs")),
            ..CharacterProperties::default()
        },
        ..TextLook::default()
    }
}

impl Block {
    /// The box of the block when it is turned.
    pub fn turned(&self, degrees: f64) -> Size {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (sin, cos) = (sin.abs(), cos.abs());
        Size::new(
            self.size.width * cos + self.size.height * sin,
            self.size.width * sin + self.size.height * cos,
        )
    }

    /// Draws the block turned, with its middle at a point.
    pub fn draw(&self, scene: &mut Scene, center: Point, degrees: f64) {
        let to_middle = Matrix::create_translation(-self.size.width / 2.0, -self.size.height / 2.0);
        let transform = if degrees == 0.0 {
            // Whole pixels keep the letters sharp.
            let corner =
                Point::new((center.x - self.size.width / 2.0).round(), (center.y - self.size.height / 2.0).round());
            Matrix::create_translation(corner.x, corner.y)
        } else {
            to_middle
                * Matrix::create_rotation(degrees.to_radians())
                * Matrix::create_translation(center.x, center.y)
        };
        scene.group(Group { transform: Some(transform), content: Rc::clone(&self.scene), ..Group::default() });
    }

    /// Draws the block in the middle of a rectangle.
    pub fn draw_in(&self, scene: &mut Scene, area: Rect, degrees: f64) {
        self.draw(scene, area.center(), degrees);
    }
}

impl Canvas<'_> {
    /// Lays out a text. It wraps at `width`, when there is one.
    pub fn text_block(
        &self,
        body: &TextBody,
        look: &TextLook,
        width: Option<f64>,
        field: &dyn Fn(&Field) -> Option<String>,
    ) -> Block {
        let level = ParagraphProperties {
            alignment: look.alignment.or(Some(TextAlignment::Center)),
            characters: Some(Arc::new(look.characters.clone())),
            ..ParagraphProperties::default()
        };
        let styles = ListStyle { default: Some(Arc::new(level)), ..ListStyle::default() };
        let properties = BodyProperties {
            wrap: Some(if width.is_some() { TextWrap::Square } else { TextWrap::None }),
            vertical: look.is_stacked.then_some(VerticalText::Stacked),
            left: Some(0),
            top: Some(0),
            right: Some(0),
            bottom: Some(0),
            ..BodyProperties::default()
        };
        let area = Rect::new(0.0, 0.0, width.unwrap_or(UNLIMITED).max(1.0), UNLIMITED);
        let layout = TextLayout::new(
            self.text,
            TextInput { body, properties: &properties, styles: &styles, fonts: &self.painter.context.theme.fonts, area, field },
        );
        let bounds = layout.bounds();
        let mut scene = Scene::new();
        scene.transformed(
            &Rc::new(self.painter.text(&layout, 0.0)),
            Matrix::create_translation(-bounds.x, -bounds.y),
        );
        Block { scene: Rc::new(scene), size: bounds.size() }
    }

    /// Lays out a text that has one look. Its lines may be longer than `width`, for no word of it
    /// goes on in the next line.
    pub fn plain_block(&self, text: &str, look: &TextLook, width: Option<f64>) -> Block {
        if text.is_empty() {
            return Block::default();
        }
        let block = |text: &str, width| self.text_block(&TextBody::new(text), look, width, &|_| None);
        let natural = block(text, None);
        let Some(width) = width.filter(|width| *width < natural.size.width) else { return natural };
        let words = || text.split_whitespace().filter(|word| word.len() < text.len());
        let Some(longest) = words().max_by_key(|word| word.chars().count()) else { return natural };
        block(text, Some(width.max(block(longest, None).size.width + 0.5)))
    }

    /// Lays out a text that is typed in or comes from a cell. What the paragraphs of a typed text
    /// say for their characters counts for the whole text.
    pub fn chart_text(
        &self,
        text: &ChartText,
        look: &TextLook,
        width: Option<f64>,
        field: &dyn Fn(&Field) -> Option<String>,
    ) -> Block {
        match text {
            ChartText::Rich(body) => self.rich_block(body, look, width, field),
            ChartText::Cell { text, .. } => self.plain_block(text, look, width),
        }
    }

    pub fn rich_block(
        &self,
        body: &TextBody,
        look: &TextLook,
        width: Option<f64>,
        field: &dyn Fn(&Field) -> Option<String>,
    ) -> Block {
        let look = look.with(Some(body));
        self.text_block(&with_own_characters(body), &look, width, field)
    }

    /// The room a line of a text takes.
    pub fn line_height(&self, look: &TextLook) -> f64 {
        self.plain_block("0", look, None).size.height
    }

    /// The insets of a text in its box: those of a shape.
    pub fn text_insets() -> Size {
        let (horizontal, vertical) = BodyProperties::INSETS;
        Size::new(emu_to_pixels(horizontal) / 2.0, emu_to_pixels(vertical) / 2.0)
    }
}

/// The text with the characters of each paragraph on its runs: in a chart they have an effect.
fn with_own_characters(body: &TextBody) -> Cow<'_, TextBody> {
    let says = |paragraph: &Arc<Paragraph>| paragraph.properties.characters.is_some();
    if body.paragraphs.iter().skip(1).all(|paragraph| !says(paragraph)) {
        return Cow::Borrowed(body);
    }
    let mut body = body.clone();
    for paragraph in &mut body.paragraphs {
        let Some(base) = paragraph.properties.characters.clone() else { continue };
        for run in &mut Arc::make_mut(paragraph).runs {
            Arc::make_mut(&mut run.properties).inherit(&base);
        }
    }
    Cow::Owned(body)
}
