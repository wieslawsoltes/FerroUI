use crate::renderer::NativeScene;
use crate::{ChartKind, ChartPointerEventArgs, LegendPosition};
use ferroui_base::media::{Color, FlowDirection, FormattedText, Typeface};
use ferroui_base::utilities::Locale;
use ferroui_base::{Point, Rect, Size};
use ferroui_livecharts::{
    DefaultTooltip, Geometry, HeatLegend, HeatLegendSource, LegendItem, PaintStyle, PopUpPlacement,
    Primitive, Scene, TextAnchor, TooltipShadow,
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

/// The default tooltip of the found points. The kinds whose rows are series have a miniature of
/// the colour of the series; a node or a land has its own colours and writes its label alone.
/// The text is at `text_size`, the `TooltipTextSize` of the chart (none or a size that is not
/// positive is the native size).
pub(crate) fn tooltip_layout(
    args: &ChartPointerEventArgs,
    legend: &[LegendItem],
    kind: ChartKind,
    tooltip_text_size: Option<f64>,
) -> DefaultTooltip {
    let miniatures = matches!(
        kind,
        ChartKind::Cartesian | ChartKind::Pie | ChartKind::Polar
    );
    let size = tooltip_text_size.unwrap_or(ferroui_livecharts::DEFAULT_TOOLTIP_TEXT_SIZE);
    DefaultTooltip::with_text_size(&args.points, legend, miniatures, size, &mut text_size)
}

/// The scene of the tooltip at `origin`, with its wedge at `placement`: its text in `color` and
/// its box in `background` (the `TooltipBackgroundPaint` of the chart) or, without one, in the
/// native fill and outline, which the shadow of the source's default paint goes under
/// ([`tooltip_shadow`]).
pub(crate) fn tooltip_scene(
    size: Size,
    tooltip: &DefaultTooltip,
    origin: Point,
    placement: PopUpPlacement,
    color: Color,
    background: Option<Color>,
) -> Scene {
    let mut scene = Scene::new(size, Rect::from_size(size));
    let style = match background {
        Some(fill) => PaintStyle::fill(fill),
        None => PaintStyle {
            fill: Some(Color::from_argb(248, 255, 255, 255)),
            stroke: Some(Color::from_rgb(203, 213, 225)),
            stroke_width: 1.0,
            ..PaintStyle::default()
        },
    };
    scene.primitives = tooltip.primitives(origin, placement, size, style, color);
    scene
}

/// The compiled tooltip: its scene, over the shadow of the default background when the chart
/// sets no `TooltipBackgroundPaint` (the source's paint carries its `DropShadow`, so a paint of
/// the chart has none). The shadow is a box shadow of the drawing context, on the GPU path of
/// every backend.
pub(crate) fn tooltip_native(
    size: Size,
    tooltip: &DefaultTooltip,
    origin: Point,
    placement: PopUpPlacement,
    color: Color,
    background: Option<Color>,
) -> NativeScene {
    let scene = tooltip_scene(size, tooltip, origin, placement, color, background);
    let native = NativeScene::compile(&scene);
    if background.is_some() {
        return native;
    }
    let (body, radius) = tooltip.body(origin, placement, size);
    let shadow = TooltipShadow::DEFAULT;
    native.with_shadow(
        body,
        radius,
        Point::new(shadow.offset_x, shadow.offset_y),
        shadow.sigma,
        shadow.color,
    )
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

#[cfg(test)]
mod tooltip_tests {
    use super::*;
    use ferroui_livecharts::{HitRegion, HitShape, PointId, TooltipLabelParts};

    fn hovered() -> ChartPointerEventArgs {
        ChartPointerEventArgs {
            position: Point::new(0.0, 0.0),
            points: vec![HitRegion {
                id: PointId {
                    series: 0,
                    point: 0,
                },
                shape: HitShape::Rectangle(Rect::new(0.0, 0.0, 1.0, 1.0)),
                center: Point::new(0.0, 0.0),
                value: 1.0,
                label: "Series: 1".to_string(),
                label_parts: TooltipLabelParts::of("Series", ""),
            }],
        }
    }

    /// `TooltipTextSize`, `TooltipTextPaint` and `TooltipBackgroundPaint` of the chart reach the
    /// tooltip; the shadow of the default paint is under the native box only.
    #[test]
    fn tooltip_takes_the_text_size_paints_and_shadow_of_the_chart() {
        // The layout measures the label: the test services bring the font manager.
        let _app = ferroui_controls::testing::UnitTestApplication::start(
            ferroui_controls::testing::TestServices::styled_window(),
        );
        let size = Size::new(400.0, 300.0);
        let text = Color::from_rgb(0x11, 0x22, 0x33);
        let layout = tooltip_layout(&hovered(), &[], ChartKind::Cartesian, Some(18.0));
        assert_eq!(layout.text_size(), 18.0);
        let origin = Point::new(20.0, 30.0);
        let scene = tooltip_scene(size, &layout, origin, PopUpPlacement::Top, text, None);
        let texts: Vec<_> = scene
            .primitives
            .iter()
            .filter_map(|p| match &p.geometry {
                Geometry::Text { size, .. } => Some((*size, p.style.fill)),
                _ => None,
            })
            .collect();
        assert!(!texts.is_empty() && texts.iter().all(|t| *t == (18.0, Some(text))));
        let native = tooltip_native(size, &layout, origin, PopUpPlacement::Top, text, None);
        let (body, _) = layout.body(origin, PopUpPlacement::Top, size);
        assert_eq!(native.shadow_box(), Some(body));

        let background = Color::from_rgb(0xEE, 0xEE, 0xEE);
        let scene = tooltip_scene(
            size,
            &layout,
            origin,
            PopUpPlacement::Top,
            text,
            Some(background),
        );
        assert_eq!(scene.primitives[0].style.fill, Some(background));
        assert_eq!(scene.primitives[0].style.stroke, None);
        let native = tooltip_native(
            size,
            &layout,
            origin,
            PopUpPlacement::Top,
            text,
            Some(background),
        );
        assert_eq!(native.shadow_box(), None);
        // Without a size the text is the native 12.
        let layout = tooltip_layout(&hovered(), &[], ChartKind::Cartesian, None);
        assert_eq!(
            layout.text_size(),
            ferroui_livecharts::DEFAULT_TOOLTIP_TEXT_SIZE
        );
    }
}
