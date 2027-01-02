//! Radar charts: the categories are directions from a middle.

use super::axis::{AxisLabels, LabelSource};
use super::data::range_of;
use super::format::Object;
use super::labels::{Anchor, PointValue};
use super::{paths, Canvas, Part, Region};
use crate::model::{AxisKind, GroupKind, LabelPosition, RadarStyle};
use ferroui_drawingml::drawing::Scene;
use ferroui_geometry::{Point, Rect, Size};
use std::f64::consts::{FRAC_PI_2, TAU};

impl Canvas<'_> {
    pub fn radar(&mut self, room: Rect) {
        let layout = self.space.chart.plot.layout;
        let area = layout.map_or(room, |layout| layout.apply(room, self.size));
        let groups = &self.space.chart.plot.groups;
        let missing = super::cartesian::missing_axis(AxisKind::Value);
        let axis = |kind| {
            let axes = groups.iter().flat_map(|group| &group.axes).filter_map(|id| self.axis(*id));
            axes.into_iter().find(|axis| axis.kind == kind)
        };
        let value = axis(AxisKind::Value).unwrap_or(&missing);
        let category = axis(AxisKind::Category);
        let all = || groups.iter().flat_map(|group| &group.series);
        let count = all().map(|series| self.point_count(series)).max().unwrap_or(0).clamp(1, 1_000);
        let source = LabelSource {
            numbers: all().next().map(|series| &series.values),
            categories: all().find_map(|series| series.categories.as_ref()),
            is_percent: false,
        };
        let angle = |index: usize| index as f64 / count as f64 * TAU - FRAC_PI_2;
        let category_look = category.map_or_else(|| self.base.clone(), |axis| self.axis_look(axis));
        let has_labels = category.is_none_or(|axis| !axis.is_deleted);
        let names: Vec<_> = (0..count)
            .filter(|_| has_labels)
            .map(|index| self.category_text(source.categories, index, None))
            .map(|text| self.plain_block(&text, &category_look, Some(self.size.width * 0.25)))
            .collect();
        let largest = names.iter().fold(Size::default(), |size, name| {
            Size::new(size.width.max(name.size.width), size.height.max(name.size.height))
        });
        let is_exact = layout.is_some_and(|layout| layout.is_inner);
        let inside = if is_exact { Size::default() } else { Size::new(largest.width + 6.0, largest.height + 6.0) };
        let radius = (area.width / 2.0 - inside.width).min(area.height / 2.0 - inside.height);
        let radius = radius.max(area.width.min(area.height) * 0.15);
        let center = area.center();
        let values = all().flat_map(|series| series.values.values.iter().copied().flatten());
        let scale = self.value_scale(value, range_of(values), &source, false, radius, false);
        let labels: AxisLabels = self.value_labels(value, &scale, &source);
        let place = |index: usize, number: f64| {
            let (sin, cos) = angle(index).sin_cos();
            let distance = scale.part(scale.clamp(number)) * radius;
            Point::new(center.x + cos * distance, center.y + sin * distance)
        };
        self.drawing.plot = Rect::new(center.x - radius, center.y - radius, 2.0 * radius, 2.0 * radius);
        self.drawing.outer_plot = area;

        let own = &self.space.chart.plot.properties;
        let mut scene = Scene::new();
        if own.fill.is_some() || own.line.is_some() {
            let look = self.formats.object(own, Object::PlotArea);
            self.paint(&mut scene, &paths::rectangle(area), area, &look);
        }
        self.add(Part::PlotArea, scene, Region::Rectangle(area));
        for (is_minor, grid) in [(true, &value.minor_grid), (false, &value.major_grid)] {
            let Some(grid) = grid else { continue };
            let look = self.formats.object(grid, if is_minor { Object::MinorGrid } else { Object::MajorGrid });
            let part = if is_minor { Part::MinorGrid(value.id) } else { Part::MajorGrid(value.id) };
            for number in scale.ticks(is_minor) {
                let corners: Vec<Point> = (0..count).map(|index| place(index, number)).collect();
                let mut scene = Scene::new();
                self.line(&mut scene, &paths::polyline(&corners, true), &look);
                self.add(part, scene, Region::Line(corners));
            }
        }
        if !value.is_deleted {
            let look = self.formats.object(&value.properties, Object::Axis);
            let spokes: Vec<(Point, Point)> =
                (0..count).map(|index| (center, place(index, scale.maximum))).collect();
            let mut scene = Scene::new();
            self.line(&mut scene, &paths::segments(spokes.iter().copied()), &look);
            self.add(Part::Axis(value.id), scene, Region::Line(vec![spokes[0].0, spokes[0].1]));
        }
        for (index, group) in groups.iter().enumerate() {
            let GroupKind::Radar { style } = group.kind else { continue };
            for (position, series) in group.series.iter().enumerate() {
                let variation = self.variation(series);
                let points: Vec<Option<Point>> = (0..count)
                    .map(|point| Some(place(point, series.values.values.get(point).copied().flatten()?)))
                    .collect();
                let known: Vec<Point> = points.iter().copied().flatten().collect();
                let part = Part::Series { group: index, series: position };
                let mut scene = Scene::new();
                if style == RadarStyle::Filled {
                    let look = self.filled_look(series, None, variation);
                    let path = paths::polyline(&known, true);
                    self.paint(&mut scene, &path, path.bounds().unwrap_or(area), &look);
                    self.add(part, scene, Region::Polygon(known));
                } else {
                    let look = self.line_look(series, None, variation);
                    // A point without a value opens the line.
                    let is_closed = points.iter().all(Option::is_some);
                    let path = if is_closed {
                        paths::polyline(&known, true)
                    } else {
                        paths::segments((0..count).filter_map(|index| Some((points[index]?, points[(index + 1) % count]?))))
                    };
                    self.line(&mut scene, &path, &look);
                    let outline = known.iter().chain(known.first()).copied().collect();
                    self.add(part, scene, Region::Line(outline));
                }
                for (point, place) in points.iter().enumerate() {
                    let Some(place) = place else { continue };
                    let marker = self.marker(series, Some(point), variation, style == RadarStyle::Marker);
                    let reach = marker.as_ref().map_or(4.0, |(_, size, _)| size / 2.0);
                    let mut scene = Scene::new();
                    if let Some((symbol, size, look)) = marker.filter(|_| style != RadarStyle::Filled) {
                        self.draw_symbol(&mut scene, symbol, *place, size, &look);
                    }
                    let region = Rect::new(place.x - reach, place.y - reach, 2.0 * reach, 2.0 * reach);
                    self.add(Part::Point { group: index, series: position, point }, scene, Region::Rectangle(region));
                    let data = PointValue {
                        value: series.values.values[point].unwrap_or(0.0),
                        format: series.values.format_of(point).map(|code| &**code),
                        ..PointValue::default()
                    };
                    if let Some(text) = self.point_text(index, series, point, &data, None) {
                        let area = text.place(Anchor::Point { at: *place, radius: reach }, LabelPosition::OutsideEnd);
                        self.draw_label(Part::Label { group: index, series: position, point }, &text, area);
                    }
                }
            }
        }
        let mut scene = Scene::new();
        for label in &labels.labels {
            let at = place(0, label.number);
            label.block.draw(&mut scene, Point::new(at.x - label.block.size.width / 2.0 - 4.0, at.y), 0.0);
        }
        self.add(Part::Axis(value.id), scene, Region::None);
        let mut scene = Scene::new();
        for (index, name) in names.iter().enumerate() {
            let (sin, cos) = angle(index).sin_cos();
            let reach = 6.0;
            let at = Point::new(
                center.x + cos * (radius + reach) + cos * name.size.width / 2.0,
                center.y + sin * (radius + reach) + sin * name.size.height / 2.0,
            );
            name.draw(&mut scene, at, 0.0);
        }
        if let Some(category) = category {
            self.add(Part::Axis(category.id), scene, Region::None);
        }
    }
}
