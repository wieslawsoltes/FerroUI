//! Cartesian measurement adapted from the pinned chart and series implementations.
//! Pure calculation produces a retained FerroUI drawing scene; native controls own scheduling.

use crate::axis::{format_number, Axis, AxisPosition, AxisScale, CARTESIAN_LABELS_PADDING};
use crate::heat_functions::HeatFunctions;
use crate::kernel::Coordinate;
use crate::labelers::ChartPointFormatter;
use crate::measure::{AxisOrientation, Bounds};
use crate::scene::*;
use crate::series::{DataLabelsPosition, Series, SeriesKind, DATA_LABELS_PADDING};
use ferroui_base::{media::Color, Point, Rect, Size};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub x_axis: usize,
    pub y_axis: usize,
    pub x_min: Option<f64>,
    pub x_max: Option<f64>,
    pub y_min: Option<f64>,
    pub y_max: Option<f64>,
    pub fill: Option<Color>,
    pub stroke: Option<Color>,
    pub stroke_width: f64,
}
impl Default for Section {
    fn default() -> Self {
        Self {
            x_axis: 0,
            y_axis: 0,
            x_min: None,
            x_max: None,
            y_min: None,
            y_max: None,
            fill: Some(Color::from_argb(35, 66, 99, 235)),
            stroke: None,
            stroke_width: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CartesianOptions {
    /// Explicit control-local plot rectangle. None computes margins for visible axes.
    pub draw_margin: Option<Rect>,
    pub sections: Vec<Section>,
}
impl Default for CartesianOptions {
    fn default() -> Self {
        Self {
            draw_margin: None,
            sections: Vec::new(),
        }
    }
}

/// The properties of a series of a Cartesian chart that [`Series`] does not carry, in the order of
/// the series ([`CartesianChartEngine::measure_with_series_options`]). It is `non_exhaustive`:
/// start from `CartesianSeriesOptions::default()` and set the fields.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct CartesianSeriesOptions {
    /// `DataLabelsPosition` of the series; `None` is the default of the family (`Middle` for a
    /// heat series, the only family that places its labels by it).
    pub data_labels_position: Option<DataLabelsPosition>,
    /// `GeometrySvg`: the SVG path data drawn in each cell of a heat series, each marker of a line
    /// or stacked area series, each scatter point and each bar, fitted to the visual as the source's
    /// `VariableSVGPathGeometry`; `None` draws the native geometry. Path data the parser rejects
    /// is an error, where the source throws.
    pub geometry_svg: Option<String>,
    /// `YToolTipLabelFormatter`: the text of the value of a point in its tooltip; `None` is the
    /// label of the value axis ([`tool_tip_texts`]).
    pub y_tool_tip_label_formatter: Option<ChartPointFormatter>,
    /// `XToolTipLabelFormatter`: the header of the tooltip of a point; `None` is the label of
    /// the category axis when it has labels or a labeler of its own, else no header.
    pub x_tool_tip_label_formatter: Option<ChartPointFormatter>,
}

/// Calculated axes can also drive crosshairs and zoom/pan without reinterpreting pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct CartesianMeasurement {
    pub scene: Scene,
    pub x_scales: Vec<AxisScale>,
    pub y_scales: Vec<AxisScale>,
    /// Per-series data extrema and source padding/geometry requests, in model order.
    pub series_bounds: Vec<Option<CartesianSeriesBounds>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CartesianSeriesBounds {
    pub x: Bounds,
    pub y: Bounds,
}

pub struct CartesianChartEngine;
impl CartesianChartEngine {
    /// The scene the first draw of a chart starts from, for the visuals the source seeds away
    /// from their place: the bars of a financial or OHLC series collapsed at their open (the
    /// `CoreFinancialSeries` visual starts with its high, close and low at the open and grows to
    /// them, `OhlcSeriesAnimationTests`); everything else of `scene` is in place. `scene` is the
    /// measured scene of `series` with the Y scales of its measurement.
    pub fn first_draw_seed(scene: &Scene, series: &[Series], y_scales: &[AxisScale]) -> Scene {
        let mut seed = scene.clone();
        for primitive in &mut seed.primitives {
            let Some(id) = primitive.id else {
                continue;
            };
            let Some(s) = series.get(id.series) else {
                continue;
            };
            if !matches!(s.kind, SeriesKind::Financial | SeriesKind::Ohlc) {
                continue;
            }
            let (Some(c), Some(scale)) = (s.values.get(id.point), y_scales.get(s.y_axis)) else {
                continue;
            };
            let open = scale.to_pixels(c.tertiary_value);
            if !open.is_finite() {
                continue;
            }
            match &mut primitive.geometry {
                Geometry::Line { start, end } => {
                    start.y = open;
                    end.y = open;
                }
                Geometry::Rectangle { rect, .. } => {
                    rect.y = open;
                    rect.height = 0.0;
                }
                _ => {}
            }
        }
        seed
    }
    /// The scene the first draw of a Cartesian chart starts from, as the source's visuals enter
    /// (the first-draw cases of the `*SeriesAnimationTests` and their `AnimationBaselines`): a
    /// column grows from the pivot and a row from the pivot of its X axis; a range column or
    /// row opens from the middle of its range; the lines, areas and markers of a line, step
    /// line or area series rise from the pivot, the markers from a zero size; a scatter marker
    /// grows from a zero size at its centre; the high and the low of a range line open from
    /// their middle; a box opens from its median; a financial or OHLC bar from its open (as
    /// [`Self::first_draw_seed`]). Stacked layers all start at the pivot, as in the source.
    /// Everything else (axes, labels, sections, heat cells) is in place. `scene` is the
    /// measured scene of `series` with the scales of its measurement.
    pub fn first_draw(
        scene: &Scene,
        series: &[Series],
        x_scales: &[AxisScale],
        y_scales: &[AxisScale],
    ) -> Scene {
        let mut seed = Self::first_draw_seed(scene, series, y_scales);
        // The two paths of a range line (the high, then the low) close on their middle.
        let mut range_paths: Vec<(usize, Vec<usize>)> = Vec::new();
        for (index, primitive) in seed.primitives.iter_mut().enumerate() {
            let Some(id) = primitive.id else {
                continue;
            };
            let Some(s) = series.get(id.series) else {
                continue;
            };
            let (Some(&x), Some(&y)) = (x_scales.get(s.x_axis), y_scales.get(s.y_axis)) else {
                continue;
            };
            let coordinate = s.values.get(id.point).copied();
            match (s.kind, &mut primitive.geometry) {
                (SeriesKind::Column | SeriesKind::StackedColumn, Geometry::Rectangle { rect, .. }) => {
                    let pivot = baseline(y, s.pivot);
                    if pivot.is_finite() {
                        *rect = Rect::new(rect.x, pivot, rect.width, 0.0);
                    }
                }
                (SeriesKind::Row | SeriesKind::StackedRow, Geometry::Rectangle { rect, .. }) => {
                    let pivot = baseline(x, s.pivot);
                    if pivot.is_finite() {
                        *rect = Rect::new(pivot, rect.y, 0.0, rect.height);
                    }
                }
                (SeriesKind::RangeColumn, Geometry::Rectangle { rect, .. }) => {
                    *rect = Rect::new(rect.x, rect.y + rect.height * 0.5, rect.width, 0.0);
                }
                (SeriesKind::RangeRow, Geometry::Rectangle { rect, .. }) => {
                    *rect = Rect::new(rect.x + rect.width * 0.5, rect.y, 0.0, rect.height);
                }
                (
                    SeriesKind::Line
                    | SeriesKind::StepLine
                    | SeriesKind::Area
                    | SeriesKind::StackedArea
                    | SeriesKind::StackedStepArea,
                    geometry,
                ) => {
                    let pivot = baseline(y, s.pivot);
                    if !pivot.is_finite() {
                        continue;
                    }
                    match geometry {
                        Geometry::Path(commands) => {
                            for command in commands.iter_mut() {
                                for point in path_points(command) {
                                    point.y = pivot;
                                }
                            }
                        }
                        Geometry::Ellipse(rect) => {
                            *rect = Rect::new(rect.x + rect.width * 0.5, pivot, 0.0, 0.0);
                        }
                        _ => {}
                    }
                }
                (SeriesKind::Scatter, Geometry::Ellipse(rect)) => {
                    *rect = Rect::new(
                        rect.x + rect.width * 0.5,
                        rect.y + rect.height * 0.5,
                        0.0,
                        0.0,
                    );
                }
                (SeriesKind::RangeLine, Geometry::Ellipse(rect)) => {
                    if let Some(c) = coordinate {
                        let middle = (y.to_pixels(c.primary_value) + baseline(y, c.tertiary_value)) * 0.5;
                        if middle.is_finite() {
                            *rect = Rect::new(rect.x + rect.width * 0.5, middle, 0.0, 0.0);
                        }
                    }
                }
                (SeriesKind::RangeLine, Geometry::Path(_)) => {
                    match range_paths.iter_mut().find(|(series, _)| *series == id.series) {
                        Some((_, paths)) => paths.push(index),
                        None => range_paths.push((id.series, vec![index])),
                    }
                }
                (SeriesKind::Box, geometry) => {
                    let Some(median) = coordinate.map(|c| y.to_pixels(c.senary_value)) else {
                        continue;
                    };
                    if !median.is_finite() {
                        continue;
                    }
                    match geometry {
                        Geometry::Rectangle { rect, .. } => {
                            *rect = Rect::new(rect.x, median, rect.width, 0.0);
                        }
                        Geometry::Line { start, end } => {
                            start.y = median;
                            end.y = median;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        for (_, paths) in range_paths {
            // Each run of a range line draws its high and then its low path.
            for pair in paths.chunks(2) {
                let &[high, low] = pair else {
                    continue;
                };
                let (Geometry::Path(a), Geometry::Path(b)) =
                    (&seed.primitives[high].geometry, &seed.primitives[low].geometry)
                else {
                    continue;
                };
                if a.len() != b.len() {
                    continue;
                }
                let middle: Vec<PathCommand> = a
                    .iter()
                    .zip(b)
                    .map(|(a, b)| middle_command(a, b).unwrap_or_else(|| a.clone()))
                    .collect();
                seed.primitives[high].geometry = Geometry::Path(middle.clone());
                seed.primitives[low].geometry = Geometry::Path(middle);
            }
        }
        seed
    }
    pub fn measure(
        size: Size,
        series: &[Series],
        x_axes: &[Axis],
        y_axes: &[Axis],
        options: &CartesianOptions,
    ) -> Result<Scene, ChartError> {
        Self::measure_with_axes(size, series, x_axes, y_axes, options).map(|m| m.scene)
    }
    pub fn measure_with_axes(
        size: Size,
        series: &[Series],
        x_axes: &[Axis],
        y_axes: &[Axis],
        options: &CartesianOptions,
    ) -> Result<CartesianMeasurement, ChartError> {
        Self::measure_with_axes_and_labels(size, series, x_axes, y_axes, options, |text, size| {
            Size::new(text.chars().count() as f64 * size * 0.6, size * 1.2)
        })
    }
    pub fn measure_with_axes_and_labels(
        size: Size,
        series: &[Series],
        x_axes: &[Axis],
        y_axes: &[Axis],
        options: &CartesianOptions,
        measure_text: impl FnMut(&str, f64) -> Size,
    ) -> Result<CartesianMeasurement, ChartError> {
        Self::measure_with_series_options(
            size,
            series,
            x_axes,
            y_axes,
            options,
            measure_text,
            &[],
        )
    }
    /// [`Self::measure_with_axes_and_labels`] with the options of the series, in their order; a
    /// series without an entry takes the defaults.
    pub fn measure_with_series_options(
        size: Size,
        series: &[Series],
        x_axes: &[Axis],
        y_axes: &[Axis],
        options: &CartesianOptions,
        mut measure_text: impl FnMut(&str, f64) -> Size,
        series_options: &[CartesianSeriesOptions],
    ) -> Result<CartesianMeasurement, ChartError> {
        validate_size(size)?;
        let defaults = [Axis::default()];
        let x_axes = if x_axes.is_empty() {
            &defaults[..]
        } else {
            x_axes
        };
        let y_axes = if y_axes.is_empty() {
            &defaults[..]
        } else {
            y_axes
        };
        let plot = plot_bounds(size, x_axes, y_axes, options.draw_margin)?;
        let mut scene = Scene::new(size, plot);
        // Kernel.Extensions.GetFindingStrategy chooses one policy for all visible
        // series: category X, category Y, or two-dimensional comparison.
        let mut all_x = true;
        let mut all_y = true;
        for s in series.iter().filter(|s| s.visible) {
            all_x &= !s.kind.is_row() && !matches!(s.kind, SeriesKind::Scatter | SeriesKind::Heat);
            all_y &= s.kind.is_row();
        }
        scene.automatic_finding_strategy = if all_x {
            FindingStrategy::CompareOnlyXTakeClosest
        } else if all_y {
            FindingStrategy::CompareOnlyYTakeClosest
        } else {
            FindingStrategy::CompareAllTakeClosest
        };
        let mut x_bounds = vec![(f64::INFINITY, f64::NEG_INFINITY); x_axes.len()];
        let mut y_bounds = vec![(f64::INFINITY, f64::NEG_INFINITY); y_axes.len()];
        let mut totals: BTreeMap<StackKey, (f64, f64)> = BTreeMap::new();
        for (si, s) in series.iter().enumerate().filter(|(_, s)| s.visible) {
            validate_series(s, x_axes.len(), y_axes.len())?;
            scene.legend.push(LegendItem {
                series: si,
                name: if s.name.is_empty() {
                    format!("Series {}", si + 1)
                } else {
                    s.name.clone()
                },
                color: s.color(si),
            });
            if s.kind.is_stacked() && s.stack_100_percent {
                for c in s.values.iter().filter(|c| valid_point(s, c)) {
                    let t = totals.entry(stack_key(s, c)).or_default();
                    if c.primary_value >= 0.0 {
                        t.0 += c.primary_value;
                    } else {
                        t.1 -= c.primary_value;
                    }
                }
            }
        }
        let mut stacks: BTreeMap<StackKey, (f64, f64)> = BTreeMap::new();
        let mut measured: Vec<Vec<Option<MeasuredPoint>>> = Vec::with_capacity(series.len());
        let mut series_bounds = Vec::with_capacity(series.len());
        for s in series {
            let mut points = Vec::with_capacity(s.values.len());
            if !s.visible {
                measured.push(points);
                series_bounds.push(None);
                continue;
            }
            let mut own_x = (f64::INFINITY, f64::NEG_INFINITY);
            let mut own_y = (f64::INFINITY, f64::NEG_INFINITY);
            let category_half = if s.kind.is_bar() {
                if s.kind.is_row() {
                    y_axes[s.y_axis].unit_width
                } else {
                    x_axes[s.x_axis].unit_width
                }
                .abs()
                    * 0.5
            } else {
                0.0
            };
            for (index, c) in s.values.iter().copied().enumerate() {
                if !valid_point(s, &c) {
                    points.push(None);
                    continue;
                }
                let mut top = c.primary_value;
                let mut bottom = match s.kind {
                    SeriesKind::RangeColumn | SeriesKind::RangeRow | SeriesKind::RangeLine => {
                        c.tertiary_value
                    }
                    SeriesKind::Financial | SeriesKind::Ohlc | SeriesKind::Box => c.quinary_value,
                    _ => s.pivot,
                };
                if s.kind.is_stacked() {
                    let key = stack_key(s, &c);
                    if s.stack_100_percent {
                        let total = totals.get(&key).copied().unwrap_or_default();
                        let denominator = if top >= 0.0 { total.0 } else { total.1 };
                        top = if denominator == 0.0 {
                            0.0
                        } else {
                            top / denominator * 100.0
                        };
                    }
                    let stack = stacks.entry(key).or_insert((s.pivot, s.pivot));
                    let offset = if top >= 0.0 {
                        &mut stack.0
                    } else {
                        &mut stack.1
                    };
                    bottom = *offset;
                    *offset += top;
                    top = *offset;
                }
                let (mut xmin, mut xmax, mut ymin, mut ymax) = if s.kind.is_row() {
                    (
                        top,
                        top,
                        c.secondary_value - category_half,
                        c.secondary_value + category_half,
                    )
                } else {
                    (
                        c.secondary_value - category_half,
                        c.secondary_value + category_half,
                        top,
                        top,
                    )
                };
                // The bounds of a bar include its base (the pivot, a range's low end or the
                // stack below); a line series bounds its points only, as the source's
                // DataFactory.GetCartesianBounds: its area reaches the pivot under the clip.
                if s.kind.is_bar() || s.kind == SeriesKind::RangeLine {
                    if s.kind.is_row() {
                        xmin = xmin.min(bottom);
                        xmax = xmax.max(bottom);
                    } else {
                        ymin = ymin.min(bottom);
                        ymax = ymax.max(bottom);
                    }
                }
                // DataFactory.GetCartesianBounds: the errors widen the bounds whether they are
                // drawn or not, the Y errors (top and bottom) the value and the X errors (left
                // and right) the category, on the axes a row series swaps.
                if !c.point_error.is_empty {
                    let e = c.point_error;
                    let (value_min, value_max) = (top - e.yj.abs(), top + e.yi.abs());
                    let (category_min, category_max) = (
                        c.secondary_value - e.xi.abs(),
                        c.secondary_value + e.xj.abs(),
                    );
                    if s.kind.is_row() {
                        xmin = xmin.min(value_min);
                        xmax = xmax.max(value_max);
                        ymin = ymin.min(category_min);
                        ymax = ymax.max(category_max);
                    } else {
                        xmin = xmin.min(category_min);
                        xmax = xmax.max(category_max);
                        ymin = ymin.min(value_min);
                        ymax = ymax.max(value_max);
                    }
                }
                for value in [
                    xmin,
                    xmax,
                    if s.kind.is_row() {
                        top
                    } else {
                        c.secondary_value
                    },
                ] {
                    include_axis(&mut x_bounds[s.x_axis], value, &x_axes[s.x_axis]);
                    include_axis(&mut own_x, value, &x_axes[s.x_axis]);
                }
                for value in [
                    ymin,
                    ymax,
                    if s.kind.is_row() {
                        c.secondary_value
                    } else {
                        top
                    },
                ] {
                    include_axis(&mut y_bounds[s.y_axis], value, &y_axes[s.y_axis]);
                    include_axis(&mut own_y, value, &y_axes[s.y_axis]);
                }
                points.push(Some(MeasuredPoint {
                    index,
                    coordinate: c,
                    bottom,
                    top,
                }));
            }
            series_bounds.push(if own_x.0.is_finite() && own_y.0.is_finite() {
                Some(CartesianSeriesBounds {
                    x: data_bounds(own_x),
                    y: data_bounds(own_y),
                })
            } else {
                None
            });
            measured.push(points);
        }
        // Heat cells represent a data interval, not a pixel sized glyph. Infer irregular
        // date/number spacing rather than assuming the default axis unit of one.
        for (si, s) in series
            .iter()
            .enumerate()
            .filter(|(_, s)| s.visible && s.kind == SeriesKind::Heat)
        {
            let dx = minimum_delta(
                s.values
                    .iter()
                    .filter(|c| valid_point(s, c))
                    .map(|c| c.secondary_value),
            )
            .unwrap_or(x_axes[s.x_axis].unit_width.abs());
            let dy = minimum_delta(
                s.values
                    .iter()
                    .filter(|c| valid_point(s, c))
                    .map(|c| c.primary_value),
            )
            .unwrap_or(y_axes[s.y_axis].unit_width.abs());
            // Expand this series' cells, not the aggregate bounds. Otherwise two
            // heat series on the same axes add the padding twice, and a distant
            // line series is padded by unrelated heat-cell dimensions.
            for c in s.values.iter().filter(|c| valid_point(s, c)) {
                for value in [c.secondary_value - dx * 0.5, c.secondary_value + dx * 0.5] {
                    include_axis(&mut x_bounds[s.x_axis], value, &x_axes[s.x_axis]);
                    if value.is_finite()
                        && (x_axes[s.x_axis].logarithmic_base.is_none() || value > 0.0)
                    {
                        if let Some(bounds) = &mut series_bounds[si] {
                            bounds.x.append_value(value);
                        }
                    }
                }
                for value in [c.primary_value - dy * 0.5, c.primary_value + dy * 0.5] {
                    include_axis(&mut y_bounds[s.y_axis], value, &y_axes[s.y_axis]);
                    if value.is_finite()
                        && (y_axes[s.y_axis].logarithmic_base.is_none() || value > 0.0)
                    {
                        if let Some(bounds) = &mut series_bounds[si] {
                            bounds.y.append_value(value);
                        }
                    }
                }
            }
        }
        // CartesianChartEngine.Measure: an axis without data spans ten unit widths from zero,
        // and an axis of zero width (a single value) is widened before its labels, ticks and
        // padding are measured.
        for (bounds, axis) in x_bounds.iter_mut().zip(x_axes) {
            *bounds = normalized_bounds(axis, *bounds);
        }
        for (bounds, axis) in y_bounds.iter_mut().zip(y_axes) {
            *bounds = normalized_bounds(axis, *bounds);
        }
        let x_label_sizes = x_axes
            .iter()
            .zip(&x_bounds)
            .map(|(axis, bounds)| maximum_label_size(axis, *bounds, &mut measure_text))
            .collect::<Vec<_>>();
        let y_label_sizes = y_axes
            .iter()
            .zip(&y_bounds)
            .map(|(axis, bounds)| maximum_label_size(axis, *bounds, &mut measure_text))
            .collect::<Vec<_>>();
        let mut x_requests = vec![Bounds::default(); x_axes.len()];
        let mut y_requests = vec![Bounds::default(); y_axes.len()];
        for (si, s) in series.iter().enumerate().filter(|(_, s)| s.visible) {
            let Some(bounds) = &mut series_bounds[si] else {
                continue;
            };
            let geometry_size = if matches!(
                s.kind,
                SeriesKind::Line
                    | SeriesKind::StepLine
                    | SeriesKind::Area
                    | SeriesKind::StackedArea
                    | SeriesKind::StackedStepArea
                    | SeriesKind::RangeLine
            ) {
                (s.geometry_size.max(0.0)
                    + if s.geometry_size > 0.0 {
                        s.stroke_width.max(0.0)
                    } else {
                        0.0
                    })
                    * 0.5
            } else {
                0.0
            };
            set_padding_request(
                &mut bounds.x,
                &x_axes[s.x_axis],
                size,
                AxisOrientation::X,
                x_label_sizes[s.x_axis],
                s.data_padding.x,
                geometry_size,
            );
            set_padding_request(
                &mut bounds.y,
                &y_axes[s.y_axis],
                size,
                AxisOrientation::Y,
                y_label_sizes[s.y_axis],
                s.data_padding.y,
                geometry_size,
            );
            bounds.x.min_delta = minimum_delta(measured[si].iter().flatten().map(|p| {
                if s.kind.is_row() {
                    p.top
                } else {
                    p.coordinate.secondary_value
                }
            }))
            .unwrap_or(f64::MAX);
            bounds.y.min_delta = minimum_delta(measured[si].iter().flatten().map(|p| {
                if s.kind.is_row() {
                    p.coordinate.secondary_value
                } else {
                    p.top
                }
            }))
            .unwrap_or(f64::MAX);
            x_requests[s.x_axis].append_bounds(&bounds.x);
            y_requests[s.y_axis].append_bounds(&bounds.y);
        }
        let all_columns = series
            .iter()
            .filter(|s| s.visible)
            .all(|s| matches!(s.kind, SeriesKind::Column | SeriesKind::StackedColumn));
        let x_scales = x_axes
            .iter()
            .zip(x_bounds.iter())
            .zip(&x_requests)
            .map(|((a, &(min, max)), request)| {
                padded_scale(a, min, max, plot.x, plot.x + plot.width, request, false)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let y_scales = y_axes
            .iter()
            .zip(y_bounds.iter())
            .zip(&y_requests)
            .map(|((a, &(min, max)), request)| {
                padded_scale(
                    a,
                    min,
                    max,
                    plot.y + plot.height,
                    plot.y,
                    request,
                    all_columns,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        draw_sections(&mut scene, &options.sections, &x_scales, &y_scales)?;
        draw_axes(
            &mut scene,
            x_axes,
            y_axes,
            &x_scales,
            &y_scales,
            &x_label_sizes,
            &y_label_sizes,
        );
        for (si, s) in series.iter().enumerate().filter(|(_, s)| s.visible) {
            let xs = x_scales[s.x_axis];
            let ys = y_scales[s.y_axis];
            let points = &measured[si];
            match s.kind {
                SeriesKind::Line
                | SeriesKind::StepLine
                | SeriesKind::Area
                | SeriesKind::StackedArea
                | SeriesKind::StackedStepArea
                | SeriesKind::RangeLine => draw_line_series(
                    &mut scene,
                    si,
                    s,
                    points,
                    xs,
                    ys,
                    x_axes[s.x_axis].unit_width,
                ),
                SeriesKind::Column
                | SeriesKind::Row
                | SeriesKind::StackedColumn
                | SeriesKind::StackedRow
                | SeriesKind::RangeColumn
                | SeriesKind::RangeRow => {
                    draw_bars(&mut scene, si, s, series, points, xs, ys, x_axes, y_axes)
                }
                SeriesKind::Scatter => draw_scatter(&mut scene, si, s, points, xs, ys),
                SeriesKind::Heat => draw_heat(
                    &mut scene,
                    HeatDraw {
                        index: si,
                        series: s,
                        points,
                        label_position: series_options
                            .get(si)
                            .and_then(|o| o.data_labels_position)
                            .unwrap_or(DataLabelsPosition::Middle),
                        geometry_svg: series_options
                            .get(si)
                            .and_then(|o| o.geometry_svg.as_deref()),
                    },
                    xs,
                    ys,
                    x_axes,
                    y_axes,
                    &mut measure_text,
                )?,
                SeriesKind::Financial => draw_financial(&mut scene, si, s, points, xs, ys, x_axes),
                SeriesKind::Ohlc => draw_ohlc(&mut scene, si, s, points, xs, ys, x_axes),
                SeriesKind::Box => draw_box(&mut scene, si, s, series, points, xs, ys, x_axes),
                SeriesKind::Pie
                | SeriesKind::PolarLine
                | SeriesKind::Sankey
                | SeriesKind::Treemap
                | SeriesKind::HeatLand => {
                    return Err(ChartError::InvalidData(
                        "a pie, polar, Sankey, treemap or heat land series requires its matching \
                         chart engine"
                            .into(),
                    ));
                }
            }
        }
        draw_svg_geometries(&mut scene, series, series_options)?;
        // The tooltip text of each point (`GetPrimaryToolTipText`, `GetSecondaryToolTipText`).
        for hit in &mut scene.hits {
            let Some(s) = series.get(hit.id.series) else {
                continue;
            };
            let (Some(c), Some(x), Some(y)) = (
                s.values.get(hit.id.point),
                x_axes.get(s.x_axis),
                y_axes.get(s.y_axis),
            ) else {
                continue;
            };
            let (header, value) = tool_tip_texts(s, c, x, y, series_options.get(hit.id.series));
            // The native tooltip writes a point on one line: the name of the series, the header
            // and the value, each left out when empty.
            hit.label = [s.name.as_str(), header.as_str(), value.as_str()]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(": ");
            hit.label_parts = crate::scene::TooltipLabelParts::of(&s.name, &header);
        }
        Ok(CartesianMeasurement {
            scene,
            x_scales,
            y_scales,
            series_bounds,
        })
    }
}

/// The data bounds of an axis as `CartesianChartEngine.Measure` settles them before measuring
/// labels and padding: no data spans `[0, 10 * UnitWidth]`; a visible axis of zero width grows
/// by half a unit width on each side, an invisible one by 30% of its value (the source's
/// `Min * 0.3`, taken as a magnitude so that a negative value does not invert the range).
/// Logarithmic axes keep their bounds; their scale supplies positive defaults.
fn normalized_bounds(axis: &Axis, (min, max): (f64, f64)) -> (f64, f64) {
    if axis.logarithmic_base.is_some() {
        return (min, max);
    }
    if !min.is_finite() || !max.is_finite() || min > max {
        return (0.0, 10.0 * axis.unit_width.abs());
    }
    if min == max {
        let c = if axis.visible {
            axis.unit_width.abs() * 0.5
        } else {
            (min * 0.3).abs()
        };
        if c.is_finite() && c > 0.0 {
            return (min - c, max + c);
        }
    }
    (min, max)
}
fn data_bounds((min, max): (f64, f64)) -> Bounds {
    Bounds {
        min,
        max,
        is_empty: false,
        ..Bounds::default()
    }
}
fn maximum_label_size(
    axis: &Axis,
    bounds: (f64, f64),
    measure: &mut impl FnMut(&str, f64) -> Size,
) -> Size {
    let min = axis
        .min_limit
        .unwrap_or(if bounds.0.is_finite() { bounds.0 } else { 0.0 });
    let max = axis
        .max_limit
        .unwrap_or(if bounds.1.is_finite() { bounds.1 } else { 10.0 });
    let mut maximum = Size::new(0.0, 0.0);
    let padding = axis.labels_padding_or(CARTESIAN_LABELS_PADDING);
    // Source CoreAxis.GetPossibleMaxLabelSize samples 25 intervals before ticks.
    for i in 0..=25 {
        let fraction = i as f64 / 25.0;
        let value = min * (1.0 - fraction) + max * fraction;
        let measured = measure(&axis.label(value), axis.text_size);
        if measured.width.is_finite() && measured.height.is_finite() {
            maximum.width = maximum.width.max(measured.width + padding * 2.0);
            maximum.height = maximum.height.max(measured.height + padding * 2.0);
        }
    }
    maximum
}
/// `CartesianSeries.GetBounds`: the padding a series requests is its `DataPadding` in steps of
/// the tick of its own data bounds in the control size (a zero-width range takes 15% of its
/// value, as `Extensions.GetTick`).
fn set_padding_request(
    bounds: &mut Bounds,
    axis: &Axis,
    size: Size,
    orientation: AxisOrientation,
    labels: Size,
    padding: f64,
    geometry: f64,
) {
    let request = axis
        .tick(size, orientation, labels, bounds.min, bounds.max)
        .value
        * padding;
    bounds.padding_min = if request.is_finite() {
        request.max(0.0)
    } else {
        0.0
    };
    bounds.padding_max = bounds.padding_min;
    bounds.requested_geometry_size = geometry;
}
fn padded_scale(
    axis: &Axis,
    raw_min: f64,
    raw_max: f64,
    start: f64,
    end: f64,
    request: &Bounds,
    columns: bool,
) -> Result<AxisScale, ChartError> {
    let mut plain = axis.clone();
    plain.padding = 0.0;
    let initial = AxisScale::new(&plain, raw_min, raw_max, start, end)?;
    if axis.logarithmic_base.is_some() {
        return Ok(initial);
    }
    let (mut min, mut max) = (initial.min, initial.max);
    let percent = ((max - min) * axis.padding.max(0.0)).max(0.0);
    let percent = if percent.is_finite() { percent } else { 0.0 };
    let geometry_padding = |scale: AxisScale| {
        if start == end {
            return 0.0;
        }
        let value = (scale.to_chart_values(start + request.requested_geometry_size)
            - scale.to_chart_values(start))
        .abs();
        if value.is_finite() {
            value
        } else {
            0.0
        }
    };
    if axis.min_limit.is_none() {
        let amount = geometry_padding(initial)
            .max(request.padding_min)
            .max(percent);
        if (min - amount).is_finite() {
            min -= amount;
        }
        if columns && raw_min >= 0.0 {
            min = min.max(0.0);
        }
    }
    if axis.max_limit.is_none() {
        // The source re-creates its scaler after applying the lower padding.
        let after_min = AxisScale::new(&plain, min, max, start, end)?;
        let amount = geometry_padding(after_min)
            .max(request.padding_max)
            .max(percent);
        if (max + amount).is_finite() {
            max += amount;
        }
        if columns && raw_max <= 0.0 {
            max = max.min(0.0);
        }
    }
    AxisScale::new(&plain, min, max, start, end)
}

#[derive(Clone, Copy)]
struct MeasuredPoint {
    index: usize,
    coordinate: Coordinate,
    bottom: f64,
    top: f64,
}
type StackKey = (usize, usize, u8, u32, u64);
fn stack_key(s: &Series, c: &Coordinate) -> StackKey {
    (
        s.x_axis,
        s.y_axis,
        if s.kind.is_row() {
            1
        } else if s.kind.is_bar() {
            2
        } else {
            3
        },
        s.stack_group,
        if c.secondary_value == 0.0 {
            0
        } else {
            c.secondary_value.to_bits()
        },
    )
}
fn include_axis(bounds: &mut (f64, f64), value: f64, axis: &Axis) {
    if value.is_finite() && (axis.logarithmic_base.is_none() || value > 0.0) {
        bounds.0 = bounds.0.min(value);
        bounds.1 = bounds.1.max(value);
    }
}
/// The points of a path command, to move them.
fn path_points(command: &mut PathCommand) -> Vec<&mut Point> {
    match command {
        PathCommand::MoveTo(point) | PathCommand::LineTo(point) => vec![point],
        PathCommand::CubicTo {
            control1,
            control2,
            end,
        } => vec![control1, control2, end],
        PathCommand::Close => Vec::new(),
    }
}
/// The command half way between two commands of the same kind.
fn middle_command(a: &PathCommand, b: &PathCommand) -> Option<PathCommand> {
    let mid = |a: Point, b: Point| Point::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
    Some(match (a, b) {
        (PathCommand::MoveTo(a), PathCommand::MoveTo(b)) => PathCommand::MoveTo(mid(*a, *b)),
        (PathCommand::LineTo(a), PathCommand::LineTo(b)) => PathCommand::LineTo(mid(*a, *b)),
        (
            PathCommand::CubicTo {
                control1: a1,
                control2: a2,
                end: a3,
            },
            PathCommand::CubicTo {
                control1: b1,
                control2: b2,
                end: b3,
            },
        ) => PathCommand::CubicTo {
            control1: mid(*a1, *b1),
            control2: mid(*a2, *b2),
            end: mid(*a3, *b3),
        },
        (PathCommand::Close, PathCommand::Close) => PathCommand::Close,
        _ => return None,
    })
}
fn baseline(scale: AxisScale, value: f64) -> f64 {
    scale.to_pixels(if scale.logarithmic_base.is_some() && value <= 0.0 {
        scale.min
    } else {
        value
    })
}
fn valid_point(s: &Series, c: &Coordinate) -> bool {
    if c.is_empty || !c.primary_value.is_finite() || !c.secondary_value.is_finite() {
        return false;
    }
    match s.kind {
        SeriesKind::RangeColumn
        | SeriesKind::RangeRow
        | SeriesKind::RangeLine
        | SeriesKind::Scatter
        | SeriesKind::Heat => c.tertiary_value.is_finite(),
        SeriesKind::Financial | SeriesKind::Ohlc => {
            c.tertiary_value.is_finite()
                && c.quaternary_value.is_finite()
                && c.quinary_value.is_finite()
        }
        SeriesKind::Box => {
            c.tertiary_value.is_finite()
                && c.quaternary_value.is_finite()
                && c.quinary_value.is_finite()
                && c.senary_value.is_finite()
        }
        _ => true,
    }
}
fn validate_series(s: &Series, x: usize, y: usize) -> Result<(), ChartError> {
    if s.x_axis >= x || s.y_axis >= y {
        return Err(ChartError::InvalidAxis(
            "series refers to a missing axis".into(),
        ));
    }
    if [
        s.pivot,
        s.geometry_size,
        s.min_geometry_size,
        s.line_smoothness,
        s.stroke_width,
        s.opacity,
        s.padding,
        s.corner_radius,
        s.max_bar_width,
        s.data_labels_size,
        s.data_padding.x,
        s.data_padding.y,
        s.point_padding.left,
        s.point_padding.top,
        s.point_padding.right,
        s.point_padding.bottom,
    ]
    .iter()
    .any(|v| !v.is_finite())
        || s.dashes.iter().any(|d| !d.is_finite() || *d < 0.0)
        || s.color_stops.iter().flatten().any(|v| !v.is_finite())
        || [s.min_value, s.max_value].iter().flatten().any(|v| !v.is_finite())
        || s.data_padding.x < 0.0
        || s.data_padding.y < 0.0
    {
        return Err(ChartError::InvalidData(
            "series dimensions and paint values must be finite".into(),
        ));
    }
    Ok(())
}
fn plot_bounds(
    size: Size,
    x: &[Axis],
    y: &[Axis],
    explicit: Option<Rect>,
) -> Result<Rect, ChartError> {
    if let Some(r) = explicit {
        if [r.x, r.y, r.width, r.height].iter().any(|v| !v.is_finite())
            || r.width < 0.0
            || r.height < 0.0
        {
            return Err(ChartError::InvalidData(
                "draw margin must be finite with nonnegative size".into(),
            ));
        }
        return Ok(r);
    }
    let left = y
        .iter()
        .filter(|a| a.visible && a.position == AxisPosition::Start)
        .count() as f64
        * 58.0
        + 8.0;
    let right = y
        .iter()
        .filter(|a| a.visible && a.position == AxisPosition::End)
        .count() as f64
        * 58.0
        + 12.0;
    let top = x
        .iter()
        .filter(|a| a.visible && a.position == AxisPosition::End)
        .count() as f64
        * 40.0
        + 12.0;
    let bottom = x
        .iter()
        .filter(|a| a.visible && a.position == AxisPosition::Start)
        .count() as f64
        * 40.0
        + 8.0;
    let sx = (size.width / (left + right).max(1.0)).min(1.0);
    let sy = (size.height / (top + bottom).max(1.0)).min(1.0);
    Ok(Rect::new(
        left * sx,
        top * sy,
        (size.width - (left + right) * sx).max(0.0),
        (size.height - (top + bottom) * sy).max(0.0),
    ))
}
fn draw_axes(
    scene: &mut Scene,
    x: &[Axis],
    y: &[Axis],
    xs: &[AxisScale],
    ys: &[AxisScale],
    x_label_sizes: &[Size],
    y_label_sizes: &[Size],
) {
    let r = scene.plot_bounds;
    // CoreAxis.BeginMeasure takes the separator step from the draw margin, not the control.
    let plot_size = Size::new(r.width, r.height);
    let mut x_offsets = [0.0, 0.0];
    let mut y_offsets = [0.0, 0.0];
    for ((axis, scale), labels) in x
        .iter()
        .zip(xs)
        .zip(x_label_sizes)
        .filter(|((a, _), _)| a.visible)
    {
        let side = usize::from(axis.position == AxisPosition::End);
        let baseline = if side == 0 {
            r.y + r.height + x_offsets[side]
        } else {
            r.y - x_offsets[side]
        };
        for value in scale.ticks_with_metrics(axis, plot_size, AxisOrientation::X, *labels) {
            let px = scale.to_pixels(value);
            if !px.is_finite() {
                continue;
            }
            if axis.show_separator_lines {
                scene.primitives.push(
                    Primitive::new(
                        Geometry::Line {
                            start: Point::new(px, r.y),
                            end: Point::new(px, r.y + r.height),
                        },
                        PaintStyle::stroke(axis.separators_color, 1.0),
                    )
                    .clipped(r),
                );
            }
            scene.primitives.push(Primitive::new(
                Geometry::Text {
                    origin: Point::new(
                        px,
                        if side == 0 {
                            baseline + 6.0
                        } else {
                            baseline - axis.text_size - 6.0
                        },
                    ),
                    text: axis.label(value),
                    size: axis.text_size,
                    rotation: axis.labels_rotation,
                    anchor: TextAnchor::Center,
                },
                PaintStyle::fill(axis.labels_color),
            ));
        }
        if !axis.name.is_empty() {
            scene.primitives.push(Primitive::new(
                Geometry::Text {
                    origin: Point::new(
                        r.x + r.width * 0.5,
                        if side == 0 {
                            baseline + 23.0
                        } else {
                            baseline - 30.0
                        },
                    ),
                    text: axis.name.clone(),
                    size: axis.text_size,
                    rotation: 0.0,
                    anchor: TextAnchor::Center,
                },
                PaintStyle::fill(axis.labels_color),
            ));
        }
        x_offsets[side] += 40.0;
    }
    for ((axis, scale), labels) in y
        .iter()
        .zip(ys)
        .zip(y_label_sizes)
        .filter(|((a, _), _)| a.visible)
    {
        let side = usize::from(axis.position == AxisPosition::End);
        let baseline = if side == 0 {
            r.x - y_offsets[side]
        } else {
            r.x + r.width + y_offsets[side]
        };
        for value in scale.ticks_with_metrics(axis, plot_size, AxisOrientation::Y, *labels) {
            let py = scale.to_pixels(value);
            if !py.is_finite() {
                continue;
            }
            if axis.show_separator_lines {
                scene.primitives.push(
                    Primitive::new(
                        Geometry::Line {
                            start: Point::new(r.x, py),
                            end: Point::new(r.x + r.width, py),
                        },
                        PaintStyle::stroke(axis.separators_color, 1.0),
                    )
                    .clipped(r),
                );
            }
            scene.primitives.push(Primitive::new(
                Geometry::Text {
                    origin: Point::new(
                        if side == 0 {
                            baseline - 8.0
                        } else {
                            baseline + 8.0
                        },
                        py - axis.text_size * 0.5,
                    ),
                    text: axis.label(value),
                    size: axis.text_size,
                    rotation: axis.labels_rotation,
                    anchor: if side == 0 {
                        TextAnchor::End
                    } else {
                        TextAnchor::Start
                    },
                },
                PaintStyle::fill(axis.labels_color),
            ));
        }
        if !axis.name.is_empty() {
            scene.primitives.push(Primitive::new(
                Geometry::Text {
                    origin: Point::new(
                        if side == 0 {
                            baseline - 55.0
                        } else {
                            baseline + 48.0
                        },
                        r.y + r.height * 0.5,
                    ),
                    text: axis.name.clone(),
                    size: axis.text_size,
                    rotation: -90.0,
                    anchor: TextAnchor::Center,
                },
                PaintStyle::fill(axis.labels_color),
            ));
        }
        y_offsets[side] += 58.0;
    }
}
fn draw_sections(
    scene: &mut Scene,
    sections: &[Section],
    xs: &[AxisScale],
    ys: &[AxisScale],
) -> Result<(), ChartError> {
    let plot = scene.plot_bounds;
    for section in sections {
        let Some(x) = xs.get(section.x_axis) else {
            return Err(ChartError::InvalidAxis(
                "section refers to a missing X axis".into(),
            ));
        };
        let Some(y) = ys.get(section.y_axis) else {
            return Err(ChartError::InvalidAxis(
                "section refers to a missing Y axis".into(),
            ));
        };
        let left = section.x_min.map(|v| x.to_pixels(v)).unwrap_or(plot.x);
        let right = section
            .x_max
            .map(|v| x.to_pixels(v))
            .unwrap_or(plot.x + plot.width);
        let top = section.y_max.map(|v| y.to_pixels(v)).unwrap_or(plot.y);
        let bottom = section
            .y_min
            .map(|v| y.to_pixels(v))
            .unwrap_or(plot.y + plot.height);
        if [left, right, top, bottom, section.stroke_width]
            .iter()
            .any(|v| !v.is_finite())
        {
            return Err(ChartError::InvalidData(
                "section endpoints must be finite and valid for their axes".into(),
            ));
        }
        let style = PaintStyle {
            fill: section.fill,
            stroke: section.stroke,
            stroke_width: section.stroke_width,
            ..PaintStyle::default()
        };
        let geometry = if left == right || top == bottom {
            Geometry::Line {
                start: Point::new(left, top),
                end: Point::new(right, bottom),
            }
        } else {
            Geometry::Rectangle {
                rect: Rect::new(
                    left.min(right),
                    top.min(bottom),
                    (right - left).abs(),
                    (bottom - top).abs(),
                ),
                radius: 0.0,
            }
        };
        scene
            .primitives
            .push(Primitive::new(geometry, style).clipped(plot));
    }
    Ok(())
}
fn finite_point(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}
fn location(p: &MeasuredPoint, x: AxisScale, y: AxisScale) -> Point {
    Point::new(
        x.to_pixels(p.coordinate.secondary_value),
        y.to_pixels(p.top),
    )
}
fn append_hit(
    scene: &mut Scene,
    si: usize,
    s: &Series,
    p: &MeasuredPoint,
    shape: HitShape,
    center: Point,
) {
    let value = if s.kind == SeriesKind::Heat {
        p.coordinate.tertiary_value
    } else {
        p.coordinate.primary_value
    };
    let text = match s.kind {
        SeriesKind::RangeColumn | SeriesKind::RangeRow | SeriesKind::RangeLine => format!(
            "{} – {}",
            format_number(p.coordinate.tertiary_value),
            format_number(p.coordinate.primary_value)
        ),
        SeriesKind::Financial | SeriesKind::Ohlc => format!(
            "O {} H {} L {} C {}",
            format_number(p.coordinate.tertiary_value),
            format_number(p.coordinate.primary_value),
            format_number(p.coordinate.quinary_value),
            format_number(p.coordinate.quaternary_value)
        ),
        SeriesKind::Box => format!(
            "Min {} Q1 {} Median {} Q3 {} Max {}",
            format_number(p.coordinate.quinary_value),
            format_number(p.coordinate.quaternary_value),
            format_number(p.coordinate.senary_value),
            format_number(p.coordinate.tertiary_value),
            format_number(p.coordinate.primary_value)
        ),
        _ => format_number(value),
    };
    scene.hits.push(HitRegion {
        id: PointId {
            series: si,
            point: p.index,
        },
        shape,
        center,
        value,
        label: format!(
            "{}{}{}",
            s.name,
            if s.name.is_empty() { "" } else { ": " },
            text
        ),
        label_parts: crate::scene::TooltipLabelParts::of(&s.name, ""),
    });
    // A heat series places its labels in its cells (`draw_heat`).
    if s.data_labels && s.kind != SeriesKind::Heat {
        scene.primitives.push(
            Primitive::new(
                Geometry::Text {
                    origin: Point::new(center.x + 4.0, center.y - s.data_labels_size - 4.0),
                    text,
                    size: s.data_labels_size,
                    rotation: 0.0,
                    anchor: TextAnchor::Start,
                },
                PaintStyle::fill(s.data_labels_color.unwrap_or_else(|| s.color(si))),
            )
            .clipped(scene.plot_bounds)
            .identified(PointId {
                series: si,
                point: p.index,
            }),
        );
    }
}

/// `GeometrySvg` of the line, area, scatter and bar series (the source's series of
/// `VariableSVGPathGeometry`): the path data is read once and drawn in place of the marker of
/// each point of a line or stacked area series and each scatter point, and of each bar (a rounded bar
/// loses its corners, as the source's path replaces the geometry), fitted to the visual as
/// `Svg.Draw`. A heat series draws its own cells (`draw_heat`); the other families have no SVG
/// geometry in the source. Path data the parser rejects is an error.
fn draw_svg_geometries(
    scene: &mut Scene,
    series: &[Series],
    series_options: &[CartesianSeriesOptions],
) -> Result<(), ChartError> {
    for (si, s) in series.iter().enumerate().filter(|(_, s)| s.visible) {
        // `CoreLineSeries` (and the stacked areas over it), `CoreScatterSeries` and `BarSeries`.
        let markers = matches!(
            s.kind,
            SeriesKind::Line | SeriesKind::Area | SeriesKind::StackedArea | SeriesKind::Scatter
        );
        let bars = matches!(
            s.kind,
            SeriesKind::Column
                | SeriesKind::Row
                | SeriesKind::StackedColumn
                | SeriesKind::StackedRow
                | SeriesKind::RangeColumn
                | SeriesKind::RangeRow
        );
        if !markers && !bars {
            continue;
        }
        let Some(data) = series_options.get(si).and_then(|o| o.geometry_svg.as_deref()) else {
            continue;
        };
        let commands = crate::svg_path::parse(data)?;
        let bounds = crate::svg_path::bounds(&commands);
        for primitive in &mut scene.primitives {
            if primitive.id.map(|id| id.series) != Some(si) {
                continue;
            }
            let rect = match primitive.geometry {
                Geometry::Ellipse(rect) if markers => rect,
                Geometry::Rectangle { rect, .. } if !markers => rect,
                _ => continue,
            };
            primitive.geometry = Geometry::Path(crate::svg_path::fit(&commands, bounds, rect));
        }
    }
    Ok(())
}

/// The header (`GetSecondaryToolTipText`) and the value (`GetPrimaryToolTipText`) of the tooltip
/// of a point of a Cartesian series; an empty header is none (`IgnoreToolTipLabel`).
///
/// The value is the text of `YToolTipLabelFormatter`, else the label of the value axis (the Y
/// axis, the X axis of a row series): `<low> → <high>` for a range series (`CoreRangeColumnSeries`,
/// `CoreRangeRowSeries`, `CoreRangeLineSeries`), the open, high, low and close of a financial
/// point and the five values of a box, each through the axis, and the weight of a heat cell. The
/// header is the text of `XToolTipLabelFormatter`, else the label of the category axis when it has
/// labels or a labeler of its own (`CartesianSeries`), the labels alone for a row series
/// (`CoreRangeRowSeries`); without them there is no header (`IgnoreToolTipLabel`).
///
/// The source writes the value of every series through the Y axis and the header of a row series
/// through the X axis, which labels the length of a bar by the categories; the native text takes
/// the value axis of a row as its range rows do. A financial, box or heat point of the source
/// shows its primary value alone; the native text keeps every value.
pub fn tool_tip_texts(
    s: &Series,
    c: &Coordinate,
    x: &Axis,
    y: &Axis,
    options: Option<&CartesianSeriesOptions>,
) -> (String, String) {
    let (category_axis, value_axis) = if s.kind.is_row() { (y, x) } else { (x, y) };
    let value = |v: f64| value_axis.label(v);
    let primary = match options.and_then(|o| o.y_tool_tip_label_formatter.as_ref()) {
        Some(formatter) => formatter.format(c),
        None => match s.kind {
            SeriesKind::RangeColumn | SeriesKind::RangeRow | SeriesKind::RangeLine => {
                format!("{} → {}", value(c.tertiary_value), value(c.primary_value))
            }
            SeriesKind::Financial | SeriesKind::Ohlc => format!(
                "O {} H {} L {} C {}",
                value(c.tertiary_value),
                value(c.primary_value),
                value(c.quinary_value),
                value(c.quaternary_value)
            ),
            SeriesKind::Box => format!(
                "Min {} Q1 {} Median {} Q3 {} Max {}",
                value(c.quinary_value),
                value(c.quaternary_value),
                value(c.senary_value),
                value(c.tertiary_value),
                value(c.primary_value)
            ),
            SeriesKind::Heat => format_number(c.tertiary_value),
            _ => value(c.primary_value),
        },
    };
    let header = match options.and_then(|o| o.x_tool_tip_label_formatter.as_ref()) {
        Some(formatter) => formatter.format(c),
        None if !category_axis.labels.is_empty()
            || (!s.kind.is_row() && category_axis.labeler.is_some()) =>
        {
            category_axis.label(c.secondary_value)
        }
        None => String::new(),
    };
    (header, primary)
}

pub(crate) fn line_path(points: &[Point], smoothness: f64, step: bool) -> Vec<PathCommand> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut path = Vec::with_capacity(points.len() * if step { 2 } else { 1 });
    path.push(PathCommand::MoveTo(points[0]));
    for i in 1..points.len() {
        let current = points[i - 1];
        let next = points[i];
        if step {
            path.push(PathCommand::LineTo(Point::new(next.x, current.y)));
            path.push(PathCommand::LineTo(next));
        } else if smoothness <= 0.0 {
            path.push(PathCommand::LineTo(next));
        } else {
            let previous = points[i.saturating_sub(2)];
            let after = points[(i + 1).min(points.len() - 1)];
            let curve = crate::kernel::line_spline_math::control_points(
                previous, current, next, after, smoothness,
            );
            path.push(PathCommand::CubicTo {
                control1: curve.control1(),
                control2: curve.control2(),
                end: curve.end(),
            });
        }
    }
    path
}
/// The same path walked from its end to its start: segments in reverse order, each Bezier with
/// its control points swapped. `path` is an open figure from [`line_path`].
fn reversed_path(path: &[PathCommand]) -> Vec<PathCommand> {
    let ends: Vec<Point> = path
        .iter()
        .filter_map(|command| match command {
            PathCommand::MoveTo(point) | PathCommand::LineTo(point) => Some(*point),
            PathCommand::CubicTo { end, .. } => Some(*end),
            PathCommand::Close => None,
        })
        .collect();
    let Some(last) = ends.last() else {
        return Vec::new();
    };
    let mut reversed = Vec::with_capacity(path.len());
    reversed.push(PathCommand::MoveTo(*last));
    for i in (1..ends.len().min(path.len())).rev() {
        let start = ends[i - 1];
        match &path[i] {
            PathCommand::LineTo(_) => reversed.push(PathCommand::LineTo(start)),
            PathCommand::CubicTo {
                control1, control2, ..
            } => reversed.push(PathCommand::CubicTo {
                control1: *control2,
                control2: *control1,
                end: start,
            }),
            _ => {}
        }
    }
    reversed
}
fn draw_line_series(
    scene: &mut Scene,
    si: usize,
    s: &Series,
    points: &[Option<MeasuredPoint>],
    x: AxisScale,
    y: AxisScale,
    unit_width: f64,
) {
    let mut run = Vec::new();
    let flush = |scene: &mut Scene, run: &mut Vec<&MeasuredPoint>| {
        if run.is_empty() {
            return;
        }
        let top: Vec<_> = run.iter().map(|p| location(p, x, y)).collect();
        let step = matches!(s.kind, SeriesKind::StepLine | SeriesKind::StackedStepArea);
        let smooth = s.line_smoothness.clamp(0.0, 1.0);
        if let Some(style) = s.area_style(si) {
            let mut path = line_path(&top, smooth, step);
            // The lower edge is the same curve or step path as the upper edge of the series
            // below (or the pivot), walked backwards, so stacked areas share their edges.
            let bottom: Vec<_> = run
                .iter()
                .map(|p| {
                    Point::new(
                        x.to_pixels(p.coordinate.secondary_value),
                        baseline(y, p.bottom),
                    )
                })
                .collect();
            let bottom = reversed_path(&line_path(&bottom, smooth, step));
            if let Some(PathCommand::MoveTo(first)) = bottom.first() {
                path.push(PathCommand::LineTo(*first));
            }
            path.extend(bottom.into_iter().skip(1));
            path.push(PathCommand::Close);
            scene.primitives.push(
                Primitive::new(Geometry::Path(path), style)
                    .clipped(scene.plot_bounds)
                    .identified(PointId {
                        series: si,
                        point: usize::MAX,
                    }),
            );
        }
        let Some(style) = s.line_style(si) else {
            run.clear();
            return;
        };
        scene.primitives.push(
            Primitive::new(Geometry::Path(line_path(&top, smooth, step)), style.clone())
                .clipped(scene.plot_bounds)
                .identified(PointId {
                    series: si,
                    point: usize::MAX,
                }),
        );
        if s.kind == SeriesKind::RangeLine {
            let low: Vec<_> = run
                .iter()
                .map(|p| {
                    Point::new(
                        x.to_pixels(p.coordinate.secondary_value),
                        baseline(y, p.bottom),
                    )
                })
                .collect();
            scene.primitives.push(
                Primitive::new(Geometry::Path(line_path(&low, smooth, false)), style)
                    .clipped(scene.plot_bounds)
                    .identified(PointId {
                        series: si,
                        point: usize::MAX,
                    }),
            );
        }
        run.clear();
    };
    for point in points {
        let Some(p) = point else {
            if s.enable_null_splitting {
                flush(scene, &mut run);
            }
            continue;
        };
        let center = location(p, x, y);
        if !finite_point(center) {
            flush(scene, &mut run);
            continue;
        }
        run.push(p);
    }
    flush(scene, &mut run);

    // Draw markers, error bars and labels over all fills and strokes. Emitting
    // them while building a run lets its subsequent area fill obscure the points.
    for p in points.iter().flatten() {
        let center = location(p, x, y);
        if !finite_point(center) {
            continue;
        }
        let low = Point::new(center.x, baseline(y, p.bottom));
        let range = s.kind == SeriesKind::RangeLine;
        if range && !finite_point(low) {
            continue;
        }
        let marker_centers = [center, low];
        for marker in &marker_centers[..if range { 2 } else { 1 }] {
            if s.geometry_size > 0.0 {
                scene.primitives.push(
                    Primitive::new(
                        Geometry::Ellipse(Rect::new(
                            marker.x - s.geometry_size / 2.0,
                            marker.y - s.geometry_size / 2.0,
                            s.geometry_size,
                            s.geometry_size,
                        )),
                        s.marker_style(si),
                    )
                    .clipped(scene.plot_bounds)
                    .identified(PointId {
                        series: si,
                        point: p.index,
                    }),
                );
            }
        }
        let marker_radius = (s.geometry_size / 2.0).max(0.5);
        let marker_shape = |center| HitShape::Circle {
            center,
            radius: marker_radius,
        };
        let exact = if range {
            HitShape::Compound(vec![marker_shape(center), marker_shape(low)])
        } else {
            marker_shape(center)
        };
        let slot = category_width(x, p.coordinate.secondary_value, unit_width).max(1.0);
        let hover_bounds = if range {
            Rect::new(
                center.x - slot * 0.5,
                center.y.min(low.y),
                slot,
                (center.y - low.y).abs().max(1.0),
            )
        } else {
            Rect::new(
                center.x - slot * 0.5,
                center.y - marker_radius,
                slot,
                marker_radius * 2.0,
            )
        };
        append_hit(
            scene,
            si,
            s,
            p,
            HitShape::WithHoverArea {
                shape: Box::new(exact),
                bounds: hover_bounds,
            },
            if range {
                Point::new(center.x, (center.y + low.y) * 0.5)
            } else {
                center
            },
        );
        if !range {
            draw_errors(scene, si, s, p, x, y, 0.0);
        }
    }
}
fn category_width(scale: AxisScale, category: f64, unit: f64) -> f64 {
    (scale.to_pixels(category + unit.abs() * 0.5) - scale.to_pixels(category - unit.abs() * 0.5))
        .abs()
}
fn bar_group(si: usize, s: &Series, all: &[Series]) -> (usize, usize) {
    let mut keys = Vec::new();
    let mut own = 0;
    for (i, candidate) in all.iter().enumerate().filter(|(_, a)| {
        a.visible
            && a.kind.is_bar()
            && !matches!(
                a.kind,
                SeriesKind::Financial | SeriesKind::Ohlc | SeriesKind::Box
            )
            && a.kind.is_row() == s.kind.is_row()
            && a.x_axis == s.x_axis
            && a.y_axis == s.y_axis
    }) {
        let key = if candidate.kind.is_stacked() {
            (true, candidate.stack_group as usize)
        } else {
            (false, i)
        };
        let pos = if let Some(pos) = keys.iter().position(|k| *k == key) {
            pos
        } else {
            keys.push(key);
            keys.len() - 1
        };
        if i == si {
            own = pos;
        }
    }
    (
        if s.ignores_bar_position {
            1
        } else {
            keys.len().max(1)
        },
        own,
    )
}
fn bar_layout(
    s: &Series,
    scale: AxisScale,
    category: f64,
    unit: f64,
    group: (usize, usize),
) -> (f64, f64) {
    let (count, own) = group;
    let raw = category_width(scale, category, unit);
    let group_width = (raw - s.padding.max(0.0)).max(1.0);
    let slot = (group_width / count as f64).min(s.max_bar_width.max(1.0));
    let width = (slot - s.padding.max(0.0)).max(1.0);
    let offset = if s.ignores_bar_position {
        0.0
    } else {
        (own as f64 - (count as f64 - 1.0) * 0.5) * slot
    };
    (width, offset)
}
fn draw_bars(
    scene: &mut Scene,
    si: usize,
    s: &Series,
    all: &[Series],
    points: &[Option<MeasuredPoint>],
    x: AxisScale,
    y: AxisScale,
    xa: &[Axis],
    ya: &[Axis],
) {
    let group = bar_group(si, s, all);
    for p in points.iter().flatten() {
        let row = s.kind.is_row();
        let category = p.coordinate.secondary_value;
        let scale = if row { y } else { x };
        let unit = if row {
            ya[s.y_axis].unit_width
        } else {
            xa[s.x_axis].unit_width
        };
        let (width, offset) = bar_layout(s, scale, category, unit, group);
        let center_category = scale.to_pixels(category) + offset;
        let value_scale = if row { x } else { y };
        let a = baseline(value_scale, p.bottom);
        let b = value_scale.to_pixels(p.top);
        if ![width, center_category, a, b].iter().all(|v| v.is_finite()) {
            continue;
        }
        let rect = if row {
            Rect::new(
                a.min(b),
                center_category - width / 2.0,
                (b - a).abs(),
                width,
            )
        } else {
            Rect::new(
                center_category - width / 2.0,
                a.min(b),
                width,
                (b - a).abs(),
            )
        };
        scene.primitives.push(
            Primitive::new(
                Geometry::Rectangle {
                    rect,
                    radius: s.corner_radius.max(0.0),
                },
                s.style(si, true),
            )
            .clipped(scene.plot_bounds)
            .identified(PointId {
                series: si,
                point: p.index,
            }),
        );
        let center = if row {
            Point::new(b, center_category)
        } else {
            Point::new(center_category, b)
        };
        let slot = category_width(scale, category, unit) / group.0 as f64;
        let hover_bounds = if row {
            Rect::new(
                rect.x,
                center_category - slot * 0.5,
                rect.width.max(1.0),
                slot,
            )
        } else {
            Rect::new(
                center_category - slot * 0.5,
                rect.y,
                slot,
                rect.height.max(1.0),
            )
        };
        append_hit(
            scene,
            si,
            s,
            p,
            HitShape::WithHoverArea {
                shape: Box::new(HitShape::Rectangle(rect)),
                bounds: hover_bounds,
            },
            center,
        );
        draw_errors(scene, si, s, p, x, y, offset);
    }
}
fn draw_scatter(
    scene: &mut Scene,
    si: usize,
    s: &Series,
    points: &[Option<MeasuredPoint>],
    x: AxisScale,
    y: AxisScale,
) {
    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in points.iter().flatten() {
        min = min.min(p.coordinate.tertiary_value);
        max = max.max(p.coordinate.tertiary_value);
    }
    for p in points.iter().flatten() {
        let center = location(p, x, y);
        if !finite_point(center) {
            continue;
        }
        let t = if max == min {
            1.0
        } else {
            (p.coordinate.tertiary_value - min) / (max - min)
        };
        let size = (s.min_geometry_size + (s.geometry_size - s.min_geometry_size) * t).max(0.0);
        scene.primitives.push(
            Primitive::new(
                Geometry::Ellipse(Rect::new(
                    center.x - size * 0.5,
                    center.y - size * 0.5,
                    size,
                    size,
                )),
                s.style(si, true),
            )
            .clipped(scene.plot_bounds)
            .identified(PointId {
                series: si,
                point: p.index,
            }),
        );
        append_hit(
            scene,
            si,
            s,
            p,
            HitShape::Circle {
                center,
                radius: (size * 0.5).max(5.0),
            },
            center,
        );
        draw_errors(scene, si, s, p, x, y, 0.0);
    }
}
/// A heat series being drawn: its index, its points and where its labels go.
struct HeatDraw<'a> {
    index: usize,
    series: &'a Series,
    points: &'a [Option<MeasuredPoint>],
    label_position: DataLabelsPosition,
    geometry_svg: Option<&'a str>,
}
impl Series {
    /// The bounds of the weights of a heat series (`WeightBounds` of `CoreHeatSeries`): the
    /// tertiary values of its valid points, with `min_value` and `max_value` in place of their
    /// extremes when they are set.
    pub fn weight_bounds(&self) -> Bounds {
        let mut weights = Bounds::default();
        for c in self.values.iter().filter(|c| valid_point(self, c)) {
            weights.append_value(c.tertiary_value);
        }
        if let Some(min) = self.min_value {
            weights.min = min;
        }
        if let Some(max) = self.max_value {
            weights.max = max;
        }
        weights
    }
}
/// `CartesianSeries.GetLabelPosition` for a series whose primary axis is vertical (the heat
/// series): the centre of a label of `label` size about the rectangle of its point.
fn data_label_center(
    rect: Rect,
    label: Size,
    position: DataLabelsPosition,
    greater_than_pivot: bool,
) -> Point {
    let middle_x = rect.x + rect.width * 0.5;
    let middle_y = rect.y + rect.height * 0.5;
    let top = Point::new(middle_x, rect.y - label.height * 0.5);
    let bottom = Point::new(middle_x, rect.y + rect.height + label.height * 0.5);
    match position {
        DataLabelsPosition::Middle => Point::new(middle_x, middle_y),
        DataLabelsPosition::Top => top,
        DataLabelsPosition::Bottom => bottom,
        DataLabelsPosition::Left => Point::new(rect.x - label.width * 0.5, middle_y),
        DataLabelsPosition::Right => {
            Point::new(rect.x + rect.width + label.width * 0.5, middle_y)
        }
        DataLabelsPosition::End if greater_than_pivot => top,
        DataLabelsPosition::End => bottom,
        DataLabelsPosition::Start if greater_than_pivot => bottom,
        DataLabelsPosition::Start => top,
    }
}
/// `CoreHeatSeries`: each cell spans the smallest step of the data on each axis (issue 1511;
/// the axis unit width without one), inset by `PointPadding`, in the colour of its weight
/// (`HeatFunctions.InterpolateColor`) between the weight bounds (`MinValue` and `MaxValue`, else
/// the extremes of the weights) at the stops of its heat map (`ColorStops`, else spread evenly).
/// The hover area is the whole cell. A heat map of fewer than two colours, or stops of another
/// count, is an error where the source throws.
fn draw_heat(
    scene: &mut Scene,
    heat: HeatDraw<'_>,
    x: AxisScale,
    y: AxisScale,
    xa: &[Axis],
    ya: &[Axis],
    measure_text: &mut dyn FnMut(&str, f64) -> Size,
) -> Result<(), ChartError> {
    let HeatDraw {
        index: si,
        series: s,
        points,
        label_position,
        geometry_svg,
    } = heat;
    let stops = HeatFunctions::build_color_stops(&s.heat_map, s.color_stops.as_deref())?;
    // `VariableSVGPathGeometry`: the path is read once and fitted to every cell.
    let svg = match geometry_svg {
        Some(data) => {
            let commands = crate::svg_path::parse(data)?;
            let bounds = crate::svg_path::bounds(&commands);
            Some((commands, bounds))
        }
        None => None,
    };
    let dx = minimum_delta(
        points
            .iter()
            .flatten()
            .map(|p| p.coordinate.secondary_value),
    )
    .unwrap_or(xa[s.x_axis].unit_width);
    let dy = minimum_delta(points.iter().flatten().map(|p| p.coordinate.primary_value))
        .unwrap_or(ya[s.y_axis].unit_width);
    let weights = s.weight_bounds();
    let padding = s.point_padding;
    for p in points.iter().flatten() {
        let c = p.coordinate;
        let a = Point::new(
            x.to_pixels(c.secondary_value - dx / 2.0),
            y.to_pixels(c.primary_value - dy / 2.0),
        );
        let b = Point::new(
            x.to_pixels(c.secondary_value + dx / 2.0),
            y.to_pixels(c.primary_value + dy / 2.0),
        );
        if !finite_point(a) || !finite_point(b) {
            continue;
        }
        let cell = Rect::new(
            a.x.min(b.x),
            a.y.min(b.y),
            (b.x - a.x).abs(),
            (b.y - a.y).abs(),
        );
        let rect = Rect::new(
            cell.x + padding.left,
            cell.y + padding.top,
            (cell.width - padding.left - padding.right).max(0.0),
            (cell.height - padding.top - padding.bottom).max(0.0),
        );
        let color =
            HeatFunctions::interpolate_color(c.tertiary_value, &weights, &s.heat_map, &stops);
        scene.primitives.push(
            Primitive::new(
                match &svg {
                    Some((commands, bounds)) => {
                        Geometry::Path(crate::svg_path::fit(commands, *bounds, rect))
                    }
                    None => Geometry::Rectangle { rect, radius: 0.0 },
                },
                PaintStyle {
                    opacity: s.opacity,
                    ..PaintStyle::fill(color)
                },
            )
            .clipped(scene.plot_bounds)
            .identified(PointId {
                series: si,
                point: p.index,
            }),
        );
        append_hit(
            scene,
            si,
            s,
            p,
            HitShape::Rectangle(cell),
            Point::new(cell.x + cell.width * 0.5, cell.y + cell.height * 0.5),
        );
        if s.data_labels {
            // The label of the primary value (the default `DataLabelsFormatter` of a source
            // series), measured with its `DataLabelsPadding` and placed about the inset cell
            // (`GetLabelPosition` with the rectangle of the visual).
            let id = PointId {
                series: si,
                point: p.index,
            };
            let text = format_number(c.primary_value);
            let measured = measure_text(&text, s.data_labels_size);
            let label = Size::new(
                measured.width + DATA_LABELS_PADDING.0 * 2.0,
                measured.height + DATA_LABELS_PADDING.1 * 2.0,
            );
            let center = data_label_center(rect, label, label_position, c.primary_value > s.pivot);
            scene.primitives.push(
                Primitive::new(
                    Geometry::Text {
                        origin: Point::new(center.x, center.y - measured.height * 0.5),
                        text,
                        size: s.data_labels_size,
                        rotation: 0.0,
                        anchor: TextAnchor::Center,
                    },
                    PaintStyle::fill(s.data_labels_color.unwrap_or_else(|| s.color(si))),
                )
                .clipped(scene.plot_bounds)
                .identified(id),
            );
        }
    }
    Ok(())
}
fn draw_financial(
    scene: &mut Scene,
    si: usize,
    s: &Series,
    points: &[Option<MeasuredPoint>],
    x: AxisScale,
    y: AxisScale,
    xa: &[Axis],
) {
    for p in points.iter().flatten() {
        let c = p.coordinate;
        let center = x.to_pixels(c.secondary_value);
        let high = y.to_pixels(c.primary_value);
        let low = y.to_pixels(c.quinary_value);
        let open = y.to_pixels(c.tertiary_value);
        let close = y.to_pixels(c.quaternary_value);
        let category_width = category_width(x, c.secondary_value, xa[s.x_axis].unit_width);
        let width = category_width.min(s.max_bar_width.max(1.0));
        if ![center, high, low, open, close, width]
            .iter()
            .all(|v| v.is_finite())
        {
            continue;
        }
        let mut style = s.style(si, true);
        if s.fill.is_none() && s.fill_brush.is_none() {
            let color = if c.quaternary_value >= c.tertiary_value {
                Color::from_rgb(22, 163, 74)
            } else {
                Color::from_rgb(220, 38, 38)
            };
            style.fill = Some(color);
            style.stroke = Some(color);
        }
        let line_style = PaintStyle {
            fill: None,
            fill_brush: None,
            ..style.clone()
        };
        scene.primitives.push(
            Primitive::new(
                Geometry::Line {
                    start: Point::new(center, high),
                    end: Point::new(center, low),
                },
                line_style.clone(),
            )
            .clipped(scene.plot_bounds)
            .identified(PointId {
                series: si,
                point: p.index,
            }),
        );
        let body = Rect::new(
            center - width / 2.0,
            open.min(close),
            width,
            (close - open).abs().max(1.0),
        );
        scene.primitives.push(
            Primitive::new(
                Geometry::Rectangle {
                    rect: body,
                    radius: s.corner_radius.max(0.0),
                },
                style,
            )
            .clipped(scene.plot_bounds)
            .identified(PointId {
                series: si,
                point: p.index,
            }),
        );
        let hit = Rect::new(
            center - width / 2.0,
            high.min(low),
            width,
            (low - high).abs(),
        );
        append_hit(
            scene,
            si,
            s,
            p,
            HitShape::WithHoverArea {
                shape: Box::new(HitShape::Rectangle(hit)),
                bounds: Rect::new(
                    center - category_width * 0.5,
                    hit.y,
                    category_width,
                    hit.height.max(1.0),
                ),
            },
            Point::new(center, (high + low) * 0.5),
        );
    }
}
/// `OhlcSeries`, the I-bars of `OhlcGeometry` over the measure of `CoreFinancialSeries`: a
/// spine from the high to the low at the centre of the bar, the open as a tick to its left and
/// the close as a tick to its right. The bar is the category width clamped to `MaxBarWidth`
/// (25); a close above the open takes the theme's up stroke and the others its down stroke,
/// unless the series has a stroke of its own. The bars have no body, so a fill draws nothing.
fn draw_ohlc(
    scene: &mut Scene,
    si: usize,
    s: &Series,
    points: &[Option<MeasuredPoint>],
    x: AxisScale,
    y: AxisScale,
    xa: &[Axis],
) {
    for p in points.iter().flatten() {
        let c = p.coordinate;
        let center = x.to_pixels(c.secondary_value);
        let high = y.to_pixels(c.primary_value);
        let open = y.to_pixels(c.tertiary_value);
        let close = y.to_pixels(c.quaternary_value);
        let low = y.to_pixels(c.quinary_value);
        let category_width = category_width(x, c.secondary_value, xa[s.x_axis].unit_width);
        let width = category_width.min(s.max_bar_width.max(1.0));
        if ![center, high, low, open, close, width]
            .iter()
            .all(|v| v.is_finite())
        {
            continue;
        }
        let mut style = s.style(si, false);
        style.fill = None;
        style.fill_brush = None;
        if s.stroke.is_none() && s.stroke_brush.is_none() {
            // FinancialLayout.IsBullish: the open is below the close in pixels.
            style.stroke = Some(if open > close {
                crate::series::FINANCIAL_UP
            } else {
                crate::series::FINANCIAL_DOWN
            });
        }
        let left = center - width * 0.5;
        let id = PointId {
            series: si,
            point: p.index,
        };
        for (start, end) in [
            (Point::new(center, high), Point::new(center, low)),
            (Point::new(left, open), Point::new(center, open)),
            (Point::new(center, close), Point::new(left + width, close)),
        ] {
            scene.primitives.push(
                Primitive::new(Geometry::Line { start, end }, style.clone())
                    .clipped(scene.plot_bounds)
                    .identified(id),
            );
        }
        let hit = Rect::new(left, high.min(low), width, (low - high).abs());
        append_hit(
            scene,
            si,
            s,
            p,
            HitShape::WithHoverArea {
                shape: Box::new(HitShape::Rectangle(hit)),
                bounds: Rect::new(
                    center - category_width * 0.5,
                    hit.y,
                    category_width,
                    hit.height.max(1.0),
                ),
            },
            Point::new(center, (high + low) * 0.5),
        );
    }
}
/// `SeriesContext.GetBoxPosition` and `GetBoxSeriesCount`: the place of a box series among the
/// visible box series of the chart, and their number.
fn box_group(si: usize, all: &[Series]) -> (usize, usize) {
    let mut count = 0;
    let mut own = 0;
    for (i, candidate) in all.iter().enumerate() {
        if candidate.visible && candidate.kind == SeriesKind::Box {
            if i == si {
                own = count;
            }
            count += 1;
        }
    }
    (count.max(1), own)
}
/// `BoxMeasureHelper`: the left edge and width of a box in its category, which the visible box
/// series of a chart share side by side.
fn box_layout(s: &Series, category: f64, unit: f64, group: (usize, usize)) -> (f64, f64) {
    let (count, position) = (group.0 as f64, group.1 as f64);
    let mut uw = unit;
    let mut gp = s.padding;
    if uw - gp < 1.0 {
        gp -= uw - gp;
    }
    uw -= gp;
    uw /= count;
    if uw > s.max_bar_width {
        uw = s.max_bar_width;
    }
    let mut uwm = 0.5 * uw;
    let mut cp = (position - count / 2.0) * uw + uwm;
    uw -= s.padding;
    cp += s.padding * 0.5;
    if uw < 1.0 {
        uw = 1.0;
        uwm = 0.5;
    }
    (category - uwm + cp, uw)
}
/// `CoreBoxSeries` with the source's `BoxGeometry`: the box from the first to the third
/// quartile, the median across it, and the whiskers from the box to the maximum and minimum.
fn draw_box(
    scene: &mut Scene,
    si: usize,
    s: &Series,
    all: &[Series],
    points: &[Option<MeasuredPoint>],
    x: AxisScale,
    y: AxisScale,
    xa: &[Axis],
) {
    let group = box_group(si, all);
    let style = s.box_style(si);
    let line_style = PaintStyle {
        fill: None,
        fill_brush: None,
        ..style.clone()
    };
    for p in points.iter().flatten() {
        let c = p.coordinate;
        let secondary = x.to_pixels(c.secondary_value);
        let unit = category_width(x, c.secondary_value, xa[s.x_axis].unit_width);
        let (left, width) = box_layout(s, secondary, unit, group);
        let high = y.to_pixels(c.primary_value);
        let third = y.to_pixels(c.tertiary_value);
        let first = y.to_pixels(c.quaternary_value);
        let low = y.to_pixels(c.quinary_value);
        let median = y.to_pixels(c.senary_value);
        if ![
            secondary, unit, left, width, high, third, first, low, median,
        ]
        .iter()
        .all(|v| v.is_finite())
        {
            continue;
        }
        let center = left + width * 0.5;
        let (yi, yj) = (third.min(first), third.max(first));
        let id = PointId {
            series: si,
            point: p.index,
        };
        let body = Rect::new(left, yi, width, yj - yi);
        scene.primitives.push(
            Primitive::new(
                Geometry::Rectangle {
                    rect: body,
                    radius: s.corner_radius.max(0.0),
                },
                style.clone(),
            )
            .clipped(scene.plot_bounds)
            .identified(id),
        );
        for (start, end) in [
            (Point::new(center, high), Point::new(center, yi)),
            (Point::new(left, median), Point::new(left + width, median)),
            (Point::new(center, yj), Point::new(center, low)),
        ] {
            scene.primitives.push(
                Primitive::new(Geometry::Line { start, end }, line_style.clone())
                    .clipped(scene.plot_bounds)
                    .identified(id),
            );
        }
        let hit = Rect::new(left, high.min(low), width, (low - high).abs());
        append_hit(
            scene,
            si,
            s,
            p,
            HitShape::WithHoverArea {
                shape: Box::new(HitShape::Rectangle(hit)),
                // The category-wide hover area of the source (categoryHoverX, actualUw).
                bounds: Rect::new(secondary - unit * 0.5, hit.y, unit, hit.height.max(1.0)),
            },
            Point::new(center, (high + low) * 0.5),
        );
    }
}
/// The error bars of a point (`ErrorVisual`: the `YError` and `XError` lines of the error paint)
/// when the series shows them (`ShowError`): a line across the value from its bottom error to
/// its top error, and a line across the category from its left error to its right error, both
/// through the point, which for a bar is the centre of its end, `offset` along the category from
/// the category itself. There are no caps, as in the source. A row series swaps the axes, so its
/// value errors are horizontal.
///
/// The source draws the top error (`Yi`) of a bar or scatter point below it, where its bounds,
/// its line series and the documentation of `Error` put it above; here it is above for every
/// series, and the bars of a stacked series take their errors at the top of their stack.
fn draw_errors(
    scene: &mut Scene,
    si: usize,
    s: &Series,
    p: &MeasuredPoint,
    x: AxisScale,
    y: AxisScale,
    offset: f64,
) {
    let c = p.coordinate;
    let e = c.point_error;
    if !s.show_error || !s.kind.has_error_bars() || e.is_empty {
        return;
    }
    let row = s.kind.is_row();
    let (value_scale, category_scale) = if row { (x, y) } else { (y, x) };
    let (value, category) = (p.top, c.secondary_value);
    let v = value_scale.to_pixels(value);
    let k = category_scale.to_pixels(category) + offset;
    let category_end =
        |d: f64| k + category_scale.to_pixels(category + d) - category_scale.to_pixels(category);
    let (top, bottom) = (
        value_scale.to_pixels(value + e.yi.abs()),
        value_scale.to_pixels(value - e.yj.abs()),
    );
    let (left, right) = (category_end(-e.xi.abs()), category_end(e.xj.abs()));
    if ![v, k, top, bottom, left, right]
        .iter()
        .all(|v| v.is_finite())
    {
        return;
    }
    let at = |value: f64, category: f64| {
        if row {
            Point::new(value, category)
        } else {
            Point::new(category, value)
        }
    };
    let style = s.error_style();
    for (start, end) in [(at(bottom, k), at(top, k)), (at(v, left), at(v, right))] {
        scene.primitives.push(
            Primitive::new(Geometry::Line { start, end }, style.clone())
                .clipped(scene.plot_bounds)
                .identified(PointId {
                    series: si,
                    point: p.index,
                }),
        );
    }
}
fn minimum_delta(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut values: Vec<_> = values.filter(|v| v.is_finite()).collect();
    values.sort_by(f64::total_cmp);
    values.dedup();
    values
        .windows(2)
        .map(|w| w[1] - w[0])
        .filter(|v| v.is_finite() && *v > 0.0)
        .min_by(f64::total_cmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn stroke_paths(scene: &Scene) -> usize {
        scene
            .primitives
            .iter()
            .filter(|p| matches!(p.geometry, Geometry::Path(_)) && p.style.stroke.is_some())
            .count()
    }
    fn area_paths(scene: &Scene) -> usize {
        scene
            .primitives
            .iter()
            .filter(|p| matches!(p.geometry, Geometry::Path(_)) && p.style.fill.is_some())
            .count()
    }
    fn scene(series: &[Series]) -> Scene {
        CartesianChartEngine::measure(
            Size::new(640.0, 400.0),
            series,
            &[],
            &[],
            &CartesianOptions::default(),
        )
        .unwrap()
    }
    #[test]
    fn line_nulls_split_paths_and_keep_original_point_indices() {
        let mut s = Series::from_values(SeriesKind::Line, [1.0, 2.0, 3.0, 4.0]);
        s.values[1] = Coordinate::EMPTY;
        s.geometry_size = 0.0;
        let result = scene(&[s]);
        assert_eq!(
            result.hits.iter().map(|h| h.id.point).collect::<Vec<_>>(),
            vec![0, 2, 3]
        );
        // One stroke and one area under it per run.
        assert_eq!(stroke_paths(&result), 2);
        assert_eq!(area_paths(&result), 2);
    }
    #[test]
    fn line_can_connect_across_nulls() {
        let mut s = Series::from_values(SeriesKind::Line, [1.0, 2.0, 3.0]);
        s.values[1] = Coordinate::EMPTY;
        s.enable_null_splitting = false;
        s.geometry_size = 0.0;
        assert_eq!(stroke_paths(&scene(&[s])), 1);
    }
    #[test]
    fn range_bounds_include_both_endpoints() {
        let mut s = Series::new(SeriesKind::RangeColumn);
        s.values = vec![Coordinate::range(0.0, 10.0, -50.0)];
        let m = CartesianChartEngine::measure_with_axes(
            Size::new(640.0, 400.0),
            &[s],
            &[],
            &[],
            &CartesianOptions::default(),
        )
        .unwrap();
        assert!(m.y_scales[0].min <= -50.0);
        assert!(m.y_scales[0].max >= 10.0);
    }
    #[test]
    fn stacked_positive_and_negative_bounds_are_independent() {
        let a = Series::from_values(SeriesKind::StackedColumn, [3.0, -2.0]);
        let b = Series::from_values(SeriesKind::StackedColumn, [4.0, -5.0]);
        let m = CartesianChartEngine::measure_with_axes(
            Size::new(640.0, 400.0),
            &[a, b],
            &[],
            &[],
            &CartesianOptions::default(),
        )
        .unwrap();
        assert!(m.y_scales[0].min <= -7.0);
        assert!(m.y_scales[0].max >= 7.0);
        assert_eq!(m.scene.hits.len(), 4);
    }
    #[test]
    fn stacked_hundred_percent_normalizes_categories() {
        let mut a = Series::from_values(SeriesKind::StackedColumn, [3.0, 1.0]);
        a.stack_100_percent = true;
        let mut b = Series::from_values(SeriesKind::StackedColumn, [1.0, 4.0]);
        b.stack_100_percent = true;
        let m = CartesianChartEngine::measure_with_axes(
            Size::new(640.0, 400.0),
            &[a, b],
            &[],
            &[],
            &CartesianOptions::default(),
        )
        .unwrap();
        // Both categories stack to 100. The axis adds one tick of padding above (DataPadding.Y
        // of a column series, CartesianSeries.GetBounds): with the source's 16 px labels and
        // the theme's label padding of 12, a 400 px control gives ten separations, so the tick
        // of the series bounds (0 to 75, 20 to 100) is 10 and the maximum 110. Upstream has no
        // 100% mode; its stacked columns of the same tops (75/20 under 25/80) pad to 110 too.
        assert!(m.y_scales[0].max >= 100.0 && m.y_scales[0].max <= 110.0);
    }
    #[test]
    fn nonfinite_points_are_gaps_not_renderer_inputs() {
        let result = scene(&[Series::from_values(
            SeriesKind::Line,
            [f64::NAN, 1.0, f64::INFINITY, 2.0],
        )]);
        assert_eq!(result.hits.len(), 2);
    }
    #[test]
    fn missing_axis_is_an_error() {
        let mut s = Series::default();
        s.y_axis = 2;
        assert!(CartesianChartEngine::measure(
            Size::new(640.0, 400.0),
            &[s],
            &[],
            &[],
            &CartesianOptions::default()
        )
        .is_err());
    }
    #[test]
    fn grouped_bars_have_distinct_centers_and_shared_category() {
        let result = scene(&[
            Series::from_values(SeriesKind::Column, [3.0]),
            Series::from_values(SeriesKind::Column, [4.0]),
        ]);
        assert_ne!(result.hits[0].center.x, result.hits[1].center.x);
    }
    #[test]
    fn all_cartesian_series_emit_measured_hits() {
        for kind in [
            SeriesKind::Line,
            SeriesKind::StepLine,
            SeriesKind::Area,
            SeriesKind::StackedArea,
            SeriesKind::StackedStepArea,
            SeriesKind::Column,
            SeriesKind::Row,
            SeriesKind::StackedColumn,
            SeriesKind::StackedRow,
            SeriesKind::Scatter,
            SeriesKind::Heat,
            SeriesKind::RangeColumn,
            SeriesKind::RangeRow,
            SeriesKind::RangeLine,
            SeriesKind::Financial,
            SeriesKind::Ohlc,
            SeriesKind::Box,
        ] {
            let mut s = Series::new(kind);
            s.values = vec![
                Coordinate::box_value(0.0, 10.0, 7.0, 3.0, 1.0, 5.0),
                Coordinate::box_value(1.0, 12.0, 8.0, 4.0, 2.0, 6.0),
            ];
            assert_eq!(scene(&[s]).hits.len(), 2, "{kind:?}");
        }
    }
    #[test]
    fn heat_cells_infer_datetime_spacing() {
        let mut s = Series::new(SeriesKind::Heat);
        s.values = vec![
            Coordinate::weighted(1_000_000.0, 1.0, 3.0),
            Coordinate::weighted(1_100_000.0, 2.0, 4.0),
        ];
        let result = scene(&[s]);
        let HitShape::Rectangle(rect) = result.hits[0].shape else {
            panic!("expected heat rect")
        };
        assert!(rect.width > 100.0);
    }
    #[test]
    fn numeric_extremes_scale_without_overflow() {
        let s = Series::from_values(SeriesKind::Line, [-1e308, 1e308]);
        let result = scene(&[s]);
        assert_eq!(result.hits.len(), 2);
        assert!(result.hits.iter().all(|h| finite_point(h.center)));
    }
    #[test]
    fn logarithmic_axes_round_trip() {
        let axis = Axis {
            min_limit: Some(1.0),
            max_limit: Some(1000.0),
            logarithmic_base: Some(10.0),
            ..Axis::default()
        };
        let s = AxisScale::new(&axis, 1.0, 1000.0, 0.0, 300.0).unwrap();
        assert!((s.to_pixels(10.0) - 100.0).abs() < 1e-8);
        assert!((s.to_chart_values(200.0) - 100.0).abs() < 1e-8);
    }
    #[test]
    fn inverted_axis_round_trips() {
        let axis = Axis {
            inverted: true,
            ..Axis::default()
        };
        let s = AxisScale::new(&axis, 0.0, 10.0, 0.0, 100.0).unwrap();
        assert!(s.to_pixels(0.0) > s.to_pixels(10.0));
        assert!((s.to_chart_values(s.to_pixels(3.0)) - 3.0).abs() < 1e-10);
    }
    #[test]
    fn automatic_hover_compares_the_shared_category_axis() {
        // Kernel.Extensions.GetFindingStrategy: vertical series prefer X, rows Y,
        // and mixing orientations (or including scatter) compares both dimensions.
        let result = scene(&[Series::from_values(SeriesKind::Line, [2.0, 8.0])]);
        let x = result.hits[0].center.x;
        let pointer = Point::new(x, result.plot_bounds.y + result.plot_bounds.height * 0.5);
        assert_eq!(
            result
                .hit_test(pointer, FindingStrategy::Automatic, 0.0)
                .len(),
            1
        );
        assert!(result
            .hit_test(pointer, FindingStrategy::CompareAll, 0.0)
            .is_empty());
        let rows = scene(&[Series::from_values(SeriesKind::Row, [2.0, 8.0])]);
        assert_eq!(
            rows.automatic_finding_strategy,
            FindingStrategy::CompareOnlyYTakeClosest
        );
        let mixed = scene(&[
            Series::from_values(SeriesKind::Column, [2.0]),
            Series::from_values(SeriesKind::Scatter, [4.0]),
        ]);
        assert_eq!(
            mixed.automatic_finding_strategy,
            FindingStrategy::CompareAllTakeClosest
        );
    }
    #[test]
    fn range_hover_covers_band_but_exact_match_targets_either_marker() {
        // CoreRangeLineSeries.Invalidate gives one band hover area, while its
        // FindPointsInPosition override tests both high and low marker visuals.
        let mut range = Series::new(SeriesKind::RangeLine);
        range.values = vec![Coordinate::range(0.0, 10.0, 2.0)];
        let result = scene(&[range]);
        let hit = &result.hits[0];
        let HitShape::WithHoverArea { shape, .. } = &hit.shape else {
            panic!("range hover");
        };
        let HitShape::Compound(markers) = shape.as_ref() else {
            panic!("range endpoints");
        };
        let HitShape::Circle { center: low, .. } = markers[1] else {
            panic!("low endpoint");
        };
        assert_eq!(
            result.hit_test(low, FindingStrategy::ExactMatch, 0.0).len(),
            1
        );
        assert_eq!(
            result
                .hit_test(hit.center, FindingStrategy::CompareAll, 0.0)
                .len(),
            1
        );
        assert!(result
            .hit_test(hit.center, FindingStrategy::ExactMatch, 0.0)
            .is_empty());
        assert!(hit.label.contains('2') && hit.label.contains("10"));
    }
    #[test]
    fn narrow_column_hover_uses_category_slot_and_exact_match_uses_visual() {
        // BarSeries separates full category hover width from MaxBarWidth.
        let mut column = Series::from_values(SeriesKind::Column, [4.0]);
        column.max_bar_width = 5.0;
        let result = scene(&[column]);
        let hit = &result.hits[0];
        let bounds = hit.shape.hover_bounds();
        let pointer = Point::new(
            bounds.x + bounds.width * 0.25,
            bounds.y + bounds.height * 0.5,
        );
        assert_eq!(
            result
                .hit_test(pointer, FindingStrategy::Automatic, 0.0)
                .len(),
            1
        );
        assert!(result
            .hit_test(pointer, FindingStrategy::ExactMatch, 0.0)
            .is_empty());
    }
    #[test]
    fn line_fill_is_behind_markers_and_labels() {
        let mut area = Series::from_values(SeriesKind::Area, [1.0, 3.0, 2.0]);
        area.fill = Some(Color::from_rgb(255, 0, 0));
        area.data_labels = true;
        let result = scene(&[area]);
        let last_path = result
            .primitives
            .iter()
            .rposition(|p| matches!(p.geometry, Geometry::Path(_)))
            .unwrap();
        let first_marker = result
            .primitives
            .iter()
            .position(|p| matches!(p.geometry, Geometry::Ellipse(_)))
            .unwrap();
        assert!(last_path < first_marker);
    }
    #[test]
    fn duplicate_heat_series_do_not_expand_shared_bounds_twice() {
        let mut heat = Series::new(SeriesKind::Heat);
        heat.values = vec![
            Coordinate::weighted(0.0, 1.0, 42.0),
            Coordinate::weighted(2.0, 3.0, 7.0),
        ];
        let measure = |series: &[Series]| {
            CartesianChartEngine::measure_with_axes(
                Size::new(640.0, 400.0),
                series,
                &[],
                &[],
                &CartesianOptions::default(),
            )
            .unwrap()
        };
        let single = measure(&[heat.clone()]);
        let duplicate = measure(&[heat.clone(), heat]);
        assert_eq!(single.x_scales, duplicate.x_scales);
        assert_eq!(single.y_scales, duplicate.y_scales);
        assert_eq!(single.scene.hits[0].value, 42.0);
        assert_eq!(single.scene.hits[0].label, "42");
    }

    fn measure_square(series: &[Series]) -> CartesianMeasurement {
        CartesianChartEngine::measure_with_axes(
            Size::new(600.0, 600.0),
            series,
            &[],
            &[],
            &CartesianOptions::default(),
        )
        .unwrap()
    }
    /// The axis separators: (vertical lines, horizontal lines) without a point identity.
    fn separators(scene: &Scene) -> (usize, usize) {
        let mut result = (0, 0);
        for p in scene.primitives.iter().filter(|p| p.id.is_none()) {
            if let Geometry::Line { start, end } = p.geometry {
                if start.x == end.x {
                    result.0 += 1;
                } else if start.y == end.y {
                    result.1 += 1;
                }
            }
        }
        result
    }
    fn path_vertices(primitive: &Primitive) -> Vec<Point> {
        let Geometry::Path(commands) = &primitive.geometry else {
            panic!("a path")
        };
        commands
            .iter()
            .filter_map(|c| match c {
                PathCommand::MoveTo(p) | PathCommand::LineTo(p) => Some(*p),
                PathCommand::CubicTo { end, .. } => Some(*end),
                PathCommand::Close => None,
            })
            .collect()
    }

    // BoxSeriesTests.BasicBox (snapshot): the boxes of three series stand side by side in each
    // category (SeriesContext.GetBoxPosition, BoxMeasureHelper), drawn as the source's
    // BoxGeometry: whiskers from the box to the extremes and the median across, no caps.
    #[test]
    fn box_series_of_a_category_stand_side_by_side() {
        let boxes: Vec<_> = (0..3)
            .map(|i| {
                let d = 10.0 * f64::from(i);
                let mut s = Series::new(SeriesKind::Box);
                s.values = vec![
                    Coordinate::box_value(0.0, 100.0 - d, 80.0 - d, 60.0 - d, 20.0 - d, 70.0 - d),
                    Coordinate::box_value(1.0, 90.0 - d, 70.0 - d, 50.0 - d, 30.0 - d, 60.0 - d),
                ];
                s
            })
            .collect();
        let m = measure_square(&boxes);
        let body = |series: usize| {
            m.scene
                .primitives
                .iter()
                .find_map(|p| match (&p.geometry, p.id) {
                    (Geometry::Rectangle { rect, .. }, Some(id))
                        if id.series == series && id.point == 0 =>
                    {
                        Some((*rect, p.style.clone()))
                    }
                    _ => None,
                })
                .unwrap()
        };
        let bodies: Vec<_> = (0..3).map(|i| body(i).0).collect();
        assert!(bodies[0].x + bodies[0].width <= bodies[1].x);
        assert!(bodies[1].x + bodies[1].width <= bodies[2].x);
        assert!((bodies[0].width - bodies[2].width).abs() < 1e-9);
        assert!(((bodies[1].x - bodies[0].x) - (bodies[2].x - bodies[1].x)).abs() < 1e-9);
        let category = m.x_scales[0].to_pixels(0.0);
        assert!((bodies[1].x + bodies[1].width * 0.5 - category).abs() < 1e-6);
        // Padding 5 between the boxes, the source's CoreBoxSeries.Padding.
        assert!((bodies[1].x - bodies[0].x - bodies[0].width - 5.0).abs() < 1e-6);
        // The theme's outline of a box series over the palette fill.
        let (_, style) = body(0);
        assert_eq!(style.stroke, Some(crate::series::BOX_STROKE));
        assert_eq!(style.fill, Some(palette_color(0)));
        let lines: Vec<_> = m
            .scene
            .primitives
            .iter()
            .filter(|p| {
                p.id == Some(PointId {
                    series: 0,
                    point: 0,
                })
            })
            .filter_map(|p| match p.geometry {
                Geometry::Line { start, end } => Some((start, end)),
                _ => None,
            })
            .collect();
        assert_eq!(lines.iter().filter(|(a, b)| a.y == b.y).count(), 1);
        assert_eq!(lines.iter().filter(|(a, b)| a.x == b.x).count(), 2);
        // The whiskers stop at the box.
        let box_y = m.y_scales[0].to_pixels(80.0);
        assert!(lines
            .iter()
            .filter(|(a, b)| a.x == b.x)
            .any(|(a, b)| (a.y.max(b.y) - box_y).abs() < 1e-6));
    }

    // LineSeriesTests.Gaps (snapshot): the single remaining point. A zero-width axis grows by
    // half a unit width on each side, and its separators are as sparse as the labels allow.
    #[test]
    fn a_single_point_axis_spans_one_unit_with_sparse_separators() {
        let mut s = Series::new(SeriesKind::Line);
        s.values = vec![Coordinate::EMPTY, Coordinate::new(1.0, 1.0)];
        let m = measure_square(&[s]);
        for scale in [m.x_scales[0], m.y_scales[0]] {
            assert!(scale.min > 0.45 && scale.min <= 0.5, "{scale:?}");
            assert!(scale.max >= 1.5 && scale.max < 1.55, "{scale:?}");
        }
        let (vertical, horizontal) = separators(&m.scene);
        assert_eq!(horizontal, 11, "0.5 to 1.5 by 0.1");
        assert!(vertical <= 11, "{vertical}");
        assert_eq!(
            m.scene
                .primitives
                .iter()
                .filter(|p| matches!(p.geometry, Geometry::Ellipse(_)))
                .count(),
            1
        );
    }

    // LineSeriesTests.VectorOperationsClear (snapshot): an empty series leaves the default
    // range of ten units from zero, in the order of the axis.
    #[test]
    fn an_empty_series_leaves_the_default_range() {
        let m = measure_square(&[Series::new(SeriesKind::Line)]);
        for scale in [m.x_scales[0], m.y_scales[0]] {
            assert_eq!((scale.min, scale.max), (0.0, 10.0));
        }
        assert!(m.x_scales[0].pixel_start < m.x_scales[0].pixel_end);
        assert!(m.y_scales[0].pixel_start > m.y_scales[0].pixel_end);
        assert!(m.scene.hits.is_empty());
    }

    // StackedAreaTests.Step (snapshot): the lower edge of a stacked step area is the upper edge
    // of the series below, walked backwards, so no cell between them is left unfilled.
    #[test]
    fn stacked_step_areas_share_their_edges() {
        let series: Vec<_> = [
            [3.0, 2.0, 3.0, 5.0, 3.0, 4.0, 6.0],
            [6.0, 5.0, 6.0, 3.0, 8.0, 5.0, 2.0],
            [4.0, 8.0, 2.0, 8.0, 9.0, 5.0, 3.0],
        ]
        .into_iter()
        .map(|values| Series::from_values(SeriesKind::StackedStepArea, values))
        .collect();
        let result = measure_square(&series).scene;
        let area = |series: usize| {
            path_vertices(
                result
                    .primitives
                    .iter()
                    .find(|p| {
                        p.id.is_some_and(|id| id.series == series)
                            && matches!(p.geometry, Geometry::Path(_))
                    })
                    .unwrap(),
            )
        };
        // Seven points: an edge of 13 vertices, horizontal first (StepLineAreaGeometry).
        let edge = 13;
        for upper in 1..3 {
            let below = area(upper - 1);
            let above = area(upper);
            assert_eq!(above.len(), edge * 2);
            let lower_edge: Vec<_> = above[edge..].iter().rev().copied().collect();
            for (a, b) in lower_edge.iter().zip(&below[..edge]) {
                assert!((a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9);
            }
            assert_eq!(below[1].y, below[0].y, "the step leaves horizontally");
        }
    }

    // ThemesExtensions.AddDefaultTheme: the MaterialDesign500 palette, the area at alpha 50
    // under a line series (none for the source's Fill = null), stacked areas in full colour
    // without a stroke or geometry, and a line series bounding its points only.
    #[test]
    fn source_theme_defaults() {
        assert_eq!(palette_color(0), Color::from_rgb(33, 150, 243));
        assert_eq!(palette_color(2), Color::from_rgb(139, 195, 74));
        assert_eq!(palette_color(9), palette_color(0));
        let m = measure_square(&[Series::from_values(SeriesKind::Line, [5.0, 6.0, 7.0])]);
        let fills: Vec<_> = m
            .scene
            .primitives
            .iter()
            .filter(|p| matches!(p.geometry, Geometry::Path(_)))
            .map(|p| (p.style.fill, p.style.stroke))
            .collect();
        assert_eq!(
            fills,
            vec![
                (Some(Color::from_argb(50, 33, 150, 243)), None),
                (None, Some(Color::from_rgb(33, 150, 243)))
            ]
        );
        assert!(m.y_scales[0].min > 4.0, "the pivot is not in the bounds");
        let mut no_fill = Series::from_values(SeriesKind::Line, [5.0, 6.0, 7.0]);
        no_fill.fill = Some(Color::from_argb(0, 0, 0, 0));
        let result = measure_square(&[no_fill]).scene;
        assert_eq!(area_paths(&result), 0);
        assert_eq!(result.legend[0].color, palette_color(0));
        let stacked = measure_square(&[
            Series::from_values(SeriesKind::StackedArea, [1.0, 2.0]),
            Series::from_values(SeriesKind::StackedArea, [2.0, 1.0]),
        ])
        .scene;
        assert_eq!(stroke_paths(&stacked), 0);
        assert!(!stacked
            .primitives
            .iter()
            .any(|p| matches!(p.geometry, Geometry::Ellipse(_))));
        let fills: Vec<_> = stacked
            .primitives
            .iter()
            .filter(|p| matches!(p.geometry, Geometry::Path(_)))
            .map(|p| p.style.fill)
            .collect();
        assert_eq!(fills, vec![Some(palette_color(0)), Some(palette_color(1))]);
    }

    // LineSeriesTests.Basic (snapshot): the separators of the source, a step of 0.5 on X and
    // of 1 on Y, taken from the labels (16 px, padding 12) and the draw margin.
    #[test]
    fn separator_density_follows_the_labels_and_the_draw_margin() {
        let m = measure_square(&[
            Series::from_values(SeriesKind::Line, [1.0, 5.0, 7.0, 3.0]),
            Series::from_values(SeriesKind::Line, [4.0, 2.0, 8.0, 6.0]),
            Series::from_values(SeriesKind::Line, [2.0, 6.0, 4.0, 8.0]),
        ]);
        assert_eq!(separators(&m.scene), (7, 8));
    }
}
