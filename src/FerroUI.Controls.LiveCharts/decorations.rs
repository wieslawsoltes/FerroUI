use crate::{ChartKind, ChartPointerEventArgs, LegendPosition};
use ferroui_base::media::{Color, FlowDirection, FormattedText, Typeface};
use ferroui_base::utilities::Locale;
use ferroui_base::{Point, Rect, Size};
use ferroui_livecharts::{
    DefaultTooltip, Geometry, HeatLegend, HeatLegendSource, LegendItem, PaintStyle, PopUpPlacement,
    Primitive, Scene, TextAnchor, TOOLTIP_BACKGROUND, TOOLTIP_SHADOW,
};

/// The room of the title above the plot.
const TITLE_HEIGHT: f64 = 36.0;

/// The draw margin of a chart without an explicit one: the room of the axes, the title and the
/// legend. `legend_room` is the width (at the left or right) or height (at the top or bottom) a
/// heat legend measures; the native legend of the series takes a fixed room.
pub(crate) fn draw_margin(
    size: Size,
    legend: LegendPosition,
    legend_room: Option<f64>,
    title: bool,
    kind: ChartKind,
) -> Option<Rect> {
    if legend == LegendPosition::Hidden && !title {
        return None;
    }
    let (base_left, base_right, base_top, base_bottom): (f64, f64, f64, f64) =
        if kind == ChartKind::Cartesian {
            (64.0, 24.0, 24.0, 44.0)
        } else {
            (12.0, 12.0, 12.0, 12.0)
        };
    let room = |side: LegendPosition, fixed: f64| {
        if legend == side {
            legend_room.unwrap_or(fixed)
        } else {
            0.0
        }
    };
    let left: f64 = base_left + room(LegendPosition::Left, 150.0);
    let right = base_right + room(LegendPosition::Right, 150.0);
    let top: f64 =
        base_top + if title { TITLE_HEIGHT } else { 0.0 } + room(LegendPosition::Top, 32.0);
    let bottom = base_bottom + room(LegendPosition::Bottom, 32.0);
    Some(Rect::new(
        left.min(size.width),
        top.min(size.height),
        (size.width - left - right).max(0.0),
        (size.height - top - bottom).max(0.0),
    ))
}

fn text(origin: Point, value: String, size: f64, color: Color) -> Primitive {
    Primitive::new(
        Geometry::Text {
            origin,
            text: value,
            size,
            rotation: 0.0,
            anchor: TextAnchor::Start,
        },
        PaintStyle::fill(color),
    )
}

pub(crate) fn text_size(value: &str, size: f64) -> Size {
    if !size.is_finite() || size <= 0.0 {
        return Size::default();
    }
    let text = FormattedText::new(
        value,
        Locale::UNKNOWN,
        FlowDirection::LeftToRight,
        Typeface::default(),
        size.min(4096.0),
        None,
    );
    Size::new(text.width(), text.height())
}

fn fit_text(value: &str, max_width: f64, size: f64) -> String {
    if text_size(value, size).width <= max_width {
        return value.to_owned();
    }
    let mut chars: Vec<_> = value.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate = format!("{}…", chars.iter().collect::<String>());
        if text_size(&candidate, size).width <= max_width {
            return candidate;
        }
    }
    String::new()
}

pub(crate) fn decorate(
    scene: &mut Scene,
    title: &str,
    title_size: f64,
    color: Color,
    legend: LegendPosition,
    heat_legend: Option<(&HeatLegend, Option<&HeatLegendSource>)>,
    legend_background: Option<Color>,
) {
    let titled = !title.is_empty() && title_size.is_finite() && title_size > 0.0;
    if titled {
        let value = fit_text(title, (scene.size.width - 32.0).max(0.0), title_size);
        scene
            .primitives
            .push(text(Point::new(16.0, 10.0), value, title_size, color));
    }
    if legend == LegendPosition::Hidden {
        return;
    }
    if let Some((heat_legend, source)) = heat_legend {
        // `Chart.GetLegendPosition`: centred along its side of the control, below the title at
        // the top; the bar is as long as the plot (`DrawMarginSize`).
        let vertical = matches!(legend, LegendPosition::Left | LegendPosition::Right);
        let plot = scene.plot_bounds.size();
        let measured = heat_legend.measure(source, vertical, plot, text_size);
        let size = scene.size;
        let origin = match legend {
            LegendPosition::Top => Point::new(
                (size.width - measured.width) * 0.5,
                if titled { TITLE_HEIGHT } else { 0.0 },
            ),
            LegendPosition::Bottom => Point::new(
                (size.width - measured.width) * 0.5,
                size.height - measured.height,
            ),
            LegendPosition::Left => Point::new(0.0, (size.height - measured.height) * 0.5),
            _ => Point::new(
                size.width - measured.width,
                (size.height - measured.height) * 0.5,
            ),
        };
        let primitives = heat_legend.draw(source, vertical, origin, plot, text_size);
        // `LegendBackgroundPaint` fills the legend under its bar and labels (the fill of the
        // container geometry of the source's legend); the default theme has none.
        if let Some(background) = legend_background.filter(|_| source.is_some()) {
            scene.primitives.push(Primitive::new(
                Geometry::Rectangle {
                    rect: Rect::new(origin.x, origin.y, measured.width, measured.height),
                    radius: 0.0,
                },
                PaintStyle::fill(background),
            ));
        }
        scene.primitives.extend(primitives);
        return;
    }
    let horizontal = matches!(legend, LegendPosition::Top | LegendPosition::Bottom);
    let mut position = match legend {
        LegendPosition::Top => Point::new(16.0, if title.is_empty() { 8.0 } else { 42.0 }),
        LegendPosition::Bottom => Point::new(16.0, (scene.size.height - 26.0).max(0.0)),
        LegendPosition::Left => Point::new(10.0, scene.plot_bounds.y),
        _ => Point::new((scene.size.width - 140.0).max(0.0), scene.plot_bounds.y),
    };
    for item in &scene.legend {
        let label = if item.name.is_empty() {
            format!("Series {}", item.series + 1)
        } else {
            item.name.clone()
        };
        let width = if horizontal {
            (scene.size.width - position.x - 28.0).max(0.0)
        } else {
            112.0_f64.min((scene.size.width - position.x - 24.0).max(0.0))
        };
        if width < 8.0 || position.y + 18.0 > scene.size.height {
            break;
        }
        let label = fit_text(&label, width, 12.0);
        let measured = text_size(&label, 12.0);
        scene.primitives.push(Primitive::new(
            Geometry::Rectangle {
                rect: Rect::new(position.x, position.y + 3.0, 12.0, 12.0),
                radius: 2.0,
            },
            PaintStyle::fill(item.color),
        ));
        scene.primitives.push(text(
            Point::new(position.x + 20.0, position.y),
            label,
            12.0,
            color,
        ));
        if horizontal {
            position.x += measured.width + 42.0;
        } else {
            position.y += 24.0;
        }
    }
}

/// The default tooltip of the found points, its texts at `size` (the `TooltipTextSize` of the
/// chart; none or a negative size is the theme's). The kinds whose rows are series have a
/// miniature of the colour of the series; a node or a land has its own colours and writes its
/// label alone.
pub(crate) fn tooltip_layout(
    args: &ChartPointerEventArgs,
    legend: &[LegendItem],
    kind: ChartKind,
    size: Option<f64>,
) -> DefaultTooltip {
    let miniatures = matches!(
        kind,
        ChartKind::Cartesian | ChartKind::Pie | ChartKind::Polar
    );
    // The tooltip of a map (`SKDefaultGeoTooltip`) takes the theme's size for zero too.
    let size = match size {
        Some(size) if kind == ChartKind::GeoMap && size <= 0.0 => -1.0,
        size => size.unwrap_or(-1.0),
    };
    DefaultTooltip::with_text_size(&args.points, legend, miniatures, size, &mut text_size)
}

/// The paint of the box of the tooltip: the `TooltipBackgroundPaint` of the chart, or the
/// theme's background with its shadow (`SKDefaultTooltip.Initialize`).
pub(crate) fn tooltip_background(background: Option<Color>) -> PaintStyle {
    match background {
        Some(color) => PaintStyle::fill(color),
        None => PaintStyle {
            shadow: Some(TOOLTIP_SHADOW),
            ..PaintStyle::fill(TOOLTIP_BACKGROUND)
        },
    }
}

/// The scene of the tooltip at `origin`, with its wedge at `placement`: its texts in `color`
/// (the `TooltipTextPaint` of the chart, else its `TextColor`) on `background` (the
/// `TooltipBackgroundPaint` of the chart, see [`tooltip_background`]).
pub(crate) fn tooltip_scene(
    size: Size,
    tooltip: &DefaultTooltip,
    origin: Point,
    placement: PopUpPlacement,
    color: Color,
    background: Option<Color>,
) -> Scene {
    let mut scene = Scene::new(size, Rect::from_size(size));
    scene.primitives = tooltip.primitives(
        origin,
        placement,
        size,
        tooltip_background(background),
        color,
    );
    scene
}

pub(crate) fn error_scene(size: Size, error: &str, color: Color) -> Scene {
    let mut scene = Scene::new(size, Rect::from_size(size));
    scene.primitives.push(
        text(
            Point::new(12.0, 12.0),
            format!("Chart data: {error}"),
            12.0,
            color,
        )
        .clipped(Rect::from_size(size)),
    );
    scene
}
