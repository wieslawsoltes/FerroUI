//! The per-frame animation suites of tests/CoreTests/SeriesTests at the pin (`*AnimationTests`):
//! each chart of a source test, with the source's `Lineal` easing and an `AnimationsSpeed` of
//! 1000 ms, is sampled every 100 ms of its first draw or of its data change, and every visual of
//! every frame is compared with the source's frame baseline (`AnimationBaselines/*.json`, in
//! `tests/animation_baselines`) within the source's tolerance (`SeriesAnimationCapture`).
//!
//! The series are the generated classes of the source's series (`ColumnSeries`, `LineSeries`,
//! ...) with the values the rules of the source's default theme give them where the native
//! defaults differ (`ThemesExtensions`: markers of 12 on line and step line series, a box
//! `MaxBarWidth` of 60), and the bar `Padding` of 2, the box `Padding` of 5, the financial
//! `MaxBarWidth` of 25 and the scatter `GeometrySize` of 24 of the source's series: the native
//! series take one set of defaults for every kind.
//!
//! The source measures its axis labels with SkiaSharp, the native chart with its own text
//! stack, so the two plots differ by a few pixels. Each suite therefore runs twice: the first run
//! maps the final frame of the native chart onto the final frame of the baseline (an affine map
//! per axis over the anchors of the points, least squares), which gives the plot of the source;
//! the second run takes that plot as its `DrawMargin` and is compared in pixels, frame by frame,
//! sizes included.

use super::*;
use ferroui_base::Rect;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_livecharts::kernel::Coordinate;
use ferroui_livecharts::{ChartEasingFunction, Geometry, PathCommand, SeriesKind};

const ANIMATION_MS: f64 = 1000.0;
const STEP_MS: f64 = 100.0;
/// `Tolerance` of the source's suites, per dimension of a visual.
const TOLERANCE: f64 = 0.5;
/// `ColorTolerance` of `HeatSeriesAnimationTests`, per byte of a colour.
const COLOR_TOLERANCE: f64 = 2.0;
/// The time of the data change of the source's suites: past the first draw.
const CHANGE_MS: f64 = ANIMATION_MS + 50.0;

/// What a suite reads from each visual, in the order of the keys of its baseline.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Visual {
    /// A bar (`x`, `y`, `w`, `h`): the rectangle of the point. A source rectangle with a
    /// negative width or height is compared as the rectangle it covers.
    Bar,
    /// A marker that the source places by its centre (`x`, `y`, `w`, `h`): line, step line and
    /// area markers.
    CentredMarker,
    /// A marker that the source places by its corner (`x`, `y`, `w`, `h`): scatter and polar
    /// markers.
    Marker,
    /// The point of a series without markers (`x`, `y`, `w` = `h` = 0): the vertex of its line.
    Vertex,
    /// The two markers of a range line (`highX`, `highY`, `lowX`, `lowY`), by their centres.
    RangeMarkers,
    /// A box (`x`, `y` the maximum, `w`, `third`, `first`, `min`, `median`).
    Box,
    /// A candlestick or an OHLC bar (`x`, `y` the high, `w`, `open`, `close`, `low`).
    Financial,
    /// A heat cell (`x`, `y`, `w`, `h`, `r`, `g`, `b`, `a`).
    Heat,
}

impl Visual {
    fn keys(self) -> &'static [&'static str] {
        match self {
            Self::Bar | Self::CentredMarker | Self::Marker | Self::Vertex => &["x", "y", "w", "h"],
            Self::RangeMarkers => &["highX", "highY", "lowX", "lowY"],
            Self::Box => &["x", "y", "w", "third", "first", "min", "median"],
            Self::Financial => &["x", "y", "w", "open", "close", "low"],
            Self::Heat => &["x", "y", "w", "h", "r", "g", "b", "a"],
        }
    }

    /// The tolerance of a dimension.
    fn tolerance(self, key: usize) -> f64 {
        if self == Self::Heat && key >= 4 {
            COLOR_TOLERANCE
        } else {
            TOLERANCE
        }
    }

    /// Where the point of a visual is, for the map between the two plots.
    fn anchor(self, v: &[f64]) -> Point {
        match self {
            Self::Bar | Self::Marker | Self::Heat => {
                Point::new(v[0] + v[2] * 0.5, v[1] + v[3] * 0.5)
            }
            Self::CentredMarker | Self::Vertex => Point::new(v[0], v[1]),
            Self::RangeMarkers => Point::new(v[0], (v[1] + v[3]) * 0.5),
            Self::Box => Point::new(v[0] + v[2] * 0.5, v[6]),
            Self::Financial => Point::new(v[0] + v[2] * 0.5, (v[1] + v[5]) * 0.5),
        }
    }

    /// A frame of the source as the native capture writes it: a rectangle with a negative side
    /// is the rectangle it covers.
    fn normalized(self, mut v: Vec<f64>) -> Vec<f64> {
        if self == Self::Bar {
            if v[2] < 0.0 {
                v[0] += v[2];
                v[2] = -v[2];
            }
            if v[3] < 0.0 {
                v[1] += v[3];
                v[3] = -v[3];
            }
        }
        v
    }

    /// The visual of each point of `series` in `scene`, in point order. A point is the one of
    /// the last frame (`last`): a point that replaced another one is told from the one it
    /// replaced, which leaves, by its entity.
    fn capture(self, scene: &Scene, last: &Scene, series: usize) -> Vec<Vec<f64>> {
        let of = |point: usize| {
            let id = ferroui_livecharts::PointId { series, point };
            let entity = last.entity_keys.get(&id).copied();
            scene
                .primitives
                .iter()
                .filter(move |p| p.id == Some(id) && (entity.is_none() || p.entity_key == entity))
        };
        let points = point_count(last, series);
        (0..points)
            .map(|point| match self {
                Self::Bar | Self::Heat => {
                    let primitive = of(point)
                        .find(|p| matches!(p.geometry, Geometry::Rectangle { .. }))
                        .expect("the rectangle of the point");
                    let Geometry::Rectangle { rect, .. } = primitive.geometry else {
                        unreachable!()
                    };
                    let mut values = vec![rect.x, rect.y, rect.width, rect.height];
                    if self == Self::Heat {
                        let c = primitive.style.fill.expect("the colour of the cell");
                        values.extend([c.r, c.g, c.b, c.a].map(f64::from));
                    }
                    values
                }
                Self::CentredMarker | Self::Marker | Self::RangeMarkers => {
                    let markers: Vec<Rect> = of(point)
                        .filter_map(|p| match p.geometry {
                            Geometry::Ellipse(rect) => Some(rect),
                            _ => None,
                        })
                        .collect();
                    let centre = |r: Rect| [r.x + r.width * 0.5, r.y + r.height * 0.5];
                    match self {
                        Self::Marker => {
                            let r = markers[0];
                            vec![r.x, r.y, r.width, r.height]
                        }
                        Self::CentredMarker => {
                            let r = markers[0];
                            let [x, y] = centre(r);
                            vec![x, y, r.width, r.height]
                        }
                        _ => [centre(markers[0]), centre(markers[1])].concat(),
                    }
                }
                Self::Vertex => unreachable!("vertices are captured by `vertices`"),
                Self::Box => {
                    let mut body = None;
                    let mut lines = Vec::new();
                    for p in of(point) {
                        match p.geometry {
                            Geometry::Rectangle { rect, .. } => body = Some(rect),
                            Geometry::Line { start, end } => lines.push((start, end)),
                            _ => {}
                        }
                    }
                    let body = body.expect("the body of the box");
                    // The upper whisker, the median and the lower whisker (`draw_box`).
                    let (upper, median, lower) = (lines[0], lines[1], lines[2]);
                    vec![
                        body.x,
                        upper.0.y,
                        body.width,
                        body.y,
                        body.y + body.height,
                        lower.1.y,
                        median.0.y,
                    ]
                }
                Self::Financial => {
                    let mut body = None;
                    let mut lines = Vec::new();
                    for p in of(point) {
                        match p.geometry {
                            Geometry::Rectangle { rect, .. } => body = Some(rect),
                            Geometry::Line { start, end } => lines.push((start, end)),
                            _ => {}
                        }
                    }
                    let wick = lines
                        .iter()
                        .find(|(start, end)| start.x == end.x)
                        .expect("the line from the high to the low");
                    match body {
                        // A candle: the open and the close are the edges of its body, told
                        // apart by `financial_edges`.
                        Some(body) => vec![
                            body.x,
                            wick.0.y,
                            body.width,
                            body.y,
                            body.y + body.height,
                            wick.1.y,
                        ],
                        // An OHLC bar: the open is the tick to the left, the close the tick to
                        // the right of its line.
                        None => {
                            let open = lines
                                .iter()
                                .find(|(start, end)| {
                                    start.y == end.y && start.x.min(end.x) < wick.0.x
                                })
                                .expect("the open tick");
                            let close = lines
                                .iter()
                                .find(|(start, end)| {
                                    start.y == end.y && start.x.max(end.x) > wick.0.x
                                })
                                .expect("the close tick");
                            let left = open.0.x.min(open.1.x);
                            let right = close.0.x.max(close.1.x);
                            vec![left, wick.0.y, right - left, open.0.y, close.0.y, wick.1.y]
                        }
                    }
                }
            })
            .collect()
    }
}

/// The number of points of `series` in a scene: its hit regions.
fn point_count(scene: &Scene, series: usize) -> usize {
    scene.hits.iter().filter(|hit| hit.id.series == series).count()
}

/// The vertex of each point of `series` on its upper edge, in point order: the command of the
/// first path of the series (its area, or its line) that ends where the point is in the last
/// frame, read in each frame.
fn vertices(frames: &[Scene], series: usize) -> Vec<Vec<Vec<f64>>> {
    let line = |scene: &Scene| -> Vec<PathCommand> {
        scene
            .primitives
            .iter()
            .filter(|p| p.id.is_some_and(|id| id.series == series && id.point == usize::MAX))
            .find_map(|p| match &p.geometry {
                Geometry::Path(commands) => Some(commands.clone()),
                _ => None,
            })
            .expect("the path of the series")
    };
    let end = |command: &PathCommand| match *command {
        PathCommand::MoveTo(p) | PathCommand::LineTo(p) => Some(p),
        PathCommand::CubicTo { end, .. } => Some(end),
        PathCommand::Close => None,
    };
    let last = frames.last().unwrap();
    let mut centres: Vec<_> = last.hits.iter().filter(|h| h.id.series == series).collect();
    centres.sort_by_key(|hit| hit.id.point);
    let commands = line(last);
    let indices: Vec<usize> = centres
        .iter()
        .map(|hit| {
            commands
                .iter()
                .position(|c| {
                    end(c).is_some_and(|p| {
                        (p.x - hit.center.x).abs() < 1e-6 && (p.y - hit.center.y).abs() < 1e-6
                    })
                })
                .expect("a vertex at the point")
        })
        .collect();
    frames
        .iter()
        .map(|scene| {
            let commands = line(scene);
            indices
                .iter()
                .map(|&i| {
                    let p = end(&commands[i]).unwrap();
                    vec![p.x, p.y, 0.0, 0.0]
                })
                .collect()
        })
        .collect()
}

/// A candle's open and close are the edges of its body: the edge that is where the first frame
/// has it all along is the open (its high, close and low start there).
fn financial_edges(frames: &mut [Vec<Vec<f64>>], candle: bool) {
    if !candle {
        return;
    }
    let first = frames[0].clone();
    let last_frame = frames.len() - 1;
    for point in 0..first.len() {
        let start = first[point][3];
        let end = &frames[last_frame][point];
        let open_is_bottom = (end[4] - start).abs() < (end[3] - start).abs();
        if open_is_bottom {
            for frame in frames.iter_mut() {
                frame[point].swap(3, 4);
            }
        }
    }
}

/// A source frame baseline: the frames, each with its visuals, each with its dimensions in the
/// order of `keys`.
fn baseline(json: &str, visual: Visual) -> Vec<Vec<Vec<f64>>> {
    let frames: Vec<Vec<serde_json::Map<String, serde_json::Value>>> =
        serde_json::from_str(json).expect("a baseline");
    frames
        .into_iter()
        .map(|frame| {
            frame
                .into_iter()
                .map(|v| {
                    let values = visual
                        .keys()
                        .iter()
                        .map(|key| v[*key].as_f64().unwrap_or_else(|| panic!("{key}")))
                        .collect();
                    visual.normalized(values)
                })
                .collect()
        })
        .collect()
}

/// A layer of a suite: the series whose visuals are compared, how they are read and the
/// baseline they are compared with.
struct Layer {
    series: usize,
    visual: Visual,
    name: &'static str,
    baseline: &'static str,
    /// A dimension compared in the last frame only, with the reason (see `Box`).
    at_end_only: Option<usize>,
}

/// A suite: the chart of the source test, its data change if it has one, and its layers.
struct Suite<'a> {
    kind: ChartKind,
    build: &'a dyn Fn(&Chart),
    change: Option<&'a dyn Fn(&Chart)>,
    layers: &'a [Layer],
}

const SIZE: Size = Size::new(400.0, 400.0);

/// The frames of `suite` with its plot at `margin`: the first draw, or the data change.
fn frames(suite: &Suite<'_>, margin: Option<Rect>) -> (Vec<Scene>, Rect) {
    // The chart classes of the source's views, with the defaults they take from its settings
    // (`PolarChart`: the angle zero points up).
    let chart: Ref<Chart> = match suite.kind {
        ChartKind::Polar => crate::PolarChart::new().upcast(),
        _ => crate::CartesianChart::new().upcast(),
    };
    assert_eq!(chart.chart_kind(), suite.kind);
    chart.set_animations_speed(ANIMATION_MS);
    chart.set_easing_function(Some(ChartEasingFunction::new(EasingFunctions::lineal)));
    chart.set_draw_margin(margin);
    (suite.build)(&chart);
    chart.attached.set(true);
    chart.test_now.set(Some(0.0));
    let first = chart.scene(SIZE).unwrap();
    let start = match suite.change {
        None => 0.0,
        Some(change) => {
            chart.test_now.set(Some(CHANGE_MS));
            change(&chart);
            chart.scene(SIZE).unwrap();
            CHANGE_MS
        }
    };
    let frames = {
        let transition = chart.transition.borrow();
        let transition = transition.as_ref().expect("the chart moves");
        (0..=(ANIMATION_MS / STEP_MS) as usize)
            .map(|step| transition.sample(start + step as f64 * STEP_MS))
            .collect()
    };
    chart.attached.set(false);
    chart.stop_animation();
    (frames, first.plot_bounds)
}

fn capture(frames: &[Scene], layer: &Layer) -> Vec<Vec<Vec<f64>>> {
    let mut captured: Vec<_> = if layer.visual == Visual::Vertex {
        vertices(frames, layer.series)
    } else {
        let last = frames.last().unwrap();
        frames.iter().map(|scene| layer.visual.capture(scene, last, layer.series)).collect()
    };
    if layer.visual == Visual::Financial {
        let candle = frames[0].primitives.iter().any(|p| {
            p.id.is_some_and(|id| id.series == layer.series)
                && matches!(p.geometry, Geometry::Rectangle { .. })
        });
        financial_edges(&mut captured, candle);
    }
    captured
}

/// The least-squares map `a * native + b` of the native positions onto the source's.
fn fit(pairs: &[(f64, f64)]) -> (f64, f64) {
    let n = pairs.len() as f64;
    let (mx, my) = pairs.iter().fold((0.0, 0.0), |(x, y), (a, b)| (x + a / n, y + b / n));
    let (cov, var) = pairs
        .iter()
        .fold((0.0, 0.0), |(c, v), (a, b)| (c + (a - mx) * (b - my), v + (a - mx) * (a - mx)));
    if var < 1e-9 {
        (1.0, my - mx)
    } else {
        let a = cov / var;
        (a, my - a * mx)
    }
}

/// Runs `suite` and compares each of its layers with its baseline, frame by frame.
fn run(suite: Suite<'_>) {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let baselines: Vec<_> = suite
        .layers
        .iter()
        .map(|layer| baseline(layer.baseline, layer.visual))
        .collect();
    // The plot of the source, from the final frames of the native chart at its own plot.
    let (native, plot) = frames(&suite, None);
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for (layer, expected) in suite.layers.iter().zip(&baselines) {
        let captured = capture(&native, layer);
        let (found, wanted) = (captured.last().unwrap(), expected.last().unwrap());
        assert_eq!(found.len(), wanted.len(), "the points of series {}", layer.series);
        for (found, wanted) in found.iter().zip(wanted) {
            let (f, w) = (layer.visual.anchor(found), layer.visual.anchor(wanted));
            xs.push((f.x, w.x));
            ys.push((f.y, w.y));
        }
    }
    let ((ax, bx), (ay, by)) = (fit(&xs), fit(&ys));
    let source_plot = Rect::new(
        ax * plot.x + bx,
        ay * plot.y + by,
        ax * plot.width,
        ay * plot.height,
    );

    let (frames, _) = frames(&suite, Some(source_plot));
    for (layer, expected) in suite.layers.iter().zip(&baselines) {
        let captured = capture(&frames, layer);
        assert_eq!(captured.len(), expected.len(), "frames");
        for (step, (found, wanted)) in captured.iter().zip(expected).enumerate() {
            assert_eq!(found.len(), wanted.len(), "visuals of frame {step}");
            for (point, (found, wanted)) in found.iter().zip(wanted).enumerate() {
                for (key, (f, w)) in found.iter().zip(wanted).enumerate() {
                    if layer.at_end_only == Some(key) && step + 1 < expected.len() {
                        continue;
                    }
                    assert!(
                        (f - w).abs() <= layer.visual.tolerance(key),
                        "{}: frame {step} ({} ms), point {point}, {}: {f} where the source has \
                         {w}\n  native: {found:?}\n  source: {wanted:?}\n  plot of the source: \
                         {source_plot:?}",
                        layer.name,
                        step as f64 * STEP_MS,
                        layer.visual.keys()[key],
                    );
                }
            }
        }
    }
}

macro_rules! baselines {
    ($($name:ident),* $(,)?) => {
        $(
            #[allow(non_upper_case_globals)]
            const $name: &str =
                include_str!(concat!("tests/animation_baselines/", stringify!($name), ".json"));
        )*
    };
}

baselines!(
    ColumnSeries_FirstDraw,
    ColumnSeries_DataChange,
    RowSeries_FirstDraw,
    RowSeries_DataChange,
    StackedColumnSeries_FirstDraw_Layer1,
    StackedColumnSeries_FirstDraw_Layer2,
    StackedRowSeries_FirstDraw_Layer1,
    StackedRowSeries_FirstDraw_Layer2,
    LineSeries_FirstDraw,
    LineSeries_DataChange,
    StepLineSeries_FirstDraw,
    StepLineSeries_DataChange,
    ScatterSeries_FirstDraw,
    ScatterSeries_DataChange,
    StackedAreaSeries_FirstDraw_Layer1,
    StackedAreaSeries_FirstDraw_Layer2,
    StackedAreaSeries_DataChange_Layer2,
    StackedStepAreaSeries_FirstDraw_Layer1,
    StackedStepAreaSeries_FirstDraw_Layer2,
    RangeColumnSeries_FirstDraw,
    RangeColumnSeries_DataChange,
    RangeRowSeries_FirstDraw,
    RangeRowSeries_DataChange,
    RangeLineSeries_FirstDraw,
    RangeLineSeries_DataChange,
    BoxSeries_FirstDraw,
    BoxSeries_DataChange,
    CandlestickSeries_FirstDraw,
    CandlestickSeries_DataChange,
    OhlcSeries_FirstDraw,
    OhlcSeries_DataChange,
    HeatSeries_FirstDraw,
    PolarLineSeries_FirstDraw,
    PolarLineSeries_DataChange,
);

/// A series of the generated class of `kind` with `values` on the chart, with the source's
/// values where the native defaults differ (see the module documentation).
fn add(chart: &Chart, kind: SeriesKind, values: &[Coordinate]) {
    use crate::*;
    let series: Ref<ChartSeries> = match kind {
        SeriesKind::Column => ColumnSeries::new().upcast(),
        SeriesKind::Row => RowSeries::new().upcast(),
        SeriesKind::StackedColumn => StackedColumnSeries::new().upcast(),
        SeriesKind::StackedRow => StackedRowSeries::new().upcast(),
        SeriesKind::Line => LineSeries::new().upcast(),
        SeriesKind::StepLine => StepLineSeries::new().upcast(),
        SeriesKind::StackedArea => StackedAreaSeries::new().upcast(),
        SeriesKind::StackedStepArea => StackedStepAreaSeries::new().upcast(),
        SeriesKind::Scatter => ScatterSeries::new().upcast(),
        SeriesKind::RangeColumn => RangeColumnSeries::new().upcast(),
        SeriesKind::RangeRow => RangeRowSeries::new().upcast(),
        SeriesKind::RangeLine => RangeLineSeries::new().upcast(),
        SeriesKind::Box => BoxSeries::new().upcast(),
        SeriesKind::Financial => CandlesticksSeries::new().upcast(),
        SeriesKind::Ohlc => OhlcSeries::new().upcast(),
        SeriesKind::Heat => HeatSeries::new().upcast(),
        SeriesKind::PolarLine => PolarLineSeries::new().upcast(),
        kind => panic!("no suite for {kind:?}"),
    };
    match kind {
        // `GeometrySize` of the theme's line, step line and polar line rules.
        SeriesKind::Line | SeriesKind::StepLine | SeriesKind::PolarLine => {
            series.set_geometry_size(12.0)
        }
        // `Padding` of `BarSeries`.
        kind if kind.is_bar()
            && !matches!(kind, SeriesKind::Box | SeriesKind::Financial | SeriesKind::Ohlc) =>
        {
            series.set_padding(2.0)
        }
        // `MaxBarWidth` of the theme's box rule and `Padding` of `CoreBoxSeries`.
        SeriesKind::Box => {
            series.set_max_bar_width(60.0);
            series.set_padding(5.0);
        }
        // `MaxBarWidth` of `CoreFinancialSeries`.
        SeriesKind::Financial | SeriesKind::Ohlc => series.set_max_bar_width(25.0),
        // `GeometrySize` of `CoreScatterSeries`.
        SeriesKind::Scatter => series.set_geometry_size(24.0),
        _ => {}
    }
    series.set_coordinates(values.iter().copied());
    chart.series().add(series);
}

fn numbers(values: &[f64]) -> Vec<Coordinate> {
    values
        .iter()
        .enumerate()
        .map(|(i, &y)| Coordinate::new(i as f64, y))
        .collect()
}

/// An axis with the fixed limits of the source's suites (`MinLimit`, `MaxLimit`).
fn limits(axes: &crate::Axes, min: f64, max: f64) {
    let axis = crate::Axis::new();
    axis.set_min_limit(Some(min));
    axis.set_max_limit(Some(max));
    axes.add(axis);
}

/// The points of a series, which a data change of the source changes in place.
fn points(chart: &Chart, series: usize) -> Vec<Ref<crate::ChartPoint>> {
    chart.series().get(series).values().to_vec()
}

fn set_numbers(chart: &Chart, series: usize, values: &[f64]) {
    for (point, &y) in points(chart, series).iter().zip(values) {
        point.set_y(y);
    }
}

fn set_ranges(chart: &Chart, ranges: &[(f64, f64)]) {
    for (point, &(low, high)) in points(chart, 0).iter().zip(ranges) {
        point.set_y(high);
        point.set_tertiary_value(low);
    }
}

/// The source's data change of a value series: 10, 20, 30 to 35, 5, 15.
fn change_numbers(chart: &Chart) {
    set_numbers(chart, 0, &[35.0, 5.0, 15.0]);
}

/// The values of the source's stacked suites.
const STACKED: [[f64; 3]; 2] = [[5.0, 10.0, 15.0], [3.0, 7.0, 11.0]];

fn column_chart(kind: SeriesKind) -> impl Fn(&Chart) {
    move |chart: &Chart| {
        add(chart, kind, &numbers(&[10.0, 20.0, 30.0]));
        if kind.is_row() {
            limits(&chart.x_axes(), 0.0, 40.0);
        } else {
            limits(&chart.y_axes(), 0.0, 40.0);
        }
    }
}

fn stacked_chart(kind: SeriesKind) -> impl Fn(&Chart) {
    move |chart: &Chart| {
        for values in STACKED {
            add(chart, kind, &numbers(&values));
        }
        if kind.is_row() {
            limits(&chart.x_axes(), 0.0, 40.0);
        } else {
            limits(&chart.y_axes(), 0.0, 40.0);
        }
    }
}

const RANGES: [(f64, f64); 3] = [(10.0, 30.0), (20.0, 40.0), (5.0, 25.0)];
/// The data change of the range suites: shrink, grow and shift.
const CHANGED_RANGES: [(f64, f64); 3] = [(15.0, 25.0), (10.0, 45.0), (20.0, 30.0)];

fn range_chart(kind: SeriesKind) -> impl Fn(&Chart) {
    move |chart: &Chart| {
        let values: Vec<_> = RANGES
            .iter()
            .enumerate()
            .map(|(i, &(low, high))| Coordinate::range(i as f64, high, low))
            .collect();
        add(chart, kind, &values);
        if kind.is_row() {
            limits(&chart.x_axes(), 0.0, 50.0);
        } else {
            limits(&chart.y_axes(), 0.0, 50.0);
        }
    }
}

macro_rules! layer {
    ($series:expr, $visual:ident, $baseline:ident) => {
        Layer {
            series: $series,
            visual: Visual::$visual,
            name: stringify!($baseline),
            baseline: $baseline,
            at_end_only: None,
        }
    };
}

fn cartesian<'a>(
    build: &'a dyn Fn(&Chart),
    change: Option<&'a dyn Fn(&Chart)>,
    layers: &'a [Layer],
) -> Suite<'a> {
    Suite {
        kind: ChartKind::Cartesian,
        build,
        change,
        layers,
    }
}

// BarSeriesAnimationTests.ColumnSeries_FirstDraw_BarsGrowFromPivotToFinalHeight
#[test]
fn source_column_series_first_draw_bars_grow_from_pivot_to_final_height() {
    let build = column_chart(SeriesKind::Column);
    run(cartesian(&build, None, &[layer!(0, Bar, ColumnSeries_FirstDraw)]));
}

// BarSeriesAnimationTests.ColumnSeries_DataChange_BarsAnimateFromPreviousToNewHeight
#[test]
fn source_column_series_data_change_bars_animate_from_previous_to_new_height() {
    let build = column_chart(SeriesKind::Column);
    let change: &dyn Fn(&Chart) = &change_numbers;
    run(cartesian(&build, Some(change), &[layer!(0, Bar, ColumnSeries_DataChange)]));
}

// BarSeriesAnimationTests.RowSeries_FirstDraw_BarsGrowFromPivotToFinalWidth
#[test]
fn source_row_series_first_draw_bars_grow_from_pivot_to_final_width() {
    let build = column_chart(SeriesKind::Row);
    run(cartesian(&build, None, &[layer!(0, Bar, RowSeries_FirstDraw)]));
}

// BarSeriesAnimationTests.RowSeries_DataChange_BarsAnimateFromPreviousToNewWidth
#[test]
fn source_row_series_data_change_bars_animate_from_previous_to_new_width() {
    let build = column_chart(SeriesKind::Row);
    let change: &dyn Fn(&Chart) = &change_numbers;
    run(cartesian(&build, Some(change), &[layer!(0, Bar, RowSeries_DataChange)]));
}

// BarSeriesAnimationTests.StackedColumnSeries_FirstDraw_StackedBarsGrowFromPivot
#[test]
fn source_stacked_column_series_first_draw_stacked_bars_grow_from_pivot() {
    let build = stacked_chart(SeriesKind::StackedColumn);
    run(cartesian(
        &build,
        None,
        &[
            layer!(0, Bar, StackedColumnSeries_FirstDraw_Layer1),
            layer!(1, Bar, StackedColumnSeries_FirstDraw_Layer2),
        ],
    ));
}

// BarSeriesAnimationTests.StackedRowSeries_FirstDraw_StackedBarsGrowFromPivot
#[test]
fn source_stacked_row_series_first_draw_stacked_bars_grow_from_pivot() {
    let build = stacked_chart(SeriesKind::StackedRow);
    run(cartesian(
        &build,
        None,
        &[
            layer!(0, Bar, StackedRowSeries_FirstDraw_Layer1),
            layer!(1, Bar, StackedRowSeries_FirstDraw_Layer2),
        ],
    ));
}

// LineSeriesAnimationTests.LineSeries_FirstDraw_MarkersRiseFromPivotToValues
#[test]
fn source_line_series_first_draw_markers_rise_from_pivot_to_values() {
    let build = column_chart(SeriesKind::Line);
    run(cartesian(&build, None, &[layer!(0, CentredMarker, LineSeries_FirstDraw)]));
}

// LineSeriesAnimationTests.LineSeries_DataChange_MarkersAnimateFromPreviousToNew
#[test]
fn source_line_series_data_change_markers_animate_from_previous_to_new() {
    let build = column_chart(SeriesKind::Line);
    let change: &dyn Fn(&Chart) = &change_numbers;
    run(cartesian(
        &build,
        Some(change),
        &[layer!(0, CentredMarker, LineSeries_DataChange)],
    ));
}

// StepLineSeriesAnimationTests.StepLineSeries_FirstDraw_MarkersRiseFromPivotToValues
#[test]
fn source_step_line_series_first_draw_markers_rise_from_pivot_to_values() {
    let build = column_chart(SeriesKind::StepLine);
    run(cartesian(&build, None, &[layer!(0, CentredMarker, StepLineSeries_FirstDraw)]));
}

// StepLineSeriesAnimationTests.StepLineSeries_DataChange_MarkersAnimateFromPreviousToNew
#[test]
fn source_step_line_series_data_change_markers_animate_from_previous_to_new() {
    let build = column_chart(SeriesKind::StepLine);
    let change: &dyn Fn(&Chart) = &change_numbers;
    run(cartesian(
        &build,
        Some(change),
        &[layer!(0, CentredMarker, StepLineSeries_DataChange)],
    ));
}

fn scatter_chart(chart: &Chart) {
    let values = [(2.0, 10.0), (4.0, 20.0), (6.0, 30.0)].map(|(x, y)| Coordinate::new(x, y));
    add(chart, SeriesKind::Scatter, &values);
    limits(&chart.x_axes(), 0.0, 10.0);
    limits(&chart.y_axes(), 0.0, 40.0);
}

// ScatterSeriesAnimationTests.ScatterSeries_FirstDraw_PointsAppearAtMappedCoordinates
#[test]
fn source_scatter_series_first_draw_points_appear_at_mapped_coordinates() {
    run(cartesian(&scatter_chart, None, &[layer!(0, Marker, ScatterSeries_FirstDraw)]));
}

// ScatterSeriesAnimationTests.ScatterSeries_DataChange_PointsMigrateToNewCoordinates
#[test]
fn source_scatter_series_data_change_points_migrate_to_new_coordinates() {
    let change = |chart: &Chart| {
        for (point, (x, y)) in points(chart, 0).iter().zip([(8.0, 35.0), (1.0, 5.0), (5.0, 15.0)]) {
            point.set_x(x);
            point.set_y(y);
        }
    };
    run(cartesian(
        &scatter_chart,
        Some(&change),
        &[layer!(0, Marker, ScatterSeries_DataChange)],
    ));
}

// StackedAreaSeriesAnimationTests.StackedAreaSeries_FirstDraw_MarkersStackFromPivot
#[test]
fn source_stacked_area_series_first_draw_markers_stack_from_pivot() {
    let build = stacked_chart(SeriesKind::StackedArea);
    run(cartesian(
        &build,
        None,
        &[
            layer!(0, Vertex, StackedAreaSeries_FirstDraw_Layer1),
            layer!(1, Vertex, StackedAreaSeries_FirstDraw_Layer2),
        ],
    ));
}

// StackedAreaSeriesAnimationTests.StackedAreaSeries_DataChange_MarkersAnimateFromPreviousToNew
#[test]
fn source_stacked_area_series_data_change_markers_animate_from_previous_to_new() {
    let build = stacked_chart(SeriesKind::StackedArea);
    let change = |chart: &Chart| {
        set_numbers(chart, 0, &[8.0, 4.0, 10.0]);
        set_numbers(chart, 1, &[1.0, 12.0, 6.0]);
    };
    run(cartesian(
        &build,
        Some(&change),
        &[layer!(1, Vertex, StackedAreaSeries_DataChange_Layer2)],
    ));
}

// StackedStepAreaSeriesAnimationTests.StackedStepAreaSeries_FirstDraw_MarkersStackFromPivot
#[test]
fn source_stacked_step_area_series_first_draw_markers_stack_from_pivot() {
    let build = stacked_chart(SeriesKind::StackedStepArea);
    run(cartesian(
        &build,
        None,
        &[
            layer!(0, Vertex, StackedStepAreaSeries_FirstDraw_Layer1),
            layer!(1, Vertex, StackedStepAreaSeries_FirstDraw_Layer2),
        ],
    ));
}

// RangeBarSeriesAnimationTests.RangeColumnSeries_FirstDraw_BarsGrowFromMidpointToFullHeight
#[test]
fn source_range_column_series_first_draw_bars_grow_from_midpoint_to_full_height() {
    let build = range_chart(SeriesKind::RangeColumn);
    run(cartesian(&build, None, &[layer!(0, Bar, RangeColumnSeries_FirstDraw)]));
}

// RangeBarSeriesAnimationTests.RangeRowSeries_FirstDraw_BarsGrowFromMidpointToFullWidth
#[test]
fn source_range_row_series_first_draw_bars_grow_from_midpoint_to_full_width() {
    let build = range_chart(SeriesKind::RangeRow);
    run(cartesian(&build, None, &[layer!(0, Bar, RangeRowSeries_FirstDraw)]));
}

// RangeBarSeriesAnimationTests.RangeColumnSeries_DataChange_BarsAnimateBetweenRanges
#[test]
fn source_range_column_series_data_change_bars_animate_between_ranges() {
    let build = range_chart(SeriesKind::RangeColumn);
    let change = |chart: &Chart| set_ranges(chart, &CHANGED_RANGES);
    run(cartesian(
        &build,
        Some(&change),
        &[layer!(0, Bar, RangeColumnSeries_DataChange)],
    ));
}

// RangeBarSeriesAnimationTests.RangeRowSeries_DataChange_BarsAnimateBetweenRanges
#[test]
fn source_range_row_series_data_change_bars_animate_between_ranges() {
    let build = range_chart(SeriesKind::RangeRow);
    let change = |chart: &Chart| set_ranges(chart, &CHANGED_RANGES);
    run(cartesian(&build, Some(&change), &[layer!(0, Bar, RangeRowSeries_DataChange)]));
}

// RangeLineSeriesAnimationTests.RangeLineSeries_FirstDraw_MarkersGrowFromMidpointToEndpoints
#[test]
fn source_range_line_series_first_draw_markers_grow_from_midpoint_to_endpoints() {
    let build = range_chart(SeriesKind::RangeLine);
    run(cartesian(&build, None, &[layer!(0, RangeMarkers, RangeLineSeries_FirstDraw)]));
}

// RangeLineSeriesAnimationTests.RangeLineSeries_DataChange_MarkersAnimateBetweenEndpoints
#[test]
fn source_range_line_series_data_change_markers_animate_between_endpoints() {
    let build = range_chart(SeriesKind::RangeLine);
    let change = |chart: &Chart| set_ranges(chart, &CHANGED_RANGES);
    run(cartesian(
        &build,
        Some(&change),
        &[layer!(0, RangeMarkers, RangeLineSeries_DataChange)],
    ));
}

/// `BoxValue(max, thirdQuartile, median, firstQuartile, min)` of the source at category `x`.
fn box_value(x: f64, [max, third, median, first, min]: [f64; 5]) -> Coordinate {
    Coordinate::box_value(x, max, third, first, min, median)
}

fn box_chart(chart: &Chart) {
    let values = [
        [35.0, 28.0, 22.0, 18.0, 12.0],
        [32.0, 26.0, 20.0, 14.0, 8.0],
        [38.0, 30.0, 24.0, 20.0, 15.0],
    ];
    let values: Vec<_> =
        values.into_iter().enumerate().map(|(i, v)| box_value(i as f64, v)).collect();
    add(chart, SeriesKind::Box, &values);
    limits(&chart.y_axes(), 0.0, 40.0);
}

/// The layer of a box suite. The left of a box of the source moves 2.5 px in the first draw
/// and the data change, where every other dimension starts in place: the source measures the
/// chart a second time at the first frame, after its axis labels are measured, and the visual
/// created at the first measure moves to the left of the second one; the native chart measures
/// once. The left is compared in the last frame only.
fn box_layer(layer: Layer) -> [Layer; 1] {
    [Layer {
        at_end_only: Some(0),
        ..layer
    }]
}

// BoxSeriesAnimationTests.BoxSeries_FirstDraw_BoxesAppearWithQuartiles
#[test]
fn source_box_series_first_draw_boxes_appear_with_quartiles() {
    run(cartesian(&box_chart, None, &box_layer(layer!(0, Box, BoxSeries_FirstDraw))));
}

// BoxSeriesAnimationTests.BoxSeries_DataChange_BoxesAnimateQuartilesToNewValues: the source
// replaces the models, so new boxes enter from their median.
#[test]
fn source_box_series_data_change_boxes_animate_quartiles_to_new_values() {
    let change = |chart: &Chart| {
        let values = [
            [39.0, 32.0, 28.0, 22.0, 18.0],
            [25.0, 20.0, 15.0, 10.0, 5.0],
            [33.0, 27.0, 22.0, 18.0, 12.0],
        ];
        chart.series().get(0).set_coordinates(
            values.into_iter().enumerate().map(|(i, v)| box_value(i as f64, v)),
        );
    };
    run(cartesian(&box_chart, Some(&change), &box_layer(layer!(0, Box, BoxSeries_DataChange))));
}

/// `FinancialPointI(high, open, close, low)` of the source at category `x`.
fn financial(x: usize, [high, open, close, low]: [f64; 4]) -> Coordinate {
    Coordinate::financial(x as f64, high, open, close, low)
}

fn financial_chart(kind: SeriesKind) -> impl Fn(&Chart) {
    move |chart: &Chart| {
        let values = [[35.0, 25.0, 20.0, 15.0], [30.0, 22.0, 28.0, 18.0], [32.0, 27.0, 24.0, 19.0]];
        let values: Vec<_> = values.into_iter().enumerate().map(|(i, v)| financial(i, v)).collect();
        add(chart, kind, &values);
        limits(&chart.y_axes(), 0.0, 40.0);
    }
}

/// The source replaces the models of a financial series, so new bars enter from their open.
fn change_financial(chart: &Chart) {
    let values = [[38.0, 30.0, 36.0, 28.0], [25.0, 23.0, 18.0, 15.0], [33.0, 29.0, 31.0, 25.0]];
    chart
        .series()
        .get(0)
        .set_coordinates(values.into_iter().enumerate().map(|(i, v)| financial(i, v)));
}

// CandlestickSeriesAnimationTests.CandlestickSeries_FirstDraw_CandlesAppearWithOHLC
#[test]
fn source_candlestick_series_first_draw_candles_appear_with_ohlc() {
    let build = financial_chart(SeriesKind::Financial);
    run(cartesian(&build, None, &[layer!(0, Financial, CandlestickSeries_FirstDraw)]));
}

// CandlestickSeriesAnimationTests.CandlestickSeries_DataChange_CandlesAnimateOHLCToNewValues
#[test]
fn source_candlestick_series_data_change_candles_animate_ohlc_to_new_values() {
    let build = financial_chart(SeriesKind::Financial);
    let change: &dyn Fn(&Chart) = &change_financial;
    run(cartesian(
        &build,
        Some(change),
        &[layer!(0, Financial, CandlestickSeries_DataChange)],
    ));
}

// OhlcSeriesAnimationTests.OhlcSeries_FirstDraw_BarsAppearWithOHLC
#[test]
fn source_ohlc_series_first_draw_bars_appear_with_ohlc() {
    let build = financial_chart(SeriesKind::Ohlc);
    run(cartesian(&build, None, &[layer!(0, Financial, OhlcSeries_FirstDraw)]));
}

// OhlcSeriesAnimationTests.OhlcSeries_DataChange_BarsAnimateOHLCToNewValues
#[test]
fn source_ohlc_series_data_change_bars_animate_ohlc_to_new_values() {
    let build = financial_chart(SeriesKind::Ohlc);
    let change: &dyn Fn(&Chart) = &change_financial;
    run(cartesian(&build, Some(change), &[layer!(0, Financial, OhlcSeries_DataChange)]));
}

// HeatSeriesAnimationTests.HeatSeries_FirstDraw_CellColorsInterpolateAcrossGradient
#[test]
fn source_heat_series_first_draw_cell_colors_interpolate_across_gradient() {
    let build = |chart: &Chart| {
        let values = [(0.0, 0.0, 1.0), (1.0, 0.0, 5.0), (0.0, 1.0, 3.0), (1.0, 1.0, 9.0)]
            .map(|(x, y, w)| Coordinate::weighted(x, y, w));
        add(chart, SeriesKind::Heat, &values);
        limits(&chart.x_axes(), -0.5, 1.5);
        limits(&chart.y_axes(), -0.5, 1.5);
    };
    run(cartesian(&build, None, &[layer!(0, Heat, HeatSeries_FirstDraw)]));
}

fn polar_chart(chart: &Chart) {
    add(chart, SeriesKind::PolarLine, &numbers(&[10.0, 20.0, 30.0]));
    // The radius axes of a polar chart are its Y axes.
    limits(&chart.y_axes(), 0.0, 40.0);
}

// PolarLineSeriesAnimationTests.PolarLineSeries_FirstDraw_MarkersAppearAtMappedPolarCoords
#[test]
fn source_polar_line_series_first_draw_markers_appear_at_mapped_polar_coords() {
    run(Suite {
        kind: ChartKind::Polar,
        build: &polar_chart,
        change: None,
        layers: &[layer!(0, Marker, PolarLineSeries_FirstDraw)],
    });
}

// PolarLineSeriesAnimationTests.PolarLineSeries_DataChange_MarkersMigrateOnPolarSurface
#[test]
fn source_polar_line_series_data_change_markers_migrate_on_polar_surface() {
    run(Suite {
        kind: ChartKind::Polar,
        build: &polar_chart,
        change: Some(&change_numbers),
        layers: &[layer!(0, Marker, PolarLineSeries_DataChange)],
    });
}



/// The `EasingFunction` of the chart (`IChartView.EasingFunction`) eases its transitions: half
/// way through the first draw of a column, its height is the eased half of its height; a chart
/// without one eases with `ExponentialOut`, the default of the source's settings.
#[test]
fn the_easing_function_of_the_chart_eases_its_transitions() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let height_at_half = |easing: Option<ChartEasingFunction>| {
        let chart = crate::CartesianChart::new();
        chart.set_animations_speed(ANIMATION_MS);
        chart.set_easing_function(easing);
        column_chart(SeriesKind::Column)(&chart);
        chart.attached.set(true);
        chart.test_now.set(Some(0.0));
        let last = chart.scene(SIZE).unwrap();
        let half = chart.transition.borrow().as_ref().unwrap().sample(ANIMATION_MS * 0.5);
        chart.attached.set(false);
        chart.stop_animation();
        let height = |scene: &Scene| Visual::Bar.capture(scene, &last, 0)[0][3];
        height(&half) / height(&last)
    };
    let quadratic = ChartEasingFunction::new(EasingFunctions::quadratic_in);
    assert!((height_at_half(Some(quadratic)) - EasingFunctions::quadratic_in(0.5)).abs() < 1e-9);
    assert!((height_at_half(None) - EasingFunctions::exponential_out(0.5)).abs() < 1e-9);
    assert!(
        (height_at_half(None) - ferroui_livecharts::DEFAULT_EASING(0.5)).abs() < 1e-9,
        "the default easing"
    );
}

/// AxisAnimationTests.XAxis_FirstDraw_SeparatorsAndLabelsAppearAtFinalPositions and
/// YAxis_FirstDraw_SeparatorsAndLabelsAppearAtFinalPositions: the separators and labels of the
/// axes are where they end in every frame of the first draw, while the bars grow.
#[test]
fn source_axes_first_draw_separators_and_labels_appear_at_final_positions() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let chart = crate::CartesianChart::new();
    chart.set_animations_speed(ANIMATION_MS);
    chart.set_easing_function(Some(ChartEasingFunction::new(EasingFunctions::lineal)));
    let build = column_chart(SeriesKind::Column);
    build(&chart);
    limits(&chart.x_axes(), 0.0, 40.0);
    chart.attached.set(true);
    chart.test_now.set(Some(0.0));
    let last = chart.scene(SIZE).unwrap();
    let axes = |scene: &Scene| -> Vec<ferroui_livecharts::Primitive> {
        scene.primitives.iter().filter(|p| p.id.is_none()).cloned().collect()
    };
    let expected = axes(&last);
    assert!(expected.iter().any(|p| matches!(p.geometry, Geometry::Line { .. })));
    assert!(expected.iter().any(|p| matches!(p.geometry, Geometry::Text { .. })));
    {
        let transition = chart.transition.borrow();
        let transition = transition.as_ref().expect("the bars grow");
        for step in 0..=10 {
            let frame = transition.sample(step as f64 * STEP_MS);
            assert_eq!(axes(&frame), expected, "frame {step}");
        }
    }
    chart.attached.set(false);
    chart.stop_animation();
}
