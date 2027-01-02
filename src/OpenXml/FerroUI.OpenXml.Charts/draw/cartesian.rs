//! Charts on two axes: bars, lines, areas, scatter, bubble and stock charts, one over the other.

use super::axis::{AxisView, LabelSource, Sides};
use super::data::{range_of, waterfall_class, SeriesSpans};
use super::format::{Object, Variation};
use super::labels::{Anchor, PointValue};
use super::scale::{Automatic, Scale, ScaleKind};
use super::trend::{error_amounts, fit, Fit};
use super::{paths, Canvas, Part, Region};
use crate::model::{
    Axis, AxisKind, AxisPosition, BlankCells, Categories, ChartSpace, Group, GroupKind, Grouping, LabelPosition, MarkerSymbol,
    Numbers, Series, UpDownBars,
};
use ferroui_drawingml::color::TransformKind;
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::PathCommand;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{Appearance, Styled};
use ferroui_geometry::{Point, Rect, Size};

/// The groups that share a pair of axes.
#[derive(Clone)]
pub(crate) struct PlotPlane<'a> {
    /// The groups with their places in the plot area, and the values of their series.
    pub groups: Vec<(usize, &'a Group, Vec<SeriesSpans>)>,
    /// The axis with the categories, or with the horizontal values of a scatter chart.
    pub category: &'a Axis,
    pub value: &'a Axis,
    /// The categories go upward.
    pub is_swapped: bool,
    /// The categories are numbers of an axis of their own.
    pub is_scatter: bool,
}

/// A plane with its axes laid out.
struct LaidPlane<'a> {
    plane: PlotPlane<'a>,
    category: AxisView<'a>,
    value: AxisView<'a>,
}

impl LaidPlane<'_> {
    /// The place of a point of the data.
    fn point(&self, category: f64, value: f64, plot: Rect) -> Point {
        let (along, across) = (self.category.along(category, plot), self.value.along(value, plot));
        if self.plane.is_swapped {
            Point::new(across, along)
        } else {
            Point::new(along, across)
        }
    }

    /// The number on the axis of the categories of a point.
    fn number(&self, series: &Series, index: usize) -> Option<f64> {
        if self.plane.is_scatter || matches!(self.category.scale.kind, ScaleKind::Date { .. }) {
            return match &series.categories {
                Some(Categories::Numbers(numbers)) => {
                    numbers.values.get(index).copied().flatten().map(|number| self.category.scale.number(number))
                }
                _ => Some((index + 1) as f64),
            };
        }
        Some((index + 1) as f64)
    }
}

/// The number of a series' points that the horizontal axis needs.
fn category_count(group: &Group) -> usize {
    let count = |series: &Series| series.values.values.len().max(series.categories.as_ref().map_or(0, Categories::len));
    group.series.iter().map(count).max().unwrap_or(0)
}

impl<'a> PlotPlane<'a> {
    pub fn source(&self) -> LabelSource<'a> {
        let group = self.groups.first().map(|(_, group, _)| *group);
        let first = group.and_then(|group| group.series.first());
        LabelSource {
            numbers: first.map(|series| &series.values),
            categories: self.groups.iter().flat_map(|(_, group, _)| &group.series).find_map(|s| s.categories.as_ref()),
            is_percent: group.and_then(Group::grouping) == Some(Grouping::PercentStacked),
        }
    }

    /// The source of the labels of the horizontal axis of a scatter chart.
    fn horizontal_source(&self) -> LabelSource<'a> {
        let numbers: Option<&'a Numbers> = match self.source().categories {
            Some(Categories::Numbers(numbers)) => Some(numbers),
            _ => None,
        };
        LabelSource { numbers, categories: None, is_percent: false }
    }

    /// The least and the greatest value.
    pub fn value_range(&self) -> Option<(f64, f64)> {
        let spans = self.groups.iter().flat_map(|(_, group, stacks)| {
            let is_stacked = group.grouping().is_some_and(Grouping::is_stacked);
            let has_starts = group.has_starts();
            let has_start = move |start: f64| has_starts || (is_stacked && start != 0.0);
            stacks.iter().flat_map(move |stack| {
                let ends = move |(start, end): &(f64, f64)| [*end].into_iter().chain(has_start(*start).then_some(*start));
                stack.spans.iter().flatten().flat_map(ends)
            })
        });
        let errors = self.groups.iter().flat_map(|(_, group, _)| &group.series).flat_map(|series| {
            series.error_bars.iter().filter(|bars| !bars.is_horizontal).flat_map(|bars| {
                let amounts = error_amounts(bars, &series.values.values);
                series
                    .values
                    .values
                    .iter()
                    .zip(amounts)
                    .filter_map(|(value, (minus, plus))| value.map(|value| [value - minus, value + plus]))
            })
        });
        let is_stacked = self.groups.iter().any(|(_, group, _)| group.grouping().is_some_and(Grouping::is_stacked));
        range_of(spans.chain(errors.flatten().filter(|_| !is_stacked)))
    }

    /// The least and the greatest horizontal value of a scatter chart.
    fn category_range(&self) -> Option<(f64, f64)> {
        let all = self.groups.iter().flat_map(|(_, group, _)| &group.series);
        range_of(all.flat_map(|series| match &series.categories {
            Some(Categories::Numbers(numbers)) => numbers.values.iter().copied().flatten().collect(),
            _ => (1..=series.values.values.len()).map(|index| index as f64).collect::<Vec<_>>(),
        }))
    }

    /// A range of values with the room that the bubbles at its ends need.
    fn widened(&self, range: Option<(f64, f64)>) -> Option<(f64, f64)> {
        let has_bubbles = self.groups.iter().any(|(_, group, _)| matches!(group.kind, GroupKind::Bubble { .. }));
        match range {
            Some((low, high)) if has_bubbles => {
                let room = (high - low).max(high.abs() * 0.1) * 0.1;
                Some((if low >= 0.0 { (low - room).max(0.0) } else { low - room }, high + room))
            }
            range => range,
        }
    }

    /// Whether the categories have room at both sides, which bars need.
    fn is_between(&self) -> bool {
        !self.value.crosses_in_category
    }

    /// Whether the first categories are dates, and the axis shows them as such.
    fn dates(&self) -> Option<Vec<f64>> {
        let Some(Categories::Numbers(numbers)) = self.source().categories else { return None };
        let is_date = match self.category.kind {
            AxisKind::Date => true,
            AxisKind::Category => {
                self.category.is_automatic
                    && numbers.format.as_deref().is_some_and(|code| ferroui_spreadsheet_core::NumberFormat::parse(code).is_date())
            }
            _ => false,
        };
        if !is_date {
            return None;
        }
        let mut dates: Vec<f64> = self
            .groups
            .iter()
            .flat_map(|(_, group, _)| &group.series)
            .filter_map(|series| match &series.categories {
                Some(Categories::Numbers(numbers)) => Some(numbers.values.iter().copied().flatten()),
                _ => None,
            })
            .flatten()
            .collect();
        dates.sort_by(f64::total_cmp);
        dates.dedup();
        (!dates.is_empty()).then_some(dates)
    }
}

/// An axis for a chart whose part has none.
pub(crate) fn missing_axis(kind: AxisKind) -> Axis {
    use crate::model::{Crossing, TickLabels, TickMark};
    Axis {
        id: u32::MAX,
        kind,
        is_deleted: true,
        position: if kind == AxisKind::Value { AxisPosition::Left } else { AxisPosition::Bottom },
        is_reversed: false,
        minimum: None,
        maximum: None,
        log_base: None,
        major_grid: None,
        minor_grid: None,
        title: None,
        number_format: None,
        is_format_linked: true,
        major_tick: TickMark::None,
        minor_tick: TickMark::None,
        tick_labels: TickLabels::None,
        properties: Default::default(),
        text: None,
        crosses_axis: u32::MAX,
        crossing: Crossing::Automatic,
        crosses_in_category: false,
        is_automatic: false,
        label_offset: 100.0,
        label_skip: None,
        mark_skip: None,
        has_one_level: false,
        major_unit: None,
        minor_unit: None,
        base_time: None,
        major_time: None,
        minor_time: None,
        display_unit: None,
    }
}

/// The numbers of an axis, with those that it finds itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisNumbers {
    pub minimum: f64,
    pub maximum: f64,
    pub major_unit: f64,
    pub minor_unit: f64,
}

impl ChartSpace {
    /// The numbers of an axis that is `length` pixels long; `None` for one without numbers.
    pub fn axis_numbers(&self, id: u32, length: f64) -> Option<AxisNumbers> {
        /// The height of a label with its distance to the next one.
        const LABEL: f64 = 20.0;
        let axis = self.axis(id)?;
        let planes = self.planes(missing_axes(), |group| group.stacks(self.chart.blanks));
        let plane = planes.iter().find(|plane| plane.value.id == id || (plane.is_scatter && plane.category.id == id))?;
        let range = if plane.value.id == id { plane.value_range() } else { plane.category_range() };
        let automatic = Automatic {
            range: plane.widened(range),
            most_intervals: (length / LABEL).max(1.0) as usize,
            is_tight: plane.value.id == id && plane.source().is_percent,
        };
        let scale = Scale::of_values(axis, automatic);
        Some(AxisNumbers { minimum: scale.minimum, maximum: scale.maximum, major_unit: scale.major, minor_unit: scale.minor })
    }

    /// The groups by the axes they are on, the ones of the first group first.
    fn planes<'a>(&'a self, missing: &'a [Axis; 2], stacks_of: impl Fn(&Group) -> Vec<SeriesSpans>) -> Vec<PlotPlane<'a>> {
        let chart = &self.chart;
        let mut planes: Vec<PlotPlane<'a>> = Vec::new();
        for (index, group) in chart.plot.groups.iter().enumerate() {
            let is_scatter = matches!(group.kind, GroupKind::Scatter | GroupKind::Bubble { .. });
            let axes: Vec<&'a Axis> = group.axes.iter().filter_map(|id| self.axis(*id)).collect();
            let value = axes.iter().rfind(|axis| axis.kind == AxisKind::Value).copied();
            let category = if is_scatter {
                axes.iter()
                    .find(|axis| axis.position.is_horizontal())
                    .or_else(|| axes.first())
                    .copied()
                    .filter(|axis| value.is_none_or(|value| value.id != axis.id))
            } else {
                axes.iter().find(|axis| matches!(axis.kind, AxisKind::Category | AxisKind::Date)).copied()
            };
            let (category, value) = if is_scatter {
                let value = axes.iter().rfind(|axis| !axis.position.is_horizontal()).copied().or(value);
                (category, value)
            } else {
                (category, value)
            };
            let (category, value) = (category.unwrap_or(&missing[0]), value.unwrap_or(&missing[1]));
            let is_swapped = matches!(group.kind, GroupKind::Bar { is_horizontal: true, .. } | GroupKind::Funnel);
            let entry = (index, group, stacks_of(group));
            match planes.iter_mut().find(|plane| plane.value.id == value.id && plane.is_swapped == is_swapped) {
                Some(plane) => plane.groups.push(entry),
                None => planes.push(PlotPlane { groups: vec![entry], category, value, is_swapped, is_scatter }),
            }
        }
        planes
    }
}

impl<'a> Canvas<'a> {
    /// The groups by the axes they are on, the ones of the first group first.
    pub fn planes(&self, missing: &'a [Axis; 2]) -> Vec<PlotPlane<'a>> {
        let blanks = self.space.chart.blanks;
        let stacks = |group: &Group| match group.kind {
            GroupKind::BoxWhisker => self.box_ranges(group),
            _ => group.stacks(blanks),
        };
        self.space.planes(missing, stacks)
    }

    /// The scales of a plane for the size of its plot area.
    fn lay_out_plane(&self, plane: PlotPlane<'a>, plot: Size) -> LaidPlane<'a> {
        let (value_length, category_length) =
            if plane.is_swapped { (plot.width, plot.height) } else { (plot.height, plot.width) };
        let source = plane.source();
        let range = plane.widened(plane.value_range());
        let horizontal = plane.horizontal_source();
        let value = if plane.groups.iter().any(|(_, group, _)| group.kind == GroupKind::Funnel) {
            // The longest bar is as wide as the plot area.
            let half = range.map_or(0.5, |(_, high)| if high > 0.0 { high } else { 0.5 });
            Scale { kind: ScaleKind::Linear, minimum: -half, maximum: half, major: half, minor: half, is_reversed: false }
        } else {
            self.value_scale(plane.value, range, &source, plane.is_swapped, value_length, false)
        };
        let category = if plane.is_scatter {
            let range = plane.widened(plane.category_range());
            self.value_scale(plane.category, range, &horizontal, !plane.is_swapped, category_length, false)
        } else if let Some(dates) = plane.dates() {
            let look = self.axis_look(plane.category);
            let line = self.line_height(&look);
            let most = (category_length / (line * 1.2)).max(1.0) as usize;
            Scale::of_dates(plane.category, &dates, self.dates(), plane.is_between(), most)
        } else {
            let count = plane.groups.iter().map(|(_, group, _)| category_count(group)).max().unwrap_or(0);
            Scale::of_categories(Some(plane.category), count, plane.is_between())
        };
        let mut value_view = AxisView::new(plane.value, value, &category, plane.is_swapped);
        value_view.labels = self.value_labels(plane.value, &value, &source);
        let mut category_view = AxisView::new(plane.category, category, &value, !plane.is_swapped);
        category_view.labels = if plane.is_scatter {
            self.value_labels(plane.category, &category, &horizontal)
        } else if self.space.chart.plot.table.is_some() && !plane.is_swapped {
            Default::default()
        } else {
            self.category_labels(plane.category, &category, &source, !plane.is_swapped, category_length)
        };
        LaidPlane { plane, category: category_view, value: value_view }
    }

    /// The room that the titles of an axis need, and the titles.
    fn title_depths(&self, view: &AxisView<'_>, length: f64) -> Sides {
        let mut sides = Sides::default();
        let insets = Self::text_insets();
        let titles = [
            self.axis_title(view.axis, view.is_horizontal, length)
                .filter(|_| view.axis.title.as_ref().is_some_and(|title| !title.is_overlay)),
            self.unit_title(view.axis, view.is_horizontal, length),
        ];
        for (block, turn) in titles.into_iter().flatten() {
            let size = block.turned(turn);
            match (view.is_horizontal, view.labels_above) {
                (true, false) => sides.bottom += size.height + 2.0 * insets.height,
                (true, true) => sides.top += size.height + 2.0 * insets.height,
                (false, false) => sides.left += size.width + 2.0 * insets.width,
                (false, true) => sides.right += size.width + 2.0 * insets.width,
            }
        }
        sides
    }

    pub fn cartesian(&mut self, room: Rect) {
        // The axes outlive the canvas' borrows, as those of the part do.
        let missing: &'a [Axis; 2] = missing_axes();
        let layout = self.space.chart.plot.layout;
        let target = layout.map(|layout| (layout.is_inner, layout.apply(room, self.size)));
        let outer = match target {
            Some((false, area)) => area,
            _ => room,
        };
        let mut plot = match target {
            Some((true, area)) => area,
            _ => outer.deflate(4.0),
        };
        let mut planes = self.planes(missing);
        let mut laid: Vec<LaidPlane<'a>> = Vec::new();
        let mut table = None;
        for pass in 0..3 {
            if pass > 0 {
                planes = laid.drain(..).map(|plane| plane.plane).collect();
            }
            laid = planes.drain(..).map(|plane| self.lay_out_plane(plane, plot.size())).collect();
            table = laid
                .first()
                .filter(|plane| !plane.plane.is_swapped)
                .and_then(|first| self.data_table(&first.plane, &first.category.scale, plot.width));
            if matches!(target, Some((true, _))) {
                break;
            }
            let mut sides = Sides::default();
            let mut titles = Sides::default();
            for plane in &laid {
                sides.cover(plane.category.sides(plot.size()));
                sides.cover(plane.value.sides(plot.size()));
                titles.cover(self.title_depths(&plane.category, plot.width));
                titles.cover(self.title_depths(&plane.value, plot.height));
            }
            if let Some(table) = &table {
                sides.bottom += table.size().height;
                sides.left = sides.left.max(table.names_width());
            }
            if self.is_extended {
                // There is more air around the labels where no title is.
                let air = |side: f64, title: f64| if side > 0.0 && title == 0.0 { 8.0 } else { 0.0 };
                sides.left += air(sides.left, titles.left);
                sides.bottom += air(sides.bottom, titles.bottom);
            }
            sides.left += titles.left;
            sides.right += titles.right;
            sides.top += titles.top;
            sides.bottom += titles.bottom;
            let next = sides.within(outer);
            let is_settled = (next.width - plot.width).abs() < 0.5 && (next.height - plot.height).abs() < 0.5;
            plot = next;
            if is_settled {
                break;
            }
        }
        self.drawing.plot = plot;
        self.drawing.outer_plot = outer;
        let look = self.formats.object(&self.space.chart.plot.properties, Object::PlotArea);
        let mut scene = Scene::new();
        self.paint(&mut scene, &paths::rectangle(plot), plot, &look);
        self.add(Part::PlotArea, scene, Region::Rectangle(plot));
        for plane in &laid {
            self.grid(&plane.category, plot);
            self.grid(&plane.value, plot);
        }
        // Areas and bars are behind the axes, and lines over them.
        let is_form = |group: &Group| {
            matches!(
                group.kind,
                GroupKind::Bar { .. } | GroupKind::Area { .. } | GroupKind::Waterfall | GroupKind::Funnel | GroupKind::BoxWhisker
            )
        };
        for plane in &laid {
            for (index, group, stacks) in plane.plane.groups.iter().filter(|(_, group, _)| is_form(group)) {
                self.group(plane, *index, group, stacks, plot);
            }
        }
        for plane in &laid {
            self.axis_line(&plane.category, plot);
            self.axis_line(&plane.value, plot);
        }
        for plane in &laid {
            for (index, group, stacks) in plane.plane.groups.iter().filter(|(_, group, _)| !is_form(group)) {
                self.group(plane, *index, group, stacks, plot);
            }
        }
        for plane in &laid {
            for (index, group, stacks) in &plane.plane.groups {
                self.trends(plane, *index, group, stacks, plot);
            }
        }
        for plane in &laid {
            for (index, group, stacks) in &plane.plane.groups {
                self.group_labels(plane, *index, group, stacks, plot);
            }
        }
        for plane in &laid {
            for view in [&plane.category, &plane.value] {
                self.axis_texts(view, plot);
                let sides = view.sides(plot.size());
                let depth = match (view.is_horizontal, view.labels_above) {
                    (true, false) => sides.bottom,
                    (true, true) => sides.top,
                    (false, false) => sides.left,
                    (false, true) => sides.right,
                };
                let length = if view.is_horizontal { plot.width } else { plot.height };
                let mut depth = depth;
                if let Some(table) = table.as_ref().filter(|_| view.is_horizontal && !view.labels_above) {
                    depth = table.size().height;
                }
                if let Some(table) = table.as_ref().filter(|_| !view.is_horizontal && !view.labels_above) {
                    depth = depth.max(table.names_width());
                }
                let insets = Self::text_insets();
                if let Some(unit) = self.unit_title(view.axis, view.is_horizontal, length) {
                    let size = unit.0.turned(unit.1);
                    self.draw_unit(view, unit, depth, plot);
                    depth += if view.is_horizontal { size.height + 2.0 * insets.height } else { size.width + 2.0 * insets.width };
                }
                if let Some(title) = self.axis_title(view.axis, view.is_horizontal, length) {
                    self.draw_axis_title(view, title, depth, plot);
                }
            }
        }
        if let Some(table) = table {
            self.draw_table(&table, plot);
        }
    }

    fn group(&mut self, plane: &LaidPlane<'_>, index: usize, group: &Group, stacks: &[SeriesSpans], plot: Rect) {
        match &group.kind {
            GroupKind::Bar { .. } => self.bars(plane, index, group, stacks, plot),
            GroupKind::Area { .. } => self.areas(plane, index, group, stacks, plot),
            GroupKind::Line { has_markers, .. } => self.lines(plane, index, group, stacks, plot, *has_markers),
            GroupKind::Stock | GroupKind::Scatter => self.lines(plane, index, group, stacks, plot, true),
            GroupKind::Bubble { .. } => self.bubbles(plane, index, group, plot),
            GroupKind::Waterfall | GroupKind::Funnel => self.bars(plane, index, group, stacks, plot),
            GroupKind::BoxWhisker => self.box_plots(plane, index, group, plot),
            _ => {}
        }
    }

    /// The color variation of a point, or of its series when they all have one color.
    fn variation_of(&self, group: usize, series: &Series, point: usize) -> Variation {
        if self.space.chart.plot.groups[group].kind == GroupKind::Waterfall {
            return Variation { index: waterfall_class(series, point), count: 3 };
        }
        if self.varies(group) {
            Variation { index: point, count: self.point_count(series) }
        } else {
            self.variation(series)
        }
    }

    /// The look of a bar, which negative values can turn around.
    pub fn bar_look(&self, group: usize, series: &Series, point: usize, value: f64) -> Appearance {
        let variation = self.variation_of(group, series, point);
        let mut look = self.filled_look(series, Some(point), variation);
        let inverts = series.point(point).and_then(|point| point.inverts_negative).unwrap_or(series.inverts_negative);
        let has_own_fill = series.point(point).is_some_and(|point| point.properties.fill.is_some());
        if value < 0.0 && inverts && !has_own_fill {
            look.fill = Some(Styled {
                value: series
                    .inverted
                    .as_deref()
                    .cloned()
                    .unwrap_or_else(|| Fill::Solid(ferroui_drawingml::color::DrawingColor::rgb(0xFF_FFFF))),
                placeholder: None,
            });
        }
        look
    }

    /// The rectangles of the bars of a group by series and point.
    fn bar_areas(&self, plane: &LaidPlane<'_>, group: &Group, stacks: &[SeriesSpans], plot: Rect) -> Vec<Vec<Option<Rect>>> {
        let is_stacked = group.grouping().is_some_and(Grouping::is_stacked);
        let has_starts = is_stacked || group.has_starts();
        let count = if is_stacked { 1 } else { group.series.len().max(1) } as f64;
        // A bar is one part wide, its neighbor starts after one part less the overlap.
        let step = 1.0 - if is_stacked { 1.0 } else { group.overlap / 100.0 };
        // The gap of the newer kinds is a part of all bars of a category.
        let gap = group.gap_width / 100.0 * if group.has_starts() { count } else { 1.0 };
        let parts = 1.0 + (count - 1.0) * step + gap;
        let width = 1.0 / parts;
        let base = plane.value.scale.base();
        let clamp = |value: f64| plane.value.scale.clamp(value);
        group
            .series
            .iter()
            .zip(stacks)
            .enumerate()
            .map(|(position, (series, stack))| {
                let offset = if is_stacked { 0.0 } else { position as f64 * step };
                let start = -0.5 + (gap / 2.0 + offset) * width;
                stack
                    .spans
                    .iter()
                    .enumerate()
                    .map(|(point, span)| {
                        let (from, to) = (*span)?;
                        let center = plane.number(series, point)?;
                        let from = if has_starts { from } else { base };
                        let a = plane.point(center + start, clamp(from), plot);
                        let b = plane.point(center + start + width, clamp(to), plot);
                        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                        Some(Rect::new(x, y, (a.x - b.x).abs(), (a.y - b.y).abs()))
                    })
                    .collect()
            })
            .collect()
    }

    fn bars(&mut self, plane: &LaidPlane<'_>, index: usize, group: &Group, stacks: &[SeriesSpans], plot: Rect) {
        let areas = self.bar_areas(plane, group, stacks, plot);
        if let Some(lines) = &group.series_lines {
            // From the end of each part to the one of the next category.
            let look = self.formats.object(lines, Object::Line);
            let is_waterfall = group.kind == GroupKind::Waterfall;
            let segments = areas.iter().zip(stacks).flat_map(|(areas, stack)| {
                areas.windows(2).zip(&stack.spans).filter_map(move |(pair, span)| {
                    let (a, b) = (pair[0]?, pair[1]?);
                    Some(if is_waterfall {
                        // On the height of the sum so far.
                        let y = plane.point(1.0, plane.value.scale.clamp(span.as_ref()?.1), plot).y;
                        (Point::new(a.right(), y), Point::new(b.x, y))
                    } else if plane.plane.is_swapped {
                        (Point::new(a.right(), a.y), Point::new(b.right(), b.bottom()))
                    } else {
                        (Point::new(a.right(), a.y), Point::new(b.x, b.y))
                    })
                })
            });
            let mut scene = Scene::new();
            self.line(&mut scene, &paths::segments(segments), &look);
            self.add(Part::SeriesLines(index), scene, Region::None);
        }
        for (position, (series, areas)) in group.series.iter().zip(&areas).enumerate() {
            for (point, area) in areas.iter().enumerate() {
                let Some(area) = area else { continue };
                let value = series.values.values.get(point).copied().flatten().unwrap_or(0.0);
                let look = self.bar_look(index, series, point, value);
                let mut scene = Scene::new();
                if area.width > 0.0 && area.height > 0.0 {
                    self.paint(&mut scene, &paths::rectangle(*area), *area, &look);
                }
                self.add(Part::Point { group: index, series: position, point }, scene, Region::Rectangle(*area));
            }
        }
    }

    /// From the least to the greatest value of each box.
    fn box_ranges(&self, group: &Group) -> Vec<SeriesSpans> {
        let spans = |(series, boxes): (&Series, &Vec<Option<super::statistics::Spread>>)| {
            let has_outliers = series.layout().has_outliers;
            SeriesSpans { spans: boxes.iter().map(|one| one.as_ref().map(|one| one.range(has_outliers))).collect() }
        };
        group.series.iter().zip(self.boxes).map(spans).collect()
    }

    /// The boxes and whiskers of each series beside each other.
    fn box_plots(&mut self, plane: &LaidPlane<'_>, index: usize, group: &Group, plot: Rect) {
        let boxes = self.boxes;
        let count = group.series.len().max(1) as f64;
        let width = 1.0 / (1.0 + group.gap_width / 100.0) / count;
        let scale = plane.value.scale;
        for (position, (series, boxes)) in group.series.iter().zip(boxes).enumerate() {
            let part = Part::Series { group: index, series: position };
            let layout = series.layout();
            let variation = self.variation(series);
            let mut look = self.filled_look(series, None, variation);
            if series.properties.line.is_none() {
                let color = match look.fill.as_ref().map(|fill| &fill.value) {
                    Some(Fill::Solid(color)) => color.clone(),
                    _ => self.formats.series_color(variation),
                };
                let line = Line::solid(color.with(TransformKind::LuminanceModulation, 80_000), Line::DEFAULT_WIDTH);
                let placeholder = look.fill.as_ref().and_then(|fill| fill.placeholder);
                look.line = Some(Styled { value: line, placeholder });
            }
            // The points have the color of the lines.
            let dots = Appearance {
                fill: look
                    .line
                    .as_ref()
                    .and_then(|line| Some(Styled { value: line.value.fill.clone()?, placeholder: line.placeholder })),
                line: None,
                ..Appearance::default()
            };
            let offset = (position as f64 - (count - 1.0) / 2.0) * width;
            let mut means = Vec::new();
            for (category, spread) in boxes.iter().enumerate() {
                let Some(spread) = spread else { continue };
                let number = (category + 1) as f64 + offset;
                let at = |value: f64| plane.point(number, scale.clamp(value), plot);
                let (top, bottom) = (at(spread.third_quartile), at(spread.first_quartile));
                let slot = (plane.point(number + width / 2.0, scale.base(), plot).x - top.x).abs() * 2.0;
                // A little air between the boxes.
                let half = (slot - (slot * 0.1).min(3.0)).max(1.0) / 2.0;
                let (y, height) = (top.y.min(bottom.y), (top.y - bottom.y).abs());
                let area = Rect::new(top.x - half, y, 2.0 * half, height);
                let cap = half * 0.3;
                let mut lines = Vec::new();
                for (from, to) in [(top, at(spread.high)), (bottom, at(spread.low))] {
                    if (from.y - to.y).abs() > 0.1 {
                        lines.push((from, to));
                        lines.push((Point::new(to.x - cap, to.y), Point::new(to.x + cap, to.y)));
                    }
                }
                let mut scene = Scene::new();
                self.line(&mut scene, &paths::segments(lines), &look);
                self.paint(&mut scene, &paths::rectangle(area), area, &look);
                let median = at(spread.median).y;
                self.line(&mut scene, &paths::segments([(Point::new(area.x, median), Point::new(area.right(), median))]), &look);
                let mean = at(spread.mean);
                if layout.has_mean_markers {
                    let size = (half * 0.45).clamp(3.0, 9.0);
                    self.draw_symbol(&mut scene, MarkerSymbol::Cross, mean, size, &look);
                }
                means.push(mean);
                let outliers = spread.outliers.iter().filter(|_| layout.has_outliers);
                let inner = spread.inner.iter().filter(|_| layout.has_inner_points);
                for value in outliers.chain(inner) {
                    self.draw_symbol(&mut scene, MarkerSymbol::Circle, at(*value), 5.0, &dots);
                }
                let (low, high) = (at(spread.low).y, at(spread.high).y);
                let whole = Rect::new(area.x, low.min(high), area.width, (low - high).abs());
                self.add(part, scene, Region::Rectangle(whole));
                if self.labels_of(index, series).is_some() {
                    self.box_labels(index, position, series, category, spread, &at, half);
                }
            }
            if layout.has_mean_line && means.len() > 1 {
                let mut scene = Scene::new();
                self.line(&mut scene, &paths::polyline(&means, false), &look);
                self.add(part, scene, Region::Line(means));
            }
        }
    }

    /// The numbers beside a box.
    #[allow(clippy::too_many_arguments)]
    fn box_labels(
        &mut self,
        group: usize,
        position: usize,
        series: &Series,
        category: usize,
        spread: &super::statistics::Spread,
        at: &dyn Fn(f64) -> Point,
        half: f64,
    ) {
        let all = [spread.low, spread.first_quartile, spread.median, spread.third_quartile, spread.high];
        let mut last: Option<Rect> = None;
        for value in all.into_iter().chain(spread.outliers.iter().copied()) {
            let data = PointValue { value, format: series.values.format.as_deref(), percent: None, size: None };
            let Some(text) = self.point_text(group, series, category, &data, None) else { continue };
            let area = text.place(Anchor::Point { at: at(value), radius: half }, LabelPosition::Right);
            // Numbers that are close to each other would cover each other.
            if last.is_some_and(|last| last.deflate(2.0).intersects(area)) {
                continue;
            }
            last = Some(area);
            self.draw_label(Part::Label { group, series: position, point: category }, &text, area);
        }
    }

    /// The points of a series in runs without gaps, with their places.
    fn runs(
        &self,
        plane: &LaidPlane<'_>,
        series: &Series,
        stack: &SeriesSpans,
        plot: Rect,
        blanks: BlankCells,
    ) -> Vec<Vec<(usize, Point)>> {
        let mut runs: Vec<Vec<(usize, Point)>> = vec![Vec::new()];
        for (index, span) in stack.spans.iter().enumerate() {
            let number = plane.number(series, index);
            let is_shown = |value: f64| !matches!(plane.value.scale.kind, ScaleKind::Logarithmic(_)) || value > 0.0;
            match (span, number) {
                (Some((_, value)), Some(number)) if is_shown(*value) => {
                    if let Some(run) = runs.last_mut() {
                        run.push((index, plane.point(number, *value, plot)));
                    }
                }
                _ if blanks == BlankCells::Span => {}
                _ => runs.push(Vec::new()),
            }
        }
        runs.retain(|run| !run.is_empty());
        runs
    }

    fn areas(&mut self, plane: &LaidPlane<'_>, index: usize, group: &Group, stacks: &[SeriesSpans], plot: Rect) {
        let is_stacked = group.grouping().is_some_and(Grouping::is_stacked);
        let base = plane.value.scale.base();
        let clamp = |value: f64| plane.value.scale.clamp(value);
        // Areas that are not stacked cover those of the series before them.
        for (position, (series, stack)) in group.series.iter().zip(stacks).enumerate() {
            let mut points: Vec<(f64, f64, f64)> = stack
                .spans
                .iter()
                .enumerate()
                .filter_map(|(point, span)| {
                    let (from, to) = (*span)?;
                    Some((plane.number(series, point)?, if is_stacked { from } else { base }, to))
                })
                .collect();
            if matches!(plane.category.scale.kind, ScaleKind::Date { .. }) {
                points.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
            if points.is_empty() {
                continue;
            }
            let top = points.iter().map(|(number, _, to)| plane.point(*number, clamp(*to), plot));
            let bottom = points.iter().rev().map(|(number, from, _)| plane.point(*number, clamp(*from), plot));
            let outline: Vec<Point> = top.chain(bottom).collect();
            let path = paths::polyline(&outline, true);
            let bounds = path.bounds().unwrap_or(plot);
            let look = self.filled_look(series, None, self.variation(series));
            let mut scene = Scene::new();
            self.paint(&mut scene, &path, bounds, &look);
            self.add(Part::Series { group: index, series: position }, scene, Region::Polygon(outline));
        }
        self.drop_lines(plane, index, group, stacks, plot);
    }

    fn drop_lines(&mut self, plane: &LaidPlane<'_>, index: usize, group: &Group, stacks: &[SeriesSpans], plot: Rect) {
        let Some(properties) = &group.drop_lines else { return };
        let Some(first) = group.series.first() else { return };
        let base = plane.value.scale.base();
        let count = stacks.iter().map(|stack| stack.spans.len()).max().unwrap_or(0);
        let lines = (0..count).filter_map(|point| {
            let (_, high) = range_of(stacks.iter().filter_map(|stack| Some(stack.spans.get(point)?.as_ref()?.1)))?;
            let number = plane.number(first, point)?;
            Some((plane.point(number, plane.value.scale.clamp(high), plot), plane.point(number, base, plot)))
        });
        let look = self.formats.object(properties, Object::Line);
        let mut scene = Scene::new();
        self.line(&mut scene, &paths::segments(lines), &look);
        self.add(Part::DropLines(index), scene, Region::None);
    }

    /// The lines from the highest to the lowest value and the bars from the first to the last
    /// series, for each category.
    fn ranges(&mut self, plane: &LaidPlane<'_>, index: usize, group: &Group, stacks: &[SeriesSpans], plot: Rect) {
        let Some(first) = group.series.first() else { return };
        let count = stacks.iter().map(|stack| stack.spans.len()).max().unwrap_or(0);
        let value = |stack: &SeriesSpans, point: usize| Some(stack.spans.get(point)?.as_ref()?.1);
        let scale = plane.value.scale;
        if let Some(properties) = &group.high_low_lines {
            let lines: Vec<(Point, Point)> = (0..count)
                .filter_map(|point| {
                    let (low, high) = range_of(stacks.iter().filter_map(|stack| value(stack, point)))?;
                    let number = plane.number(first, point)?;
                    Some((plane.point(number, scale.clamp(high), plot), plane.point(number, scale.clamp(low), plot)))
                })
                .collect();
            let look = self.formats.object(properties, Object::Line);
            let mut scene = Scene::new();
            self.line(&mut scene, &paths::segments(lines.iter().copied()), &look);
            self.add(Part::HighLowLines(index), scene, Region::None);
            for (from, to) in lines {
                self.add(Part::HighLowLines(index), Scene::new(), Region::Line(vec![from, to]));
            }
        }
        let (Some(UpDownBars { gap_width, up, down }), [open, .., close]) = (&group.up_down_bars, stacks) else {
            return;
        };
        let half = 0.5 / (1.0 + gap_width / 100.0);
        let default = Default::default();
        let up = self.formats.object(up.as_ref().unwrap_or(&default), Object::UpBar);
        let down = self.formats.object(down.as_ref().unwrap_or(&default), Object::DownBar);
        for point in 0..count {
            let (Some(open), Some(close)) = (value(open, point), value(close, point)) else { continue };
            let Some(number) = plane.number(first, point) else { continue };
            let a = plane.point(number - half, scale.clamp(open), plot);
            let b = plane.point(number + half, scale.clamp(close), plot);
            let area = Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs());
            let is_up = close >= open;
            let mut scene = Scene::new();
            self.paint(&mut scene, &paths::rectangle(area), area, if is_up { &up } else { &down });
            let part = if is_up { Part::UpBars(index) } else { Part::DownBars(index) };
            self.add(part, scene, Region::Rectangle(area));
        }
    }

    fn lines(
        &mut self,
        plane: &LaidPlane<'_>,
        index: usize,
        group: &Group,
        stacks: &[SeriesSpans],
        plot: Rect,
        has_markers: bool,
    ) {
        self.drop_lines(plane, index, group, stacks, plot);
        self.ranges(plane, index, group, stacks, plot);
        let clip = paths::rectangle(plot.inflate(1.0)).to_geometry(self.painter.render);
        for (position, (series, stack)) in group.series.iter().zip(stacks).enumerate() {
            let runs = self.runs(plane, series, stack, plot, self.space.chart.blanks);
            let variation = self.variation(series);
            let look = self.line_look(series, None, variation);
            let places: Vec<Vec<Point>> = runs.iter().map(|run| run.iter().map(|(_, at)| *at).collect()).collect();
            let has_own_points = series.points.iter().any(|point| point.properties.line.is_some()) || self.varies(index);
            let mut lines = Scene::new();
            if !has_own_points {
                self.line(&mut lines, &paths::through(&places, series.is_smooth), &look);
            } else {
                // The format of a point is the one of the line that leads to it.
                for run in &runs {
                    let points: Vec<Point> = run.iter().map(|(_, at)| *at).collect();
                    let curves: Vec<PathCommand> = if series.is_smooth {
                        paths::curve(&points).collect()
                    } else {
                        points[1..].iter().map(|at| PathCommand::LineTo(*at)).collect()
                    };
                    for (step, command) in curves.into_iter().enumerate() {
                        let point = run[step + 1].0;
                        let look = self.line_look(series, Some(point), self.variation_of(index, series, point));
                        let path = paths::path(vec![PathCommand::MoveTo(points[step]), command]);
                        self.line(&mut lines, &path, &look);
                    }
                }
            }
            // A part of the line may be beyond the ends of the axes.
            let mut scene = Scene::new();
            if places.iter().flatten().all(|at| plot.inflate(1.0).contains(*at)) {
                scene.append(&lines);
            } else {
                scene.group(ferroui_drawingml::drawing::Group {
                    clip: Some(std::sync::Arc::clone(&clip)),
                    content: std::rc::Rc::new(lines),
                    ..Default::default()
                });
            }
            let part = Part::Series { group: index, series: position };
            let mut runs_of_places = places.into_iter();
            self.add(part, scene, runs_of_places.next().map_or(Region::None, Region::Line));
            for run in runs_of_places {
                self.add(part, Scene::new(), Region::Line(run));
            }
            for (point, at) in runs.into_iter().flatten() {
                if !plot.inflate(1.0).contains(at) {
                    continue;
                }
                let variation = self.variation_of(index, series, point);
                let mut scene = Scene::new();
                let mut reach = 4.0;
                if let Some((symbol, size, look)) = self.marker(series, Some(point), variation, has_markers) {
                    self.draw_symbol(&mut scene, symbol, at, size, &look);
                    reach = size / 2.0;
                }
                let area = Rect::new(at.x - reach, at.y - reach, 2.0 * reach, 2.0 * reach);
                self.add(Part::Point { group: index, series: position, point }, scene, Region::Rectangle(area));
            }
        }
    }

    /// The radius of a bubble in pixels for each point of a series.
    fn bubble_radii(&self, group: &Group, series: &Series, plot: Rect) -> Vec<f64> {
        let GroupKind::Bubble { scale, size_is_width, .. } = group.kind else { return Vec::new() };
        let all = self.space.chart.plot.groups.iter().flat_map(|group| &group.series);
        let sizes = all.filter_map(|series| series.sizes.as_ref()).flat_map(|sizes| &sizes.values);
        let largest = range_of(sizes.copied().flatten().map(f64::abs)).map_or(1.0, |(_, high)| high.max(1e-300));
        // The largest bubble has a quarter of the plot area.
        let most = plot.width.min(plot.height) / 8.0 * scale / 100.0;
        (0..series.values.values.len())
            .map(|point| {
                let size = match &series.sizes {
                    Some(sizes) => sizes.values.get(point).copied().flatten().unwrap_or(0.0).abs(),
                    None => largest,
                };
                let part = size / largest;
                most * if size_is_width { part } else { part.sqrt() }
            })
            .collect()
    }

    fn bubbles(&mut self, plane: &LaidPlane<'_>, index: usize, group: &Group, plot: Rect) {
        let GroupKind::Bubble { shows_negative, .. } = group.kind else { return };
        for (position, series) in group.series.iter().enumerate() {
            let radii = self.bubble_radii(group, series, plot);
            for (point, radius) in radii.into_iter().enumerate() {
                let size = series.sizes.as_ref().and_then(|sizes| sizes.values.get(point).copied().flatten());
                let is_negative = size.is_some_and(|size| size < 0.0);
                let value = series.values.values.get(point).copied().flatten();
                let (Some(value), Some(number)) = (value, plane.number(series, point)) else { continue };
                if radius <= 0.0 || (is_negative && !shows_negative) {
                    continue;
                }
                let center = plane.point(number, value, plot);
                if !plot.inflate(1.0).contains(center) {
                    continue;
                }
                let area = Rect::new(center.x - radius, center.y - radius, 2.0 * radius, 2.0 * radius);
                let look = self.bar_look(index, series, point, if is_negative { -1.0 } else { 1.0 });
                let mut scene = Scene::new();
                self.paint(&mut scene, &paths::ellipse(center, (radius, radius)), area, &look);
                let corners: Vec<Point> = (0..24)
                    .map(|step| paths::on_ellipse(center, (radius, radius), f64::from(step) * std::f64::consts::TAU / 24.0))
                    .collect();
                self.add(Part::Point { group: index, series: position, point }, scene, Region::Polygon(corners));
            }
        }
    }

    /// The points of a series as numbers of the two axes.
    fn numbers(&self, plane: &LaidPlane<'_>, series: &Series, stack: &SeriesSpans) -> Vec<(f64, f64)> {
        let point = |(index, span): (usize, &Option<(f64, f64)>)| Some((plane.number(series, index)?, span.as_ref()?.1));
        stack.spans.iter().enumerate().filter_map(point).collect()
    }

    fn trends(&mut self, plane: &LaidPlane<'_>, index: usize, group: &Group, stacks: &[SeriesSpans], plot: Rect) {
        let clip = paths::rectangle(plot).to_geometry(self.painter.render);
        let areas = matches!(group.kind, GroupKind::Bar { .. }).then(|| self.bar_areas(plane, group, stacks, plot));
        for (position, (series, stack)) in group.series.iter().zip(stacks).enumerate() {
            // The middle of a bar in the cluster is where its error bar is.
            let center = |point: usize, at: Point| match areas.as_ref().and_then(|areas| areas[position].get(point)?.as_ref()) {
                Some(area) if plane.plane.is_swapped => Point::new(at.x, area.center().y),
                Some(area) => Point::new(area.center().x, at.y),
                None => at,
            };
            for (place, bars) in series.error_bars.iter().enumerate() {
                let look = self.formats.object(&bars.properties, Object::Line);
                let horizontal = match &series.categories {
                    Some(Categories::Numbers(numbers)) => numbers.values.clone(),
                    _ => Vec::new(),
                };
                let along_category = bars.is_horizontal && plane.plane.is_scatter;
                let values = if along_category { &horizontal } else { &series.values.values };
                let mut lines = Vec::new();
                for (point, (minus, plus)) in error_amounts(bars, values).into_iter().enumerate() {
                    let Some((_, value)) = stack.spans.get(point).copied().flatten() else { continue };
                    let Some(number) = plane.number(series, point) else { continue };
                    let clamp = |value: f64| plane.value.scale.clamp(value);
                    for amount in [-minus, plus].into_iter().filter(|amount| *amount != 0.0) {
                        let from = center(point, plane.point(number, clamp(value), plot));
                        let to = if along_category {
                            plane.point(plane.category.scale.clamp(number + amount), clamp(value), plot)
                        } else {
                            center(point, plane.point(number, clamp(value + amount), plot))
                        };
                        lines.push((from, to));
                        if !bars.has_no_cap {
                            let is_upright = (from.x - to.x).abs() < (from.y - to.y).abs();
                            let (dx, dy) = if is_upright { (4.0, 0.0) } else { (0.0, 4.0) };
                            lines.push((Point::new(to.x - dx, to.y - dy), Point::new(to.x + dx, to.y + dy)));
                        }
                    }
                }
                let mut scene = Scene::new();
                self.line(&mut scene, &paths::segments(lines.iter().copied()), &look);
                let part = Part::ErrorBars { group: index, series: position, index: place };
                self.add(part, scene, Region::None);
                for (from, to) in lines {
                    self.add(part, Scene::new(), Region::Line(vec![from, to]));
                }
            }
            for (place, line) in series.trendlines.iter().enumerate() {
                let points = self.numbers(plane, series, stack);
                let Some(fitted) = fit(line, &points) else { continue };
                let Some((low, high)) = range_of(points.iter().map(|(x, _)| *x)) else { continue };
                let curve: Vec<Point> = match &fitted {
                    Fit::Average(points) => points.iter().map(|(x, y)| plane.point(*x, *y, plot)).collect(),
                    fitted => {
                        let (from, to) = (low - line.backward, high + line.forward);
                        let steps = if matches!(fitted, Fit::Polynomial(factors) if factors.len() == 2) { 1 } else { 64 };
                        (0..=steps)
                            .map(|step| from + (to - from) * f64::from(step) / f64::from(steps))
                            .map(|x| (x, fitted.at(x)))
                            .filter(|(_, y)| y.is_finite())
                            .map(|(x, y)| plane.point(x, y, plot))
                            .collect()
                    }
                };
                let mut look = self.formats.object(&line.properties, Object::Line);
                if let Some(line) = look.line.as_mut().filter(|_| line.properties.line.is_none()) {
                    line.value.width = Some(19_050);
                }
                let mut content = Scene::new();
                self.line(&mut content, &paths::polyline(&curve, false), &look);
                let mut scene = Scene::new();
                scene.group(ferroui_drawingml::drawing::Group {
                    clip: Some(std::sync::Arc::clone(&clip)),
                    content: std::rc::Rc::new(content),
                    ..Default::default()
                });
                let end = curve.last().copied().unwrap_or_default();
                self.add(Part::Trendline { group: index, series: position, index: place }, scene, Region::Line(curve));
                let text = self.trendline_text(line, &fitted, &points);
                if !text.is_empty() {
                    let default = Default::default();
                    let title = line.label.as_ref().unwrap_or(&default);
                    let look = self.base.with(title.text_properties.as_deref());
                    let block = match &title.text {
                        Some(text) => self.chart_text(text, &look, None, &|_| None),
                        None => self.plain_block(&text, &look, None),
                    };
                    let size = Size::new(block.size.width + 8.0, block.size.height + 4.0);
                    let x = (end.x - size.width).clamp(plot.x, (plot.right() - size.width).max(plot.x));
                    let y = (end.y - size.height - 4.0).clamp(plot.y, (plot.bottom() - size.height).max(plot.y));
                    let automatic = Rect::new(x, y, size.width, size.height);
                    let area = title.layout.map_or(automatic, |layout| layout.apply(automatic, self.size));
                    let part = Part::TrendlineLabel { group: index, series: position, index: place };
                    self.draw_title(part, title, &block, 0.0, area);
                }
            }
        }
    }

    fn group_labels(&mut self, plane: &LaidPlane<'_>, index: usize, group: &Group, stacks: &[SeriesSpans], plot: Rect) {
        if group.series.iter().all(|series| self.labels_of(index, series).is_none()) {
            return;
        }
        if group.kind == GroupKind::BoxWhisker {
            return;
        }
        let has_bars = matches!(group.kind, GroupKind::Bar { .. } | GroupKind::Waterfall | GroupKind::Funnel);
        let areas = has_bars.then(|| self.bar_areas(plane, group, stacks, plot));
        let is_stacked = group.grouping().is_some_and(Grouping::is_stacked);
        for (position, (series, stack)) in group.series.iter().zip(stacks).enumerate() {
            if self.labels_of(index, series).is_none() {
                continue;
            }
            let radii = self.bubble_radii(group, series, plot);
            for (point, span) in stack.spans.iter().enumerate() {
                let (Some((start, end)), Some(value)) = (span, series.values.values.get(point).copied().flatten()) else {
                    continue;
                };
                let Some(number) = plane.number(series, point) else { continue };
                let at = plane.point(number, *end, plot);
                let size = series.sizes.as_ref().and_then(|sizes| sizes.values.get(point).copied().flatten());
                let data = PointValue { value, format: series.values.format_of(point).map(|code| &**code), percent: None, size };
                let (anchor, default) = match (&group.kind, &areas) {
                    (kind, Some(areas)) => {
                        let Some(area) = areas[position].get(point).copied().flatten() else { continue };
                        let is_centered = is_stacked || *kind == GroupKind::Funnel;
                        let default = if is_centered { LabelPosition::Center } else { LabelPosition::OutsideEnd };
                        let is_below = (*end < *start) != plane.value.scale.is_reversed;
                        (Anchor::Bar { area, is_horizontal: plane.plane.is_swapped, is_below }, default)
                    }
                    (GroupKind::Area { .. }, _) => {
                        let low = plane.point(number, if is_stacked { *start } else { plane.value.scale.base() }, plot);
                        let middle = Point::new((at.x + low.x) / 2.0, (at.y + low.y) / 2.0);
                        (Anchor::Point { at: middle, radius: 0.0 }, LabelPosition::Center)
                    }
                    (GroupKind::Bubble { .. }, _) => {
                        (Anchor::Point { at, radius: radii.get(point).copied().unwrap_or(0.0) }, LabelPosition::Right)
                    }
                    _ => {
                        let marker = self.marker(series, Some(point), self.variation(series), true);
                        let radius = marker.map_or(1.0, |(_, size, _)| size / 2.0);
                        (Anchor::Point { at, radius }, LabelPosition::Right)
                    }
                };
                if !plot.inflate(1.0).contains(at) && areas.is_none() {
                    continue;
                }
                let Some(text) = self.point_text(index, series, point, &data, None) else { continue };
                let area = text.place(anchor, default);
                let drawn = self.draw_label(Part::Label { group: index, series: position, point }, &text, area);
                let leader = self.labels_of(index, series).and_then(|labels| labels.leader_lines.clone());
                if let Some(leader) = leader.filter(|_| f64::hypot(drawn.x - area.x, drawn.y - area.y) > 12.0) {
                    let look = self.formats.object(&leader, Object::Line);
                    let mut scene = Scene::new();
                    let middle = drawn.center();
                    let from = Point::new(middle.x, if middle.y < at.y { drawn.bottom() } else { drawn.y });
                    self.line(&mut scene, &paths::segments([(from, at)]), &look);
                    self.add(Part::Label { group: index, series: position, point }, scene, Region::None);
                }
            }
        }
    }
}

/// Axes for charts that have none.
pub(crate) fn missing_axes() -> &'static [Axis; 2] {
    static AXES: std::sync::OnceLock<[Axis; 2]> = std::sync::OnceLock::new();
    AXES.get_or_init(|| [missing_axis(AxisKind::Category), missing_axis(AxisKind::Value)])
}
