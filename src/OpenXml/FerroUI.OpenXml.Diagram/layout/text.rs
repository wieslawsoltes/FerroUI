//! The texts of the shapes: which paragraphs a layout node shows, how they look at a font size, and
//! how much room they need.

use super::graph::Graph;
use super::tree::PresentationNode;
use crate::model::{DataModel, ParameterKind};
use ferroui_document_text::{LineOptions, ShapedParagraph, TextContext};
use ferroui_drawingml::text::{
    BodyProperties, Bullet, CharacterProperties, ListStyle, Paragraph, ParagraphProperties,
    TextAlignment, TextAnchor, TextBody, TextInput, TextLayout, TextSpacing,
};
use ferroui_drawingml::theme::FontScheme;
use ferroui_drawingml::xml::Named;
use ferroui_geometry::Rect;
use std::sync::Arc;

/// The texts are measured once at this size in points; other sizes are in proportion.
const REFERENCE: f64 = 100.0;
/// The size of the second level as a part of that of the first one.
const SECONDARY: f64 = 0.78;
/// How much smaller than the text its room may be, for what was lost by rounding.
const TOLERANCE: f64 = 0.05;

/// The sizes of the characters in points: of the first level, and of those under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FontSizes {
    pub primary: f64,
    pub secondary: f64,
    /// Whether a constraint gives the second size.
    pub has_secondary: bool,
}

impl FontSizes {
    pub fn new(primary: f64, secondary: Option<f64>) -> Self {
        let derived = (primary * SECONDARY).round().max(1.0);
        let has_secondary = secondary.is_some();
        Self {
            primary,
            secondary: secondary.unwrap_or(derived),
            has_secondary,
        }
    }
}

struct MeasuredParagraph {
    shaped: ShapedParagraph,
    /// The height of a line at the reference size, and without the line spacing.
    line: f64,
    natural: f64,
}

/// The text of a layout node.
pub(crate) struct NodeText {
    /// The paragraphs with their own formats, and with a level for each.
    body: TextBody,
    levels: Vec<usize>,
    /// The levels from this one on have bullets.
    bullet_level: usize,
    pub anchor: TextAnchor,
    alignment: TextAlignment,
    parent_alignment: TextAlignment,
    spacing: Spacing,
    pub vertical: Option<ferroui_drawingml::text::VerticalText>,
    /// The characters keep their sizes: those of all paragraphs, and those of each.
    pub keeps_sizes: bool,
    kept: Vec<bool>,
    measured: Vec<MeasuredParagraph>,
}

#[derive(Clone, Copy)]
struct Spacing {
    line_parent: i32,
    line_children: i32,
    after_parent: i32,
    after_children: i32,
}

/// How much room a text takes at a width.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TextRoom {
    pub height: f64,
    /// A word is wider than the lines.
    pub breaks_words: bool,
}

impl NodeText {
    /// The text of a node that shows points; none when they have no texts.
    pub fn new(
        data: &DataModel,
        graph: &Graph,
        node: &PresentationNode<'_>,
        context: &TextContext,
        fonts: &FontScheme,
    ) -> Option<Self> {
        let depth = |&shown: &usize| graph.nodes[shown].depth;
        let first = node.shown.iter().map(depth).min()?;
        let number = |kind, default: i32| {
            let value = node
                .parameter(kind)
                .and_then(|text| text.trim().parse::<f64>().ok());
            value.map_or(default, |value| value.clamp(-1_000.0, 1_000.0) as i32)
        };
        // The texts under the first one are one level in; where a shape has only the children, they
        // can start with a bullet at once.
        let bullet_level = number(ParameterKind::StartBulletLevel, 2).clamp(1, 9) as usize;
        let shift = 2_usize.saturating_sub(bullet_level);
        let (mut paragraphs, mut levels, mut kept) = (Vec::new(), Vec::new(), Vec::new());
        for &shown in &node.shown {
            let found = &graph.nodes[shown];
            let Some(point) = found.point.map(|point| &data.points[point]) else {
                continue;
            };
            let Some(text) = &point.text else { continue };
            let keeps = node.custom.keeps_text || point.keeps_text_size();
            let level = (found.depth - first + shift).min(8);
            for paragraph in &text.paragraphs {
                paragraphs.push(own_paragraph(paragraph, level, keeps));
                levels.push(level);
                kept.push(keeps);
            }
        }
        if levels.is_empty() {
            return None;
        }
        let has_children = levels.iter().any(|&level| level > 0);
        let name = |kind| node.parameter(kind);
        let alignment = |kind, default| {
            name(kind)
                .and_then(TextAlignment::from_name)
                .unwrap_or(default)
        };
        let parent = alignment(ParameterKind::ParentTextAlignment, TextAlignment::Center);
        let shape = alignment(ParameterKind::ShapeTextAlignment, TextAlignment::Left);
        let anchor = |kind, default| match name(kind) {
            Some("t") => TextAnchor::Top,
            Some("mid") => TextAnchor::Center,
            Some("b") => TextAnchor::Bottom,
            _ => default,
        };
        let mut text = Self {
            body: TextBody {
                paragraphs,
                ..TextBody::default()
            },
            levels,
            bullet_level: 2 - shift,
            anchor: if has_children {
                anchor(
                    ParameterKind::TextAnchorVerticalWithChildren,
                    TextAnchor::Top,
                )
            } else {
                anchor(ParameterKind::TextAnchorVertical, TextAnchor::Center)
            },
            alignment: shape,
            parent_alignment: if has_children { shape } else { parent },
            spacing: Spacing {
                line_parent: number(ParameterKind::LineSpacingParent, 90) * 1_000,
                line_children: number(ParameterKind::LineSpacingChildren, 90) * 1_000,
                after_parent: number(ParameterKind::ParagraphSpacingParent, 35) * 1_000,
                after_children: number(ParameterKind::ParagraphSpacingChildren, 15) * 1_000,
            },
            vertical: None,
            keeps_sizes: node.custom.keeps_text,
            kept,
            measured: Vec::new(),
        };
        text.measure_at_reference(context, fonts);
        Some(text)
    }

    /// Whether there is nothing to read in the text.
    pub fn is_empty(&self) -> bool {
        self.body
            .paragraphs
            .iter()
            .all(|paragraph| paragraph.is_empty())
    }

    /// How a level looks at font sizes.
    fn level(&self, level: usize, sizes: FontSizes) -> ParagraphProperties {
        let size = self.size_of(level, sizes);
        let is_parent = level == 0;
        let has_bullet = level > 0;
        let step = bullet_step(size) * level as i64;
        let spacing = self.spacing;
        let (line, after) = if is_parent {
            (spacing.line_parent, spacing.after_parent)
        } else {
            (spacing.line_children, spacing.after_children)
        };
        ParagraphProperties {
            level: Some(level as u8),
            margin_start: Some(step),
            indent: Some(if has_bullet { -bullet_step(size) } else { 0 }),
            alignment: Some(if is_parent {
                self.parent_alignment
            } else {
                self.alignment
            }),
            default_tab: Some((size * 44_450.0).round() as i64),
            line_spacing: Some(TextSpacing::Percent(line)),
            space_before: Some(TextSpacing::Percent(0)),
            space_after: Some(TextSpacing::Percent(after)),
            bullet: Some(if has_bullet {
                Bullet::Character("\u{2022}".into())
            } else {
                Bullet::None
            }),
            characters: Some(Arc::new(CharacterProperties {
                size: Some((size * 100.0).round() as i32),
                kerning: Some(1_200),
                ..CharacterProperties::default()
            })),
            ..ParagraphProperties::default()
        }
    }

    /// The points of a level. Where there are only children, those of the first level are as big as
    /// a parent would be, when nothing else is said.
    fn size_of(&self, level: usize, sizes: FontSizes) -> f64 {
        let is_first = level == 0 || !sizes.has_secondary && level + self.bullet_level < 3;
        if is_first {
            sizes.primary
        } else {
            sizes.secondary
        }
    }

    fn styles(&self, sizes: FontSizes) -> ListStyle {
        let mut styles = ListStyle::default();
        for level in 0..9 {
            *styles.level_mut(level) = self.level(level, sizes);
        }
        styles
    }

    /// Shapes the paragraphs at the reference size, and those that keep their sizes with them.
    fn measure_at_reference(&mut self, context: &TextContext, fonts: &FontScheme) {
        self.measured = self.measure_with(REFERENCE, context, fonts);
        if self.kept.contains(&true) {
            // Characters without a size have the one that most texts have.
            let own = self.measure_with(18.0, context, fonts);
            let places = self.measured.iter_mut().zip(own).zip(&self.kept);
            for ((place, own), _) in places.filter(|(_, keeps)| **keeps) {
                *place = own;
            }
        }
    }

    fn measure_with(
        &self,
        size: f64,
        context: &TextContext,
        fonts: &FontScheme,
    ) -> Vec<MeasuredParagraph> {
        let styles = self.styles(FontSizes::new(size, Some(size)));
        let properties = BodyProperties::default();
        let layout = TextLayout::new(
            context,
            TextInput {
                body: &self.body,
                properties: &properties,
                styles: &styles,
                fonts,
                area: Rect::new(0.0, 0.0, 1e7, 1e7),
                field: &|_| None,
            },
        );
        let mut measured: Vec<MeasuredParagraph> = layout
            .paragraphs
            .into_iter()
            .map(|paragraph| MeasuredParagraph {
                shaped: paragraph.shaped,
                line: 0.0,
                natural: 0.0,
            })
            .collect();
        for line in &layout.lines {
            if let Some(paragraph) = measured.get_mut(line.paragraph) {
                paragraph.line = paragraph.line.max(line.height);
                paragraph.natural = paragraph.natural.max(line.ascent + line.descent);
            }
        }
        measured
    }

    /// The room that the text takes between edges that are `width` pixels apart.
    pub fn measure(&self, context: &TextContext, sizes: FontSizes, width: f64) -> TextRoom {
        let mut room = TextRoom {
            height: 0.0,
            breaks_words: false,
        };
        let count = self.measured.len();
        for (index, paragraph) in self.measured.iter().enumerate() {
            let level = self.levels[index];
            let size = self.size_of(level, sizes);
            // Characters that keep their sizes were measured with them.
            let scale = if self.kept[index] {
                1.0
            } else {
                size / REFERENCE
            };
            let edge = (bullet_step(size) * level as i64) as f64 / 9_525.0;
            let available = width - edge;
            if scale <= 0.0 {
                continue;
            }
            if paragraph.shaped.min_width() * scale > available + TOLERANCE {
                room.breaks_words = true;
            }
            let options = LineOptions::new((available / scale).max(0.1));
            let lines = paragraph.shaped.break_lines(context, &options).len().max(1);
            room.height += paragraph.line * scale * lines as f64;
            if index + 1 < count {
                let after = if level == 0 {
                    self.spacing.after_parent
                } else {
                    self.spacing.after_children
                };
                room.height += paragraph.natural * scale * f64::from(after) / 100_000.0;
            }
        }
        room
    }

    /// Whether the text fits into a room in pixels.
    pub fn fits(&self, context: &TextContext, sizes: FontSizes, width: f64, height: f64) -> bool {
        let room = self.measure(context, sizes, width);
        !room.breaks_words && room.height <= height + TOLERANCE
    }

    /// The text of the shape, with everything that the layout decided written into it. The insets
    /// are in points: left, top, right, bottom.
    pub fn write(&self, sizes: FontSizes, insets: [f64; 4]) -> TextBody {
        let emu = |points: f64| Some((points * 12_700.0).round() as i64);
        let properties = BodyProperties {
            outer_spacing: Some(false),
            vertical: Some(
                self.vertical
                    .unwrap_or(ferroui_drawingml::text::VerticalText::Horizontal),
            ),
            wrap: Some(ferroui_drawingml::text::TextWrap::Square),
            left: emu(insets[0]),
            top: emu(insets[1]),
            right: emu(insets[2]),
            bottom: emu(insets[3]),
            columns: Some(1),
            column_spacing: Some(1_270),
            anchor: Some(self.anchor),
            is_centered: Some(false),
            autofit: Some(ferroui_drawingml::text::Autofit::None),
            ..BodyProperties::default()
        };
        let paragraphs = self
            .body
            .paragraphs
            .iter()
            .zip(&self.levels)
            .map(|(own, &level)| {
                let base = self.level(level, sizes);
                let characters = base.characters.clone().unwrap_or_default();
                let mut paragraph = Paragraph::clone(own);
                let mut format = ParagraphProperties::clone(&paragraph.properties);
                format.inherit(&base);
                format.characters = None;
                paragraph.properties = Arc::new(format);
                for run in &mut paragraph.runs {
                    let mut own = CharacterProperties::clone(&run.properties);
                    own.inherit(&characters);
                    run.properties = Arc::new(own);
                }
                let mut end = paragraph.end.as_deref().cloned().unwrap_or_default();
                end.inherit(&characters);
                paragraph.end = paragraph.runs.is_empty().then(|| Arc::new(end));
                Arc::new(paragraph)
            });
        TextBody {
            properties: Arc::new(properties),
            list_style: Arc::default(),
            paragraphs: paragraphs.collect(),
        }
    }
}

/// A paragraph of the data with its level, and without the sizes of its characters when the layout
/// gives them.
fn own_paragraph(paragraph: &Arc<Paragraph>, level: usize, keeps_sizes: bool) -> Arc<Paragraph> {
    let mut own = Paragraph::clone(paragraph);
    let mut properties = ParagraphProperties::clone(&own.properties);
    properties.level = Some(level as u8);
    properties.characters = None;
    own.properties = Arc::new(properties);
    if !keeps_sizes {
        let without_size = |characters: &mut Arc<CharacterProperties>| {
            if characters.size.is_some() {
                let mut changed = CharacterProperties::clone(characters);
                changed.size = None;
                *characters = Arc::new(changed);
            }
        };
        own.runs
            .iter_mut()
            .for_each(|run| without_size(&mut run.properties));
        own.end.iter_mut().for_each(without_size);
    }
    Arc::new(own)
}

/// How far the text of a level with a bullet is from that of the level above it, in EMU.
fn bullet_step(points: f64) -> i64 {
    let steps = match points {
        points if points < 12.0 => 1,
        points if points < 16.0 => 2,
        points if points < 20.0 => 3,
        points if points < 28.0 => 4,
        _ => 5,
    };
    steps * 57_150
}
