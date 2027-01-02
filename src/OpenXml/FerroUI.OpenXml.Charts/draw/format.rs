//! How the parts of a chart look that have no format of their own: the 48 chart styles
//! (ECMA-376 Part 1, 21.2.2.227), which refer to the styles and colors of the theme.
//!
//! The styles are six rows of eight. In a row, the first style is gray, the second has the accent
//! colors after each other, and the others have one accent color from dark to light.

use crate::model::ChartSpace;
use ferroui_drawingml::color::{DrawingColor, SchemeColor, SchemeSlot, TransformKind};
use ferroui_drawingml::line::{Line, LineCap, LineJoin};
use ferroui_drawingml::properties::{Appearance, FontIndex, ShapeProperties, ShapeStyle, StyleReference, Styled, ThemeContext};

/// What is drawn without a format of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Object {
    ChartArea,
    PlotArea,
    /// The walls and the floor of a chart with depth.
    Wall,
    Axis,
    MajorGrid,
    MinorGrid,
    DataTable,
    /// Trendlines, error bars, drop lines and the like.
    Line,
    UpBar,
    DownBar,
    /// A title, a legend or a label: nothing around it.
    Text,
}

/// Which one of how many a series is, or a point where the points have different colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Variation {
    pub index: usize,
    pub count: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct Formats<'a> {
    pub context: ThemeContext<'a>,
    style: usize,
}

const ACCENTS: [SchemeSlot; 6] = [
    SchemeSlot::Accent1,
    SchemeSlot::Accent2,
    SchemeSlot::Accent3,
    SchemeSlot::Accent4,
    SchemeSlot::Accent5,
    SchemeSlot::Accent6,
];
/// The tints of the gray style, in thousandths of a percent.
const GRAYS: [i32; 7] = [88_500, 55_000, 75_000, 98_500, 30_000, 60_000, 80_000];

const SUBTLE: u32 = 1;
const MODERATE: u32 = 2;
const INTENSE: u32 = 3;

fn accent(index: usize) -> DrawingColor {
    DrawingColor::scheme(SchemeColor::Slot(ACCENTS[index % ACCENTS.len()]))
}

fn dark() -> DrawingColor {
    DrawingColor::scheme(SchemeColor::Slot(SchemeSlot::Dark1))
}

fn light() -> DrawingColor {
    DrawingColor::scheme(SchemeColor::Slot(SchemeSlot::Light1))
}

fn tint(color: DrawingColor, amount: i32) -> DrawingColor {
    color.with(TransformKind::Tint, amount)
}

/// The color with a shade for an `amount` below zero and a tint for one above, from -1 to 1.
fn faded(color: DrawingColor, amount: f64) -> DrawingColor {
    let part = |rest: f64| (rest * 100_000.0).round() as i32;
    if amount.abs() < 1e-3 {
        color
    } else if amount < 0.0 {
        color.with(TransformKind::Shade, part(1.0 + amount))
    } else {
        color.with(TransformKind::Tint, part(1.0 - amount))
    }
}

/// The references of an object to the theme, and how much wider its line is than the one there.
struct Style {
    fill: StyleReference,
    line: StyleReference,
    effect: StyleReference,
    line_scale: f64,
}

impl<'a> Formats<'a> {
    pub fn new(space: &ChartSpace, context: ThemeContext<'a>) -> Self {
        Self { context, style: (space.style.clamp(1, 48) - 1) as usize }
    }

    fn row(&self) -> usize {
        self.style / 8
    }

    fn column(&self) -> usize {
        self.style % 8
    }

    /// The color of the texts.
    pub fn text_color(&self) -> DrawingColor {
        match self.row() {
            0..=3 => DrawingColor::scheme(SchemeColor::Text1),
            4 => dark(),
            _ => light(),
        }
    }

    /// The color of a series or a point.
    pub fn series_color(&self, variation: Variation) -> DrawingColor {
        let Variation { index, count } = variation;
        // The colors of a pattern come again darker and lighter, from 70 % shade to 70 % tint.
        let fade = |cycle: usize, cycles: usize| 1.4 * (cycle + 1) as f64 / (cycles + 1) as f64 - 0.7;
        match self.column() {
            0 => {
                let cycles = count.div_ceil(GRAYS.len()).max(1);
                let gray = tint(dark(), GRAYS[index % GRAYS.len()]);
                faded(gray, if cycles > 1 { fade(index / GRAYS.len(), cycles) } else { 0.0 })
            }
            1 => faded(accent(index), fade(index / ACCENTS.len(), count.div_ceil(ACCENTS.len()).max(1))),
            column => faded(accent(column - 2), fade(index, count.max(1))),
        }
    }

    fn style(&self, object: Object) -> Style {
        let none = StyleReference::default;
        let row = self.row();
        // Gray, gray, and an accent color: what the rows with a tinted ground have in them.
        let ground = || match (row, self.column()) {
            (4, 0 | 1) => tint(dark(), 20_000),
            (4, column) => tint(accent(column - 2), 20_000),
            _ => tint(dark(), 95_000),
        };
        let text = || match row {
            0..=3 => DrawingColor::scheme(SchemeColor::Text1),
            _ => dark(),
        };
        let bar = |amount: i32| match self.column() {
            0 | 1 => tint(text(), amount),
            column if amount > 50_000 => accent(column - 2).with(TransformKind::Shade, 50_000),
            column => tint(accent(column - 2), amount),
        };
        let (fill, line) = match object {
            Object::ChartArea => (
                StyleReference::new(
                    SUBTLE,
                    match row {
                        0..=3 => DrawingColor::scheme(SchemeColor::Background1),
                        4 => light(),
                        _ => dark(),
                    },
                ),
                StyleReference::new(SUBTLE, tint(text(), 75_000)),
            ),
            Object::PlotArea if row < 4 => (StyleReference::new(SUBTLE, DrawingColor::scheme(SchemeColor::Background1)), none()),
            Object::PlotArea => (StyleReference::new(SUBTLE, ground()), none()),
            Object::Wall if row < 4 => (none(), none()),
            Object::Wall => (StyleReference::new(SUBTLE, ground()), none()),
            Object::Axis | Object::MajorGrid | Object::DataTable => (none(), StyleReference::new(SUBTLE, tint(text(), 75_000))),
            Object::MinorGrid => (none(), StyleReference::new(SUBTLE, tint(text(), 50_000))),
            Object::Line => (none(), StyleReference::new(SUBTLE, if row < 5 { text() } else { light() })),
            Object::UpBar => (StyleReference::new(SUBTLE, bar(25_000)), StyleReference::new(SUBTLE, tint(text(), 75_000))),
            Object::DownBar => (StyleReference::new(SUBTLE, bar(85_000)), StyleReference::new(SUBTLE, tint(text(), 75_000))),
            Object::Text => (none(), none()),
        };
        Style { fill, line, effect: none(), line_scale: 1.0 }
    }

    fn resolve(&self, properties: &ShapeProperties, style: Style) -> Appearance {
        let scale = match properties.line.as_deref() {
            Some(Line { width: Some(_), .. }) => 1.0,
            _ => style.line_scale,
        };
        let style =
            ShapeStyle { line: style.line, fill: style.fill, effect: style.effect, font: FontIndex::None, font_color: None };
        let mut look = Appearance::resolve(&[properties], Some(&style), None, self.context);
        if scale != 1.0 {
            if let Some(line) = &mut look.line {
                let width = line.value.width.unwrap_or(Line::DEFAULT_WIDTH);
                line.value.width = Some((width as f64 * scale) as i64);
            }
        }
        look
    }

    /// How an object looks that says `properties` itself.
    pub fn object(&self, properties: &ShapeProperties, object: Object) -> Appearance {
        self.resolve(properties, self.style(object))
    }

    /// How a bar, an area or another filled form of a series looks. `properties` are its own ones
    /// first and then those it inherits.
    pub fn filled(&self, properties: &ShapeProperties, variation: Variation) -> Appearance {
        let color = self.series_color(variation);
        let (strength, line) = match self.row() {
            0 => (SUBTLE, None),
            1 => (SUBTLE, Some(light())),
            2 => (MODERATE, None),
            3 => (INTENSE, None),
            4 => (SUBTLE, Some(color.clone().with(TransformKind::Shade, 50_000))),
            _ => (INTENSE, None),
        };
        let effect = match self.row() {
            0 | 4 => 0,
            1 => SUBTLE,
            2 => MODERATE,
            _ => INTENSE,
        };
        self.resolve(
            properties,
            Style {
                fill: StyleReference::new(strength, color.clone()),
                line: line.map(|line| StyleReference::new(SUBTLE, line)).unwrap_or_default(),
                effect: StyleReference::new(effect, color),
                line_scale: 1.0,
            },
        )
    }

    /// The same with what the style of one of the newer charts has for it.
    pub fn styled(&self, properties: &ShapeProperties, style: &ShapeProperties, variation: Variation) -> Appearance {
        let mut look = self.resolve(
            properties,
            Style {
                fill: StyleReference::default(),
                line: StyleReference::default(),
                effect: StyleReference::default(),
                line_scale: 1.0,
            },
        );
        let placeholder = Some(self.context.resolve(&self.series_color(variation)));
        if properties.fill.is_none() {
            look.fill = style.fill.clone().map(|value| Styled { value, placeholder });
        }
        if let Some(line) = style.line.as_deref() {
            match &mut look.line {
                Some(own) => own.value.inherit(line),
                None => look.line = Some(Styled { value: line.clone(), placeholder }),
            }
        }
        if properties.effects.is_none() {
            look.effects = style.effects.clone().filter(|effects| !effects.is_empty()).map(|value| Styled { value, placeholder });
        }
        look.shape = look.shape.or_else(|| style.shape.clone());
        look.scene = look.scene.or_else(|| style.scene.clone());
        look
    }

    /// How the line of a series looks.
    pub fn line(&self, properties: &ShapeProperties, variation: Variation) -> Appearance {
        let color = self.series_color(variation);
        let line_scale = match self.row() {
            0 => 3.0,
            3 => 7.0,
            _ => 5.0,
        };
        let mut look = self.resolve(
            properties,
            Style {
                fill: StyleReference::default(),
                line: StyleReference::new(SUBTLE, color),
                effect: StyleReference::default(),
                line_scale,
            },
        );
        // The fill of a line chart is the one of something else.
        look.fill = None;
        if let Some(line) = &mut look.line {
            line.value.cap.get_or_insert(LineCap::Round);
            line.value.join.get_or_insert(LineJoin::Round);
        }
        look
    }

    /// The symbol on a line.
    pub fn marker(&self, properties: &ShapeProperties, variation: Variation) -> Appearance {
        let color = self.series_color(variation);
        let strength = if self.row() == 0 { SUBTLE } else { INTENSE };
        self.resolve(
            properties,
            Style {
                fill: StyleReference::new(strength, color.clone()),
                line: StyleReference::new(SUBTLE, color),
                effect: StyleReference::default(),
                line_scale: 1.0,
            },
        )
    }
}
