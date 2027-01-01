//! Styles: the look of the ground, the lines and the series of a chart, with the colors that the
//! series have.

use super::{axis_names, is_of_lines, kinds_of, ChartChoice};
use ferroui_drawingml::color::{DrawingColor, SchemeColor, TransformKind};
use ferroui_drawingml::effect::{Effects, OuterShadow};
use ferroui_drawingml::fill::{Fill, GradientFill};
use ferroui_drawingml::line::{DashKind, Line, LineDash};
use ferroui_drawingml::properties::edit::{set_effects, set_fill, set_line};
use ferroui_drawingml::properties::ShapeProperties;
use ferroui_drawingml::text::CharacterProperties;
use ferroui_openxml::{Element, Ns};
use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::model::Series;
use ferroui_openxml_charts::{ChartColors, ChartFamily, ChartKind, ChartSpace, Part};
use std::sync::Arc;

/// More labels than this do not get the color of a style: each one would be written by itself.
const MAXIMUM_LABELS: usize = 200;
/// More points than this do not get the format of a style by themselves.
const MAXIMUM_POINTS: usize = 1_000;

/// What the series of a chart are painted like.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Marks {
    Plain,
    /// Dark at the bottom, light at the top.
    Gradient,
    /// The series behind shine through.
    Clear,
    /// A pale area in an outline.
    Outlined,
    /// With a line in the color of the ground around each part.
    Edged,
    Shadowed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ground {
    None,
    Light,
    /// A little darker than the background.
    Pale,
    Dark,
    /// The second color of the background.
    Second,
}

#[derive(Clone, Copy, Debug)]
struct Style {
    ground: Ground,
    has_border: bool,
    plot: Ground,
    grid: Grid,
    marks: Marks,
    is_title_bold: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grid {
    Soft,
    Dashed,
    Strong,
    /// In the color of the background, on a plot area that is darker.
    Light,
}

const BASIC: Style = Style {
    ground: Ground::None,
    has_border: false,
    plot: Ground::None,
    grid: Grid::Soft,
    marks: Marks::Plain,
    is_title_bold: false,
};

const STYLES: [Style; 12] = [
    BASIC,
    Style { ground: Ground::Light, has_border: true, marks: Marks::Edged, grid: Grid::Dashed, ..BASIC },
    Style { ground: Ground::Light, plot: Ground::Pale, grid: Grid::Light, is_title_bold: true, ..BASIC },
    Style { marks: Marks::Gradient, ..BASIC },
    Style { marks: Marks::Outlined, grid: Grid::Dashed, ..BASIC },
    Style { ground: Ground::Dark, is_title_bold: true, ..BASIC },
    Style { ground: Ground::Pale, marks: Marks::Shadowed, is_title_bold: true, ..BASIC },
    Style { marks: Marks::Clear, grid: Grid::Strong, ..BASIC },
    Style { ground: Ground::Dark, marks: Marks::Gradient, grid: Grid::Dashed, ..BASIC },
    Style { ground: Ground::Second, marks: Marks::Edged, ..BASIC },
    Style { ground: Ground::Light, has_border: true, marks: Marks::Shadowed, grid: Grid::Dashed, ..BASIC },
    Style { ground: Ground::Dark, marks: Marks::Outlined, is_title_bold: true, ..BASIC },
];

fn background() -> DrawingColor {
    DrawingColor::scheme(SchemeColor::Background1)
}

fn text() -> DrawingColor {
    DrawingColor::scheme(SchemeColor::Text1)
}

/// A color between the text and the background: so many percent of the text.
fn soft_text(strength: i32) -> DrawingColor {
    text()
        .with(TransformKind::LuminanceModulation, strength * 1_000)
        .with(TransformKind::LuminanceOffset, (100 - strength) * 1_000)
}

/// A color a little darker than the background.
fn shaded_background(percent: i32) -> DrawingColor {
    background().with(TransformKind::LuminanceModulation, percent * 1_000)
}

impl Ground {
    fn fill(self) -> Fill {
        match self {
            Self::None => Fill::None,
            Self::Light => Fill::Solid(background()),
            Self::Pale => Fill::Solid(shaded_background(95)),
            Self::Dark => Fill::Solid(soft_text(75)),
            Self::Second => Fill::Solid(DrawingColor::scheme(SchemeColor::Background2)),
        }
    }
}

fn line(color: Option<DrawingColor>, width: i64) -> Line {
    Line { width: Some(width), fill: Some(color.map_or(Fill::None, Fill::Solid)), ..Line::default() }
}

/// The color that a style has made another one of: without what makes it clear.
fn base_color(mut color: DrawingColor) -> DrawingColor {
    color.transforms.retain(|transform| transform.kind != TransformKind::Alpha);
    color
}

/// The color that a series or a point has.
fn color_of(properties: &ShapeProperties, is_line: bool) -> Option<DrawingColor> {
    let of_fill = |fill: Option<&Fill>| match fill? {
        Fill::Solid(color) => Some(base_color(color.clone())),
        Fill::Gradient(gradient) => gradient.stops.first().map(|stop| base_color(stop.color.clone())),
        _ => None,
    };
    let line = properties.line.as_ref().and_then(|line| line.fill.as_ref());
    if is_line {
        of_fill(line)
    } else {
        of_fill(properties.fill.as_ref()).or_else(|| of_fill(line))
    }
}

fn color_of_series(series: &Series, kind: ChartKind) -> Option<DrawingColor> {
    let of_marker = || color_of(&series.marker.as_ref()?.properties, false);
    color_of(&series.properties, is_of_lines(kind)).or_else(of_marker)
}

/// The palettes, and which of them the chart has.
pub fn chart_colors(space: &ChartSpace) -> Vec<(ChartColors, ChartChoice)> {
    let kinds = kinds_of(space);
    let of_points = kinds.len() == 1 && kinds[0].family() == ChartFamily::Pie;
    let seen: Vec<Option<DrawingColor>> = match space.series().next() {
        Some((_, series)) if of_points => {
            series.points.iter().map(|point| color_of(&point.properties, false)).collect()
        }
        _ => space.series().zip(&kinds).map(|((_, series), kind)| color_of_series(series, *kind)).collect(),
    };
    let count = seen.len();
    let choices = ChartColors::ALL.into_iter().enumerate().map(|(index, colors)| {
        let mut all = seen.iter().enumerate();
        let is_on = count > 0 && all.all(|(index, color)| color.as_ref() == Some(&colors.color(index, count)));
        let name = match colors {
            ChartColors::Accents(_) => format!("Colorful Palette {}", index + 1),
            ChartColors::Shades(accent) => format!("Monochromatic Palette {accent}"),
        };
        let choice = ChartChoice::new(name, is_on, move |_, chart| {
            chart.set_colors(colors);
            true
        });
        (colors, choice)
    });
    choices.collect()
}

/// The styles. They keep the colors of the series.
pub fn chart_styles(space: &ChartSpace) -> Vec<ChartChoice> {
    let styles = STYLES.iter().filter(|_| !kinds_of(space).is_empty()).enumerate();
    let choices = styles.map(|(index, style)| {
        ChartChoice::new(format!("Style {}", index + 1), false, |space, chart| {
            apply(style, space, chart);
            true
        })
    });
    choices.collect()
}

/// Gives a text a color, and makes it bold or not.
fn look(color: DrawingColor, is_bold: Option<bool>) -> impl Fn(&mut Element) {
    move |element| {
        let mut characters = CharacterProperties::read(element);
        characters.fill = Some(Fill::Solid(color.clone()));
        characters.bold = is_bold.or(characters.bold);
        *element = characters.write(&element.local);
    }
}

fn apply(style: &Style, space: &ChartSpace, chart: &mut ChartEditor<'_>) {
    let is_dark = style.ground == Ground::Dark;
    let border = line(style.has_border.then(|| soft_text(15)), 9_525);
    chart.format(Part::ChartArea, |properties| {
        set_fill(properties, Some(&style.ground.fill()));
        set_line(properties, Some(&border));
    });
    chart.format(Part::PlotArea, |properties| {
        set_fill(properties, Some(&style.plot.fill()));
        set_line(properties, Some(&line(None, 9_525)));
    });
    let (ink, strong) = if is_dark { (shaded_background(85), background()) } else { (soft_text(65), soft_text(75)) };
    chart.format_text(Part::ChartArea, look(ink.clone(), None));
    if space.chart.title.is_some() {
        chart.format_text(Part::Title, look(strong, Some(style.is_title_bold)));
    }
    if space.chart.legend.is_some() {
        chart.format_text(Part::Legend, look(ink.clone(), None));
    }
    if space.chart.plot.table.is_some() {
        chart.format_text(Part::DataTable, look(ink.clone(), None));
    }
    apply_to_axes(style, space, chart, &ink);
    for (group, content) in space.chart.plot.groups.iter().enumerate() {
        let kind = super::kind_of(content);
        for (index, series) in content.series.iter().enumerate() {
            apply_to_series(style, chart, kind, (group, index), series);
            let has_labels = series.labels.is_some() || content.labels.is_some();
            let count = series.values.values.len();
            if has_labels && count * space.series().count() <= MAXIMUM_LABELS {
                for point in 0..count {
                    chart.format_text(Part::Label { group, series: index, point }, look(ink.clone(), None));
                }
            }
        }
    }
}

fn apply_to_axes(style: &Style, space: &ChartSpace, chart: &mut ChartEditor<'_>, ink: &DrawingColor) {
    let is_dark = style.ground == Ground::Dark;
    let grid = match style.grid {
        Grid::Light => background(),
        _ if is_dark => background().with(TransformKind::Alpha, 20_000),
        Grid::Soft | Grid::Dashed => soft_text(15),
        Grid::Strong => soft_text(35),
    };
    let mut grid = line(Some(grid), if style.grid == Grid::Light { 12_700 } else { 9_525 });
    grid.dash = (style.grid == Grid::Dashed).then_some(LineDash::Preset(DashKind::Dash));
    let base = line(Some(if is_dark { shaded_background(65) } else { soft_text(25) }), 9_525);
    for (_, axis) in axis_names(space) {
        let has_line = axis.properties.line.as_ref().is_some_and(|line| line.fill != Some(Fill::None));
        if has_line {
            chart.format(Part::Axis(axis.id), |properties| set_line(properties, Some(&base)));
        }
        chart.format_text(Part::Axis(axis.id), look(ink.clone(), None));
        if axis.title.is_some() {
            chart.format_text(Part::AxisTitle(axis.id), look(ink.clone(), None));
        }
        for part in [Part::MajorGrid(axis.id), Part::MinorGrid(axis.id)] {
            let is_there = if part == Part::MajorGrid(axis.id) { &axis.major_grid } else { &axis.minor_grid };
            if is_there.is_some() {
                chart.format(part, |properties| set_line(properties, Some(&grid)));
            }
        }
    }
}

fn apply_to_series(
    style: &Style,
    chart: &mut ChartEditor<'_>,
    kind: ChartKind,
    (group, index): (usize, usize),
    series: &Series,
) {
    if matches!(kind.family(), ChartFamily::Surface | ChartFamily::Stock) {
        return;
    }
    let part = Part::Series { group, series: index };
    if let Some(color) = color_of_series(series, kind) {
        if is_of_lines(kind) {
            paint_line(style, chart, part, series, &color);
        } else {
            chart.format(part, |properties| paint(style, properties, kind, &color));
        }
    }
    for point in series.points.iter().take(MAXIMUM_POINTS).filter(|_| !is_of_lines(kind)) {
        let Some(color) = color_of(&point.properties, false) else { continue };
        let part = Part::Point { group, series: index, point: point.index as usize };
        chart.format(part, |properties| paint(style, properties, kind, &color));
    }
}

fn shadow() -> Effects {
    let color = DrawingColor::rgb(0).with(TransformKind::Alpha, 40_000);
    Effects { outer_shadow: Some(Box::new(OuterShadow::new(color, 50_800, 25_400, 5_400_000))), ..Effects::default() }
}

fn paint(style: &Style, properties: &mut Element, kind: ChartKind, color: &DrawingColor) {
    let clear = |percent: i32| color.clone().with(TransformKind::Alpha, percent * 1_000);
    let fill = match style.marks {
        Marks::Gradient => {
            let light = color.clone().with(TransformKind::LuminanceModulation, 60_000);
            let light = light.with(TransformKind::LuminanceOffset, 40_000);
            Fill::Gradient(Box::new(GradientFill::linear(270.0, [color.clone(), light])))
        }
        Marks::Clear => Fill::Solid(clear(70)),
        Marks::Outlined => Fill::Solid(clear(25)),
        _ => Fill::Solid(color.clone()),
    };
    // The parts of a pie are always told apart by their edges.
    let ground = if style.ground == Ground::Dark { soft_text(75) } else { background() };
    let edge = match style.marks {
        Marks::Outlined => line(Some(color.clone()), 15_875),
        Marks::Edged => line(Some(ground), 19_050),
        _ if kind.family() == ChartFamily::Pie => line(Some(ground), 19_050),
        _ => line(None, 9_525),
    };
    set_fill(properties, Some(&fill));
    set_line(properties, Some(&edge));
    let effects = (style.marks == Marks::Shadowed && !kind.has_depth()).then(shadow);
    set_effects(properties, effects.as_ref());
}

/// Lines are thicker or thinner, and their markers filled or not.
fn paint_line(style: &Style, chart: &mut ChartEditor<'_>, part: Part, series: &Series, color: &DrawingColor) {
    let width = match style.marks {
        Marks::Plain | Marks::Clear => 28_575,
        Marks::Outlined => 15_875,
        _ => 34_925,
    };
    let old = series.properties.line.as_deref().cloned().unwrap_or_default();
    if old.fill != Some(Fill::None) {
        let color = match style.marks {
            Marks::Clear => color.clone().with(TransformKind::Alpha, 60_000),
            _ => color.clone(),
        };
        let new = Line { width: Some(width), fill: Some(Fill::Solid(color)), ..old };
        let effects = (style.marks == Marks::Shadowed).then(shadow);
        chart.format(part, |properties| {
            set_line(properties, Some(&new));
            set_effects(properties, effects.as_ref());
        });
    }
    let has_marker = series.marker.as_ref().is_some_and(|marker| color_of(&marker.properties, false).is_some());
    if !has_marker {
        return;
    }
    let ground = if style.ground == Ground::Dark { soft_text(75) } else { background() };
    let (inside, edge) = match style.marks {
        Marks::Outlined | Marks::Edged => (ground, color.clone()),
        _ => (color.clone(), color.clone()),
    };
    let properties = ShapeProperties {
        fill: Some(Fill::Solid(inside)),
        line: Some(Arc::new(line(Some(edge), if style.marks == Marks::Edged { 19_050 } else { 9_525 }))),
        ..ShapeProperties::default()
    };
    chart.format_marker(part, |marker| {
        marker
            .children
            .retain(|node| !matches!(node, ferroui_openxml::xml::Node::Element(child) if child.is(Ns::C, "spPr")));
        marker.push(properties.write(Ns::C, "spPr"));
    });
}
