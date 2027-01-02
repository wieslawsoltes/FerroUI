//! The small charts in cells.

use super::Tile;
use crate::canvas::Canvas;
use crate::layout::PIXELS_PER_POINT;
use crate::shapes::Outline;
use ferroui_geometry::{Point, Rect};
use ferroui_rendering_contracts::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_rendering_contracts::media::{IImmutableBrush, IPen, PenLineCap, PenLineJoin};
use ferroui_spreadsheet_core::drawing::{EmptyCells, Sparkline, SparklineGroup, SparklineKind, SparklineLimit};
use ferroui_spreadsheet_core::formula::Reference;
use ferroui_spreadsheet_core::{CellValue, Color, Workbook};
use std::rc::Rc;
use std::sync::Arc;

/// The values of a reference in the order of its cells; `None` for a cell without a number.
fn values(workbook: &Workbook, home: &ferroui_spreadsheet_core::Worksheet, reference: &Reference, with_hidden: bool) -> Vec<Option<f64>> {
    let Some((sheet, range)) = workbook.range_of(reference, home.id) else { return Vec::new() };
    let Some(sheet) = workbook.sheet(sheet) else { return Vec::new() };
    let is_hidden = |axis: &ferroui_spreadsheet_core::worksheet::Axis, index: u32| !with_hidden && axis.size(index) == 0.0;
    let range = match sheet.cells.used_range_in(range) {
        // A whole column has a million cells; those behind the last one with a value do not count.
        Some(used) if range.cell_count() > 10_000 => ferroui_spreadsheet_core::RangeRef { end: used.end, ..range },
        None if range.cell_count() > 10_000 => return Vec::new(),
        _ => range,
    };
    range
        .cells()
        .filter(|cell| !is_hidden(&sheet.rows, cell.row) && !is_hidden(&sheet.columns, cell.column))
        .map(|cell| match sheet.cells.value(cell) {
            CellValue::Number(number) if number.is_finite() => Some(number),
            // A text counts as zero, as in charts.
            CellValue::Text(_) | CellValue::Boolean(_) => Some(0.0),
            _ => None,
        })
        .collect()
}

/// The lowest and the highest value.
fn bounds(values: impl IntoIterator<Item = f64>) -> Option<(f64, f64)> {
    values.into_iter().fold(None, |bounds, value| {
        Some(bounds.map_or((value, value), |(low, high): (f64, f64)| (low.min(value), high.max(value))))
    })
}

impl Tile<'_> {
    pub(super) fn draw_sparklines(&self, canvas: &mut dyn Canvas) {
        for line in self.painter.sheet.sparklines.iter() {
            let range = self.painter.sheet.merge_at(line.cell).unwrap_or(ferroui_spreadsheet_core::RangeRef::cell(line.cell));
            if !range.intersects(&self.range) {
                continue;
            }
            let [left, top, right, bottom] = self.painter.layout.pixels(range);
            let pad = (2.0 * self.painter.layout.scale.pixels()).round() as i64;
            let area = [left + pad, top + pad, right - self.grid - pad, bottom - self.grid - pad];
            let Some(visible) = self.space.cut(area) else { continue };
            let Some(source) = &line.source else { continue };
            let values = values(self.painter.workbook, self.painter.sheet, source, line.group.show_hidden_cells);
            let is_cut = visible != area;
            if is_cut {
                canvas.push_clip(self.space.rect(visible));
            }
            self.draw_sparkline(canvas, line, values, self.space.rect(area));
            if is_cut {
                canvas.pop();
            }
        }
    }

    /// The limits of the axis of a sparkline.
    fn limits(&self, line: &Sparkline, own: (f64, f64)) -> (f64, f64) {
        let group = &line.group;
        let needs_group = group.minimum == SparklineLimit::Group || group.maximum == SparklineLimit::Group;
        let all = if needs_group {
            let lines = self.painter.sheet.sparklines.iter().filter(|other| Arc::ptr_eq(&other.group, group));
            let sources = lines.filter_map(|other| other.source.as_ref());
            let values = sources.flat_map(|source| values(self.painter.workbook, self.painter.sheet, source, group.show_hidden_cells));
            bounds(values.flatten()).unwrap_or(own)
        } else {
            own
        };
        let pick = |limit: SparklineLimit, own: f64, all: f64| match limit {
            SparklineLimit::Individual => own,
            SparklineLimit::Group => all,
            SparklineLimit::Custom(value) => value,
        };
        (pick(group.minimum, own.0, all.0), pick(group.maximum, own.1, all.1))
    }

    fn draw_sparkline(&self, canvas: &mut dyn Canvas, line: &Sparkline, mut values: Vec<Option<f64>>, area: Rect) {
        let group = &*line.group;
        if group.empty_cells == EmptyCells::Zero || (group.empty_cells == EmptyCells::Gap && group.kind != SparklineKind::Line) {
            for value in values.iter_mut().filter(|value| value.is_none()) {
                *value = Some(0.0);
            }
        }
        let Some(own) = bounds(values.iter().flatten().copied()) else { return };
        if area.width <= 0.0 || area.height <= 0.0 {
            return;
        }
        // Where along the axis each value is, from 0 to 1, and how many places there are.
        let count = values.len();
        let places = self.date_places(group, count);
        let is_from_right = group.right_to_left != self.space.is_mirrored;
        let (low, high) = self.limits(line, own);
        let cache = self.painter.cache;
        let color = |color: Color| cache.brush(cache.color(color, cache.colors().ink));
        let special = |index: usize, value: f64| {
            let first = values.iter().position(Option::is_some);
            let last = values.iter().rposition(Option::is_some);
            // The marks in the order of their rank.
            [
                (group.show_high && value == own.1, group.high_color),
                (group.show_low && value == own.0, group.low_color),
                (group.show_first && Some(index) == first, group.first_color),
                (group.show_last && Some(index) == last, group.last_color),
                (group.show_negative && value < 0.0, group.negative_color),
            ]
            .into_iter()
            .find_map(|(is_shown, color)| is_shown.then_some(color))
        };
        let axis_line = |canvas: &mut dyn Canvas, y: f64| {
            let thickness = self.grid as f64 * self.space.unit;
            let y = (y / self.space.unit).floor() * self.space.unit;
            canvas.fill(&color(group.axis_color), Rect::new(area.x, y, area.width, thickness));
        };
        let share = |index: usize| places.as_ref().map_or(index as f64 / (count.max(2) - 1) as f64, |places| places[index]);
        match group.kind {
            SparklineKind::Line => {
                let weight = group.line_weight * PIXELS_PER_POINT * self.painter.layout.scale.zoom;
                // Markers and the thickness of the line stay inside of the cell.
                let has_marks = group.show_markers || group.show_high || group.show_low || group.show_first || group.show_last || group.show_negative;
                let radius = if has_marks { (weight * 1.4).max(1.5 * self.painter.layout.scale.zoom) } else { weight / 2.0 };
                let inner = area.deflate(radius.min(area.width / 2.0).min(area.height / 2.0));
                let y = |value: f64| {
                    let share = if high > low { ((value - low) / (high - low)).clamp(0.0, 1.0) } else { 0.5 };
                    inner.bottom() - share * inner.height
                };
                let x = |index: usize| {
                    let share = if count == 1 { 0.5 } else { share(index) };
                    inner.x + inner.width * if is_from_right { 1.0 - share } else { share }
                };
                if group.show_axis && low < 0.0 && high > 0.0 {
                    axis_line(canvas, y(0.0));
                }
                let mut outline = Outline::new(&*cache.render);
                let mut piece: Vec<(f64, f64)> = Vec::new();
                for (index, value) in values.iter().enumerate() {
                    match value {
                        Some(value) => piece.push((x(index), y(*value))),
                        None if group.empty_cells == EmptyCells::Connect => {}
                        None => {
                            outline.line(&piece);
                            piece.clear();
                        }
                    }
                }
                outline.line(&piece);
                let stroke = cache.color(group.color, cache.colors().ink);
                let brush: Rc<dyn IImmutableBrush> = Rc::new(ImmutableSolidColorBrush::from_uint32(stroke));
                let pen: Rc<dyn IPen> = Rc::new(ImmutablePen::new(Some(brush), weight, None, PenLineCap::Round, PenLineJoin::Round, 10.0));
                canvas.geometry(None, Some(&pen), &outline.finish());
                for (index, value) in values.iter().enumerate() {
                    let Some(value) = value else { continue };
                    if let Some(mark) = special(index, *value).or(group.show_markers.then_some(group.markers_color)) {
                        let dot = Outline::new(&*cache.render).circle(x(index), y(*value), radius).finish();
                        canvas.geometry(Some(&color(mark)), None, &dot);
                    }
                }
            }
            SparklineKind::Column | SparklineKind::WinLoss => {
                let is_win_loss = group.kind == SparklineKind::WinLoss;
                let (low, high) = if is_win_loss { (-1.0, 1.0) } else { (low.min(0.0).max(low), high) };
                // Without a limit of its own the axis begins a little below the lowest value, so that
                // the shortest column is seen too.
                let low = if is_win_loss || low <= 0.0 || group.minimum != SparklineLimit::Individual { low } else { low - (high - low) * 0.05 };
                let (low, high) = if high > low { (low, high) } else { (low.min(0.0), high.max(0.0)) };
                let range = (high - low).max(f64::MIN_POSITIVE);
                let y = |value: f64| area.bottom() - ((value - low) / range).clamp(0.0, 1.0) * area.height;
                let zero = y(0.0_f64.clamp(low, high));
                let narrowest = places.as_ref().map_or(1.0 / count as f64, |places| {
                    let gaps = places.windows(2).map(|pair| (pair[1] - pair[0]).abs()).filter(|gap| *gap > 0.0);
                    gaps.fold(1.0, f64::min).max(0.002)
                });
                let step = area.width * narrowest.min(1.0);
                let whole = |length: f64| (length / self.space.unit).round() * self.space.unit;
                for (index, value) in values.iter().enumerate() {
                    let Some(value) = *value else { continue };
                    if value == 0.0 && is_win_loss {
                        continue;
                    }
                    let at = match &places {
                        Some(places) => places[index] * (area.width - step),
                        None => index as f64 * step,
                    };
                    let at = if is_from_right { area.width - step - at } else { at };
                    let (from, to) = (whole(area.x + at + step * 0.1), whole(area.x + at + step * 0.9));
                    let end = y(if is_win_loss { value.signum() } else { value });
                    let (above, below) = (whole(zero.min(end)), whole(zero.max(end)));
                    let target = Rect::from_points(Point::new(from, above), Point::new(to.max(from + self.space.unit), below.max(above + self.space.unit)));
                    canvas.fill(&color(special(index, value).unwrap_or(group.color)), target);
                }
                if group.show_axis && low < 0.0 {
                    axis_line(canvas, zero);
                }
            }
        }
    }

    /// The places of values that have dates, from 0 to 1.
    fn date_places(&self, group: &SparklineGroup, count: usize) -> Option<Vec<f64>> {
        let dates = values(self.painter.workbook, self.painter.sheet, group.dates.as_ref()?, group.show_hidden_cells);
        let (first, last) = bounds(dates.iter().flatten().copied())?;
        (dates.len() >= count && last > first)
            .then(|| dates.iter().map(|date| (date.unwrap_or(first) - first) / (last - first)).collect())
    }
}
