//! The animation suites of the source (`tests/CoreTests/SeriesTests/*AnimationTests`), restated on
//! the native scene transition: the fixture of each source test (the series, the values and their
//! change, a 400 by 400 chart, the fixed axis limits), a transition over 1000 ms in the `Lineal`
//! easing the source tests set as the `EasingFunction` of the chart, and the eleven frames from 0
//! to 1000 ms in steps of 100 ms that the source captures.
//!
//! The source compares each frame with its `AnimationBaselines/*.json`. Every value of those
//! baselines moves linearly from its first frame to its last (the easing is `Lineal`), and the
//! first frame of a first draw is where the visual enters. The native layout measures its axis
//! labels with its own text stack, so the positions in pixels differ from the source's; what the
//! tests compare is the contract of the baselines: where each visual enters, that it moves
//! linearly, that it ends where the scene draws it, and the proportions of the final visuals.

use crate::scene_transition::SceneTransition;
use ferroui_base::{Rect, Size};
use ferroui_livecharts::{
    Axis, CartesianChartEngine, CartesianMeasurement, CartesianOptions, Coordinate,
    EasingFunctions, Geometry, PathCommand, Scene, Series, SeriesKind,
};
use std::rc::Rc;

const ANIMATION_MS: f64 = 1000.0;
const STEP_MS: f64 = 100.0;
const FRAMES: usize = 11;
/// The tolerance of the source's comparisons.
const TOLERANCE: f64 = 0.5;

fn limits(min: f64, max: f64) -> Axis {
    Axis {
        min_limit: Some(min),
        max_limit: Some(max),
        ..Axis::default()
    }
}

fn measure(series: &[Series], x: Axis, y: Axis) -> CartesianMeasurement {
    CartesianChartEngine::measure_with_axes(
        Size::new(400.0, 400.0),
        series,
        &[x],
        &[y],
        &CartesianOptions::default(),
    )
    .unwrap()
}

/// The frames of a transition from `from` to `to` in the `Lineal` easing.
fn frames(from: Scene, to: Scene) -> Vec<Scene> {
    let transition = SceneTransition::new(Rc::new(from), Rc::new(to), 0.0, ANIMATION_MS)
        .with_easing(Rc::new(EasingFunctions::lineal));
    (0..FRAMES)
        .map(|k| transition.sample(k as f64 * STEP_MS))
        .collect()
}

/// The frames of the first draw of `series`.
fn first_draw(series: &[Series], x: Axis, y: Axis) -> (CartesianMeasurement, Vec<Scene>) {
    let measured = measure(series, x, y);
    let seed = CartesianChartEngine::first_draw(
        &measured.scene,
        series,
        &measured.x_scales,
        &measured.y_scales,
    );
    let frames = frames(seed, measured.scene.clone());
    (measured, frames)
}

/// The frames of a change of the data from `before` to `after`.
fn data_change(before: &[Series], after: &[Series], x: Axis, y: Axis) -> Vec<Scene> {
    let from = measure(before, x.clone(), y.clone()).scene;
    let to = measure(after, x, y).scene;
    frames(from, to)
}

#[derive(Clone, Copy, PartialEq)]
enum Visual {
    Rectangle,
    Marker,
}

/// The visual of every point of a series, in point order (two markers for a range line: the
/// high, then the low).
fn visuals(scene: &Scene, series: usize, visual: Visual) -> Vec<Rect> {
    let mut found: Vec<_> = scene
        .primitives
        .iter()
        .filter_map(|p| match (&p.geometry, p.id, visual) {
            (Geometry::Rectangle { rect, .. }, Some(id), Visual::Rectangle)
                if id.series == series && id.point != usize::MAX =>
            {
                Some((id.point, *rect))
            }
            (Geometry::Ellipse(rect), Some(id), Visual::Marker) if id.series == series => {
                Some((id.point, *rect))
            }
            _ => None,
        })
        .collect();
    found.sort_by_key(|(point, _)| *point);
    found.into_iter().map(|(_, rect)| rect).collect()
}

fn trajectory(frames: &[Scene], series: usize, visual: Visual) -> Vec<Vec<Rect>> {
    frames
        .iter()
        .map(|frame| visuals(frame, series, visual))
        .collect()
}

fn parts(rect: Rect) -> [f64; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

/// Every visual moves linearly from its first frame to its last, as every value of the
/// baselines does, and the last frame is the measured scene.
fn assert_linear(trajectory: &[Vec<Rect>], end: &[Rect], what: &str) {
    assert_eq!(trajectory.len(), FRAMES, "{what}: frames");
    let first = &trajectory[0];
    let last = &trajectory[FRAMES - 1];
    assert_eq!(last, end, "{what}: the last frame is the measured scene");
    for (k, frame) in trajectory.iter().enumerate() {
        assert_eq!(frame.len(), end.len(), "{what}: visuals of frame {k}");
        let t = k as f64 / (FRAMES - 1) as f64;
        for (i, rect) in frame.iter().enumerate() {
            for (part, ((value, a), b)) in parts(*rect)
                .iter()
                .zip(parts(first[i]))
                .zip(parts(last[i]))
                .enumerate()
            {
                let expected = a + (b - a) * t;
                assert!(
                    (value - expected).abs() < 1e-6,
                    "{what}: visual {i}, part {part}, frame {k}: {value} != {expected}"
                );
            }
        }
    }
}

fn assert_close(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() < TOLERANCE,
        "{what}: {actual} != {expected}"
    );
}

/// The final sizes are proportional to the values, as in the baselines (for example 83.02,
/// 166.04 and 249.06 for 10, 20 and 30).
fn assert_proportional(sizes: &[f64], values: &[f64], what: &str) {
    for (size, value) in sizes.iter().zip(values) {
        assert_close(size / sizes[0] * values[0], *value, what);
    }
}

fn columns(values: [f64; 3]) -> Series {
    Series::from_values(SeriesKind::Column, values)
}

fn ranges(kind: SeriesKind, values: [(f64, f64); 3]) -> Series {
    let mut series = Series::new(kind);
    series.values = values
        .iter()
        .enumerate()
        .map(|(i, &(low, high))| Coordinate::range(i as f64, high, low))
        .collect();
    series
}

// BarSeriesAnimationTests.ColumnSeries_FirstDraw_BarsGrowFromPivotToFinalHeight
#[test]
fn source_column_first_draw_grows_from_the_pivot() {
    let series = [columns([10.0, 20.0, 30.0])];
    let (measured, frames) = first_draw(&series, Axis::default(), limits(0.0, 40.0));
    let bars = trajectory(&frames, 0, Visual::Rectangle);
    let end = visuals(&measured.scene, 0, Visual::Rectangle);
    assert_eq!(bars[0].len(), 3);
    let pivot = measured.y_scales[0].to_pixels(0.0);
    for bar in &bars[0] {
        assert_close(bar.height, 0.0, "first-draw entry height");
        assert_close(bar.y, pivot, "first-draw entry at the pivot");
    }
    assert_linear(&bars, &end, "column first draw");
    let heights: Vec<f64> = end.iter().map(|bar| bar.height).collect();
    assert!(heights[0] > 0.0 && heights[0] < heights[1] && heights[1] < heights[2]);
    assert_proportional(&heights, &[10.0, 20.0, 30.0], "column heights");
}

// BarSeriesAnimationTests.ColumnSeries_DataChange_BarsAnimateFromPreviousToNewHeight
#[test]
fn source_column_data_change_moves_from_the_previous_heights() {
    let before = [columns([10.0, 20.0, 30.0])];
    let after = [columns([35.0, 5.0, 15.0])];
    let frames = data_change(&before, &after, Axis::default(), limits(0.0, 40.0));
    let bars = trajectory(&frames, 0, Visual::Rectangle);
    let stable = visuals(
        &measure(&before, Axis::default(), limits(0.0, 40.0)).scene,
        0,
        Visual::Rectangle,
    );
    let end = visuals(
        &measure(&after, Axis::default(), limits(0.0, 40.0)).scene,
        0,
        Visual::Rectangle,
    );
    for (bar, stable) in bars[0].iter().zip(&stable) {
        assert_close(
            bar.height,
            stable.height,
            "data change starts at the stable height",
        );
    }
    assert_linear(&bars, &end, "column data change");
    assert!(end[0].height > stable[0].height, "10 to 35 grows the bar");
    assert!(end[1].height < stable[1].height, "20 to 5 shrinks the bar");
    assert!(end[2].height < stable[2].height, "30 to 15 shrinks the bar");
}

// BarSeriesAnimationTests.RowSeries_FirstDraw_BarsGrowFromPivotToFinalWidth and
// RowSeries_DataChange_BarsAnimateFromPreviousToNewWidth
#[test]
fn source_row_first_draw_and_data_change() {
    let rows = |values: [f64; 3]| [Series::from_values(SeriesKind::Row, values)];
    let (measured, frames) = first_draw(
        &rows([10.0, 20.0, 30.0]),
        limits(0.0, 40.0),
        Axis::default(),
    );
    let bars = trajectory(&frames, 0, Visual::Rectangle);
    let end = visuals(&measured.scene, 0, Visual::Rectangle);
    let pivot = measured.x_scales[0].to_pixels(0.0);
    for bar in &bars[0] {
        assert_close(bar.width, 0.0, "first-draw entry width");
        assert_close(bar.x, pivot, "first-draw entry at the pivot");
    }
    assert_linear(&bars, &end, "row first draw");
    let widths: Vec<f64> = end.iter().map(|bar| bar.width).collect();
    assert_proportional(&widths, &[10.0, 20.0, 30.0], "row widths");

    let frames = data_change(
        &rows([10.0, 20.0, 30.0]),
        &rows([35.0, 5.0, 15.0]),
        limits(0.0, 40.0),
        Axis::default(),
    );
    let bars = trajectory(&frames, 0, Visual::Rectangle);
    let end = visuals(
        &measure(&rows([35.0, 5.0, 15.0]), limits(0.0, 40.0), Axis::default()).scene,
        0,
        Visual::Rectangle,
    );
    assert_linear(&bars, &end, "row data change");
    assert!(bars[0][0].width < end[0].width && bars[0][1].width > end[1].width);
}

// BarSeriesAnimationTests.StackedColumnSeries_FirstDraw_StackedBarsGrowFromPivot and
// StackedRowSeries_FirstDraw_StackedBarsGrowFromPivot: both layers enter at the pivot, the upper
// one too (the baselines of both layers start at the same pixel).
#[test]
fn source_stacked_bars_first_draw_grow_every_layer_from_the_pivot() {
    for (kind, horizontal) in [
        (SeriesKind::StackedColumn, false),
        (SeriesKind::StackedRow, true),
    ] {
        let series = [
            Series::from_values(kind, [5.0, 10.0, 15.0]),
            Series::from_values(kind, [3.0, 7.0, 11.0]),
        ];
        let (x, y) = if horizontal {
            (limits(0.0, 40.0), Axis::default())
        } else {
            (Axis::default(), limits(0.0, 40.0))
        };
        let (measured, frames) = first_draw(&series, x, y);
        let pivot = if horizontal {
            measured.x_scales[0].to_pixels(0.0)
        } else {
            measured.y_scales[0].to_pixels(0.0)
        };
        for layer in 0..2 {
            let bars = trajectory(&frames, layer, Visual::Rectangle);
            let end = visuals(&measured.scene, layer, Visual::Rectangle);
            for bar in &bars[0] {
                let (start, size) = if horizontal {
                    (bar.x, bar.width)
                } else {
                    (bar.y, bar.height)
                };
                assert_close(size, 0.0, "stacked entry size");
                assert_close(start, pivot, "stacked entry at the pivot");
            }
            assert_linear(&bars, &end, "stacked first draw");
        }
    }
}

// RangeBarSeriesAnimationTests.RangeColumnSeries_FirstDraw_BarsGrowFromMidpointToFullHeight,
// RangeRowSeries_FirstDraw_BarsGrowFromMidpointToFullWidth,
// RangeColumnSeries_DataChange_BarsAnimateBetweenRanges and
// RangeRowSeries_DataChange_BarsAnimateBetweenRanges
#[test]
fn source_range_bars_open_from_their_middle() {
    let values = [(10.0, 30.0), (20.0, 40.0), (5.0, 25.0)];
    for (kind, horizontal) in [
        (SeriesKind::RangeColumn, false),
        (SeriesKind::RangeRow, true),
    ] {
        let series = [ranges(kind, values)];
        let (x, y) = if horizontal {
            (limits(0.0, 50.0), Axis::default())
        } else {
            (Axis::default(), limits(0.0, 50.0))
        };
        let (measured, frames) = first_draw(&series, x, y);
        let bars = trajectory(&frames, 0, Visual::Rectangle);
        let end = visuals(&measured.scene, 0, Visual::Rectangle);
        for (bar, end) in bars[0].iter().zip(&end) {
            if horizontal {
                assert_close(bar.width, 0.0, "range row entry width");
                assert_close(
                    bar.x,
                    end.x + end.width * 0.5,
                    "range row entry at the middle",
                );
            } else {
                assert_close(bar.height, 0.0, "range column entry height");
                assert_close(
                    bar.y,
                    end.y + end.height * 0.5,
                    "range column entry at the middle",
                );
            }
        }
        assert_linear(&bars, &end, "range first draw");
    }
    let before = [ranges(SeriesKind::RangeColumn, values)];
    let after = [ranges(
        SeriesKind::RangeColumn,
        [(15.0, 25.0), (10.0, 45.0), (20.0, 30.0)],
    )];
    let frames = data_change(&before, &after, Axis::default(), limits(0.0, 50.0));
    let bars = trajectory(&frames, 0, Visual::Rectangle);
    let end = visuals(
        &measure(&after, Axis::default(), limits(0.0, 50.0)).scene,
        0,
        Visual::Rectangle,
    );
    assert_linear(&bars, &end, "range column data change");
    assert!(end[0].height < bars[0][0].height, "shrink");
    assert!(end[1].height > bars[0][1].height, "grow");
    assert!(end[2].y < bars[0][2].y, "shift up");
    let before = [ranges(SeriesKind::RangeRow, values)];
    let after = [ranges(
        SeriesKind::RangeRow,
        [(15.0, 25.0), (10.0, 45.0), (20.0, 30.0)],
    )];
    let frames = data_change(&before, &after, limits(0.0, 50.0), Axis::default());
    let bars = trajectory(&frames, 0, Visual::Rectangle);
    let end = visuals(
        &measure(&after, limits(0.0, 50.0), Axis::default()).scene,
        0,
        Visual::Rectangle,
    );
    assert_linear(&bars, &end, "range row data change");
    assert!(end[0].width < bars[0][0].width, "shrink");
    assert!(end[1].width > bars[0][1].width, "grow");
}

// LineSeriesAnimationTests.LineSeries_FirstDraw_MarkersRiseFromPivotToValues,
// StepLineSeriesAnimationTests.StepLineSeries_FirstDraw_MarkersRiseFromPivotToValues and the
// data changes of both: a marker enters at the pivot from a zero size, and the line rises with it.
#[test]
fn source_line_markers_rise_from_the_pivot() {
    for kind in [SeriesKind::Line, SeriesKind::StepLine] {
        let series = [Series::from_values(kind, [10.0, 20.0, 30.0])];
        let (measured, frames) = first_draw(&series, Axis::default(), limits(0.0, 40.0));
        let pivot = measured.y_scales[0].to_pixels(0.0);
        let markers = trajectory(&frames, 0, Visual::Marker);
        let end = visuals(&measured.scene, 0, Visual::Marker);
        assert_eq!(end.len(), 3);
        for (marker, end) in markers[0].iter().zip(&end) {
            assert_close(marker.width, 0.0, "marker entry size");
            assert_close(marker.y, pivot, "marker entry at the pivot");
            assert_close(
                marker.x,
                end.x + end.width * 0.5,
                "marker entry at its category",
            );
        }
        assert_linear(&markers, &end, "line first draw");
        // The line starts flat on the pivot.
        let line = frames[0]
            .primitives
            .iter()
            .find_map(|p| match (&p.geometry, p.id) {
                (Geometry::Path(commands), Some(id)) if id.series == 0 => Some(commands.clone()),
                _ => None,
            })
            .expect("a line");
        for command in &line {
            if let PathCommand::MoveTo(point) | PathCommand::LineTo(point) = command {
                assert_close(point.y, pivot, "the line enters on the pivot");
            }
        }

        let before = [Series::from_values(kind, [10.0, 20.0, 30.0])];
        let after = [Series::from_values(kind, [35.0, 5.0, 15.0])];
        let frames = data_change(&before, &after, Axis::default(), limits(0.0, 40.0));
        let markers = trajectory(&frames, 0, Visual::Marker);
        let end = visuals(
            &measure(&after, Axis::default(), limits(0.0, 40.0)).scene,
            0,
            Visual::Marker,
        );
        assert_linear(&markers, &end, "line data change");
        assert!(end[0].y < markers[0][0].y, "10 to 35 rises");
        assert!(end[1].y > markers[0][1].y, "20 to 5 falls");
    }
}

// ScatterSeriesAnimationTests.ScatterSeries_FirstDraw_PointsAppearAtMappedCoordinates and
// ScatterSeries_DataChange_PointsMigrateToNewCoordinates: a point grows about its centre, and
// migrates to its new coordinates.
#[test]
fn source_scatter_points_grow_about_their_centre_and_migrate() {
    let points = |values: [(f64, f64); 3]| {
        let mut series = Series::new(SeriesKind::Scatter);
        series.values = values.iter().map(|&(x, y)| Coordinate::new(x, y)).collect();
        [series]
    };
    let first = points([(2.0, 10.0), (4.0, 20.0), (6.0, 30.0)]);
    let (measured, frames) = first_draw(&first, limits(0.0, 10.0), limits(0.0, 40.0));
    let markers = trajectory(&frames, 0, Visual::Marker);
    let end = visuals(&measured.scene, 0, Visual::Marker);
    for (marker, end) in markers[0].iter().zip(&end) {
        assert_close(marker.width, 0.0, "scatter entry size");
        assert_close(
            marker.x,
            end.x + end.width * 0.5,
            "scatter entry at its centre",
        );
        assert_close(
            marker.y,
            end.y + end.height * 0.5,
            "scatter entry at its centre",
        );
    }
    assert_linear(&markers, &end, "scatter first draw");

    let moved = points([(8.0, 35.0), (1.0, 5.0), (5.0, 15.0)]);
    let frames = data_change(&first, &moved, limits(0.0, 10.0), limits(0.0, 40.0));
    let markers = trajectory(&frames, 0, Visual::Marker);
    let end = visuals(
        &measure(&moved, limits(0.0, 10.0), limits(0.0, 40.0)).scene,
        0,
        Visual::Marker,
    );
    assert_linear(&markers, &end, "scatter data change");
}

// RangeLineSeriesAnimationTests.RangeLineSeries_FirstDraw_MarkersGrowFromMidpointToEndpoints:
// the high and the low of a point both enter at their middle.
#[test]
fn source_range_line_markers_open_from_their_middle() {
    let series = [ranges(
        SeriesKind::RangeLine,
        [(10.0, 30.0), (20.0, 40.0), (5.0, 25.0)],
    )];
    let (measured, frames) = first_draw(&series, Axis::default(), limits(0.0, 50.0));
    let markers = trajectory(&frames, 0, Visual::Marker);
    let end = visuals(&measured.scene, 0, Visual::Marker);
    assert_eq!(end.len(), 6);
    for pair in markers[0].chunks(2).zip(end.chunks(2)) {
        let (start, end) = pair;
        let middle = (end[0].y + end[0].height * 0.5 + end[1].y + end[1].height * 0.5) * 0.5;
        assert_close(start[0].y, middle, "the high enters at the middle");
        assert_close(start[1].y, middle, "the low enters at the middle");
    }
    assert_linear(&markers, &end, "range line first draw");
}

// StackedAreaSeriesAnimationTests.StackedAreaSeries_FirstDraw_MarkersStackFromPivot and
// StackedStepAreaSeriesAnimationTests.StackedStepAreaSeries_FirstDraw_MarkersStackFromPivot: the
// points of both layers enter at the pivot.
#[test]
fn source_stacked_areas_rise_from_the_pivot() {
    for kind in [SeriesKind::StackedArea, SeriesKind::StackedStepArea] {
        let series = [
            Series::from_values(kind, [5.0, 10.0, 15.0]),
            Series::from_values(kind, [3.0, 7.0, 11.0]),
        ];
        let (measured, frames) = first_draw(&series, Axis::default(), limits(0.0, 40.0));
        let pivot = measured.y_scales[0].to_pixels(0.0);
        let mut paths = 0;
        for primitive in &frames[0].primitives {
            let (Geometry::Path(commands), Some(_)) = (&primitive.geometry, primitive.id) else {
                continue;
            };
            paths += 1;
            for command in commands {
                if let PathCommand::MoveTo(point) | PathCommand::LineTo(point) = command {
                    assert_close(point.y, pivot, "the area enters on the pivot");
                }
            }
        }
        assert!(paths >= 2, "both layers draw");
        assert_eq!(frames[FRAMES - 1], measured.scene);
    }
}

// BoxSeriesAnimationTests.BoxSeries_FirstDraw_BoxesAppearWithQuartiles: the box, its whiskers
// and its median enter at the median.
#[test]
fn source_box_first_draw_opens_from_the_median() {
    let mut series = Series::new(SeriesKind::Box);
    series.values = vec![
        Coordinate::box_value(0.0, 35.0, 28.0, 18.0, 12.0, 22.0),
        Coordinate::box_value(1.0, 32.0, 26.0, 14.0, 8.0, 20.0),
        Coordinate::box_value(2.0, 38.0, 30.0, 20.0, 15.0, 24.0),
    ];
    let series = [series];
    let (measured, frames) = first_draw(&series, Axis::default(), limits(0.0, 40.0));
    let scale = measured.y_scales[0];
    for primitive in &frames[0].primitives {
        let Some(id) = primitive.id.filter(|id| id.series == 0) else {
            continue;
        };
        let median = scale.to_pixels(series[0].values[id.point].senary_value);
        match &primitive.geometry {
            Geometry::Rectangle { rect, .. } => {
                assert_close(rect.y, median, "the box enters at the median");
                assert_close(rect.height, 0.0, "the box enters closed");
            }
            Geometry::Line { start, end } => {
                assert_close(start.y, median, "a whisker enters at the median");
                assert_close(end.y, median, "a whisker enters at the median");
            }
            _ => {}
        }
    }
    let boxes = trajectory(&frames, 0, Visual::Rectangle);
    let end = visuals(&measured.scene, 0, Visual::Rectangle);
    assert_linear(&boxes, &end, "box first draw");
}

/// A chart without an `EasingFunction` keeps the native cubic out; with one, the transition
/// progresses by it.
#[test]
fn easing_function_of_a_chart_drives_the_transition() {
    let easing = ferroui_livecharts::ChartEasing::new(EasingFunctions::lineal);
    assert_eq!(easing.ease(0.25), 0.25);
    assert_eq!(easing.clone(), easing);
    assert_ne!(
        easing,
        ferroui_livecharts::ChartEasing::new(EasingFunctions::lineal)
    );
    let series = [columns([10.0, 20.0, 30.0])];
    let measured = measure(&series, Axis::default(), limits(0.0, 40.0));
    let seed = CartesianChartEngine::first_draw(
        &measured.scene,
        &series,
        &measured.x_scales,
        &measured.y_scales,
    );
    let linear = SceneTransition::new(
        Rc::new(seed.clone()),
        Rc::new(measured.scene.clone()),
        0.0,
        1000.0,
    )
    .with_easing(easing.function());
    let native = SceneTransition::new(Rc::new(seed), Rc::new(measured.scene.clone()), 0.0, 1000.0);
    let height = |scene: Scene| visuals(&scene, 0, Visual::Rectangle)[2].height;
    let full = visuals(&measured.scene, 0, Visual::Rectangle)[2].height;
    assert_close(height(linear.sample(250.0)), full * 0.25, "linear quarter");
    assert_close(
        height(native.sample(250.0)),
        full * EasingFunctions::cubic_out(0.25),
        "cubic out quarter",
    );
}
