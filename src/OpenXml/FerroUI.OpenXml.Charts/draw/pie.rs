//! Pies, doughnuts, and pies with a second plot.

use super::format::{Object, Variation};
use super::labels::{Anchor, PointText, PointValue};
use super::{paths, solid, Canvas, Part, Region};
use crate::model::{Group, GroupKind, LabelPosition, PieSplit, Series};
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::properties::Appearance;
use ferroui_geometry::{Point, Rect};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// A part of a pie.
struct Slice {
    /// The point; `None` for the part that stands for the second plot.
    point: Option<usize>,
    value: f64,
    /// In radians clockwise from the right.
    start: f64,
    sweep: f64,
    explosion: f64,
    look: Appearance,
}

/// A ring of parts around a middle.
#[derive(Clone, Copy)]
struct Ring {
    center: Point,
    radius: f64,
    inner: f64,
    /// How much flatter a pie with depth is than a circle, and how high it is.
    flat: f64,
    height: f64,
}

impl Ring {
    fn flat(center: Point, radius: f64, inner: f64) -> Self {
        Self { center, radius, inner, flat: 1.0, height: 0.0 }
    }

    /// The middle of the circle that an exploded part belongs to.
    fn center_of(&self, slice: &Slice) -> Point {
        let (sin, cos) = (slice.start + slice.sweep / 2.0).sin_cos();
        let distance = slice.explosion * self.radius;
        Point::new(self.center.x + cos * distance, self.center.y + sin * distance * self.flat)
    }
}

impl Canvas<'_> {
    pub fn pies(&mut self, room: Rect) {
        let Some(group) = self.space.chart.plot.groups.first() else { return };
        let layout = self.space.chart.plot.layout;
        let area = layout.map_or(room, |layout| layout.apply(room, self.size));
        let is_exact = layout.is_some_and(|layout| layout.is_inner);
        let look = self.formats.object(&self.space.chart.plot.properties, Object::PlotArea);
        // The area behind a pie is not filled by a style, only by a format.
        let has_own = self.space.chart.plot.properties.fill.is_some() || self.space.chart.plot.properties.line.is_some();
        let mut scene = Scene::new();
        if has_own {
            self.paint(&mut scene, &paths::rectangle(area), area, &look);
        }
        self.add(Part::PlotArea, scene, Region::Rectangle(area));
        self.drawing.plot = area;
        self.drawing.outer_plot = area;
        match &group.kind {
            GroupKind::Pie { first_angle } => {
                let Some(series) = group.series.first() else { return };
                let slices = self.slices(series, *first_angle, |_| true, None);
                self.pie(group, series, slices, area, is_exact);
            }
            GroupKind::Doughnut { first_angle, hole } => self.doughnut(group, *first_angle, *hole, area),
            GroupKind::PieOfPie { .. } => self.two_pies(group, area),
            _ => {}
        }
    }

    /// The parts of a series. `others` is the sum of the values that are not among them.
    fn slices(
        &self,
        series: &Series,
        first_angle: f64,
        is_in: impl Fn(usize) -> bool,
        others: Option<f64>,
    ) -> Vec<Slice> {
        let values: Vec<(usize, f64)> = (series.values.values.iter().enumerate())
            .filter(|(point, _)| is_in(*point))
            .filter_map(|(point, value)| Some((point, value.as_ref()?.abs())))
            .collect();
        let total: f64 = values.iter().map(|(_, value)| value).sum::<f64>() + others.unwrap_or(0.0);
        if total <= 0.0 || !total.is_finite() {
            return Vec::new();
        }
        let count = self.point_count(series) + usize::from(others.is_some());
        let varies = self.varies(0);
        let all = values.into_iter().map(|(point, value)| (Some(point), value)).chain(others.map(|sum| (None, sum)));
        let mut start = first_angle.to_radians() - FRAC_PI_2;
        all.map(|(point, value)| {
            let sweep = value / total * TAU;
            let index = point.unwrap_or(count - 1);
            let variation = if varies { Variation { index, count } } else { self.variation(series) };
            let own = point.and_then(|point| series.point(point)).and_then(|point| point.explosion);
            let slice = Slice {
                point,
                value,
                start,
                sweep,
                explosion: own.unwrap_or(series.explosion) / 100.0,
                look: self.filled_look(series, point, variation),
            };
            start += sweep;
            slice
        })
        .collect()
    }

    fn slice_label(&self, series: &Series, slice: &Slice, total: f64) -> Option<PointText> {
        let point = slice.point.unwrap_or(series.values.values.len());
        let data = PointValue {
            value: slice.value,
            format: series.values.format_of(point).map(|code| &**code),
            percent: Some(slice.value / total),
            size: None,
        };
        self.point_text(0, series, point, &data, Some(self.size.width * 0.3))
    }

    fn pie(&mut self, group: &Group, series: &Series, slices: Vec<Slice>, area: Rect, is_exact: bool) {
        let total: f64 = slices.iter().map(|slice| slice.value).sum();
        let labels: Vec<Option<PointText>> =
            slices.iter().map(|slice| self.slice_label(series, slice, total)).collect();
        let view = self.space.chart.view.unwrap_or_default();
        let (flat, thickness) = if group.has_depth {
            let elevation = view.elevation.unwrap_or(30.0).clamp(10.0, 90.0).to_radians();
            (elevation.sin(), 0.28 * elevation.cos() * view.height.unwrap_or(100.0) / 100.0)
        } else {
            (1.0, 0.0)
        };
        // The pie gets smaller for its exploded parts and for the labels around it.
        let explosion = slices.iter().map(|slice| slice.explosion).fold(0.0, f64::max);
        let (mut beside, mut above) = (0.0_f64, 0.0_f64);
        for (slice, label) in slices.iter().zip(&labels) {
            let Some(label) = label.as_ref().filter(|label| label.layout.is_none()) else { continue };
            let is_outside = match label.position {
                Some(LabelPosition::OutsideEnd) => true,
                Some(LabelPosition::BestFit) | None => slice.sweep < 0.35,
                _ => false,
            };
            if is_outside {
                let size = label.size();
                let (sin, cos) = (slice.start + slice.sweep / 2.0).sin_cos();
                beside = beside.max(size.width * cos.abs());
                above = above.max(size.height * sin.abs().max(0.3));
            }
        }
        if is_exact {
            (beside, above) = (0.0, 0.0);
        }
        let scale = 1.0 + explosion;
        let radius = ((area.width / 2.0 - beside) / scale)
            .min((area.height / 2.0 - above) / (scale * flat + thickness / 2.0))
            .max(area.width.min(area.height) * 0.15);
        let center = Point::new(area.center().x, area.center().y - radius * thickness / 2.0);
        let ring = Ring { center, radius, inner: 0.0, flat, height: radius * thickness };
        self.draw_slices(0, 0, &slices, ring);
        self.slice_labels(0, series, &slices, labels, ring);
    }

    /// Draws the parts of a ring.
    fn draw_slices(&mut self, series: usize, first_point: usize, slices: &[Slice], ring: Ring) {
        // The parts behind come first, for a pie with depth.
        let mut order: Vec<usize> = (0..slices.len()).collect();
        if ring.height > 0.0 {
            let back = |slice: &Slice| {
                // A part that goes over the front is the last one.
                let (start, end) = (slice.start, slice.start + slice.sweep);
                let turns = ((start - FRAC_PI_2) / TAU).ceil() * TAU + FRAC_PI_2;
                if turns <= end { 1.0 } else { start.sin().max(end.sin()) }
            };
            order.sort_by(|a, b| back(&slices[*a]).total_cmp(&back(&slices[*b])));
        }
        for index in order {
            let slice = &slices[index];
            let center = ring.center_of(slice);
            let mut scene = Scene::new();
            let bounds = Rect::new(
                center.x - ring.radius,
                center.y - ring.radius * ring.flat,
                2.0 * ring.radius,
                2.0 * ring.radius * ring.flat,
            );
            if ring.height > 0.0 {
                self.slice_with_depth(&mut scene, slice, center, ring, bounds);
            } else {
                let path = paths::sector(center, ring.radius, ring.inner, slice.start, slice.sweep);
                self.paint(&mut scene, &path, bounds, &slice.look);
            }
            let steps = ((slice.sweep / 0.1).ceil() as usize).clamp(1, 64);
            let on = |radius: f64, step: usize| {
                let angle = slice.start + slice.sweep * step as f64 / steps as f64;
                paths::on_ellipse(center, (radius, radius * ring.flat), angle)
            };
            let outer = (0..=steps).map(|step| on(ring.radius, step));
            let inner = (0..=steps).rev().map(|step| on(ring.inner, step));
            let corners: Vec<Point> = outer.chain(inner).collect();
            let point = slice.point.unwrap_or(first_point + slices.len());
            self.add(Part::Point { group: 0, series, point }, scene, Region::Polygon(corners));
        }
    }

    /// Draws a part with its walls: the round one where it faces the front, and the straight ones.
    fn slice_with_depth(&self, scene: &mut Scene, slice: &Slice, center: Point, ring: Ring, bounds: Rect) {
        let radii = (ring.radius, ring.radius * ring.flat);
        let down = |point: Point| Point::new(point.x, point.y + ring.height);
        let wall = |scene: &mut Scene, path: &ferroui_drawingml::geometry::ShapePath, shade: f64| {
            let look = Appearance { effects: None, scene: None, shape: None, ..slice.look.clone() };
            self.paint(scene, path, path.bounds().unwrap_or(bounds), &look);
            solid::shade(self, scene, path, shade);
        };
        let (start, end) = (slice.start, slice.start + slice.sweep);
        if slice.sweep < TAU - 1e-6 {
            for (angle, faces_front) in [(start, -start.cos()), (end, end.cos())] {
                if faces_front > 1e-6 {
                    let edge = paths::on_ellipse(center, radii, angle);
                    let corners = [center, edge, down(edge), down(center)];
                    wall(scene, &paths::polyline(&corners, true), 0.35 + 0.15 * angle.sin().abs());
                }
            }
        }
        // The front is where the sine is positive, from 0 to half a turn.
        for turn in -2..=2 {
            let (from, to) = (start.max(f64::from(turn) * TAU), end.min(f64::from(turn) * TAU + PI));
            if to - from > 1e-6 {
                let mut commands = Vec::new();
                paths::arc(&mut commands, center, radii, from, to - from);
                paths::arc(&mut commands, down(center), radii, to, from - to);
                commands.push(ferroui_drawingml::geometry::PathCommand::Close);
                wall(scene, &paths::path(commands), 0.4);
            }
        }
        let mut commands = Vec::new();
        if slice.sweep < TAU - 1e-6 {
            commands.push(ferroui_drawingml::geometry::PathCommand::MoveTo(center));
        }
        paths::arc(&mut commands, center, radii, start, slice.sweep);
        commands.push(ferroui_drawingml::geometry::PathCommand::Close);
        let look = Appearance { effects: None, scene: None, shape: None, ..slice.look.clone() };
        self.paint(scene, &paths::path(commands), bounds, &look);
    }

    fn slice_labels(
        &mut self,
        position: usize,
        series: &Series,
        slices: &[Slice],
        labels: Vec<Option<PointText>>,
        ring: Ring,
    ) {
        let leader = self.labels_of(0, series).and_then(|labels| labels.leader_lines.clone());
        // The labels beside the pie, to keep them from covering each other.
        let mut outside: Vec<Rect> = Vec::new();
        for (slice, label) in slices.iter().zip(labels) {
            let Some(label) = label else { continue };
            let center = ring.center_of(slice);
            let angle = slice.start + slice.sweep / 2.0;
            // The direction on the screen, where the pie is flatter than a circle.
            let (sin, cos) = (angle.sin() * ring.flat, angle.cos());
            let scale = f64::hypot(sin, cos);
            let to = |part: f64| Anchor::Slice {
                center,
                angle: sin.atan2(cos),
                inner: ring.inner * scale,
                outer: ring.radius * scale * part,
            };
            let anchor = to(1.0);
            let is_free = matches!(label.position, None | Some(LabelPosition::BestFit)) && ring.inner == 0.0;
            let mut area = label.place(anchor, if ring.inner > 0.0 { LabelPosition::Center } else { LabelPosition::InsideEnd });
            if is_free {
                // As far out as it fits into the part, and beside the pie if it does not.
                let places = [1.0, 0.92, 0.84, 0.76, 0.68];
                area = places
                    .into_iter()
                    .map(|part| label.place_at(to(part), LabelPosition::InsideEnd))
                    .find(|area| is_inside(slice, center, ring, *area))
                    .unwrap_or_else(|| label.place_at(anchor, LabelPosition::OutsideEnd));
            }
            let is_outside = is_free && !is_inside(slice, center, ring, area)
                || label.position == Some(LabelPosition::OutsideEnd);
            if is_outside {
                if ring.height > 0.0 && sin > 0.0 {
                    area.y += ring.height * sin;
                }
                let direction = if cos >= 0.0 { 1.0 } else { -1.0 };
                for _ in 0..40 {
                    let Some(other) = outside.iter().find(|other| other.intersects(area)) else { break };
                    // Around the pie: down on the right side and up on the left one.
                    area.y = if direction > 0.0 { other.bottom() + 0.5 } else { other.y - area.height - 0.5 };
                }
                outside.push(area);
            }
            let point = slice.point.unwrap_or(series.values.values.len());
            let part = Part::Label { group: 0, series: position, point };
            let drawn = self.draw_label(part, &label, area);
            if let Some(leader) = &leader {
                let edge = paths::on_ellipse(center, (ring.radius, ring.radius * ring.flat), angle);
                let middle = drawn.center();
                let near = Point::new(
                    if middle.x > edge.x { drawn.x } else { drawn.right() },
                    middle.y,
                );
                if label.layout.is_some() && f64::hypot(near.x - edge.x, near.y - edge.y) > 10.0
                    && !is_inside(slice, center, ring, drawn)
                {
                    let look = self.formats.object(leader, Object::Line);
                    let mut scene = Scene::new();
                    self.line(&mut scene, &paths::segments([(edge, near)]), &look);
                    self.add(part, scene, Region::None);
                }
            }
        }
    }

    fn doughnut(&mut self, group: &Group, first_angle: f64, hole: f64, area: Rect) {
        let count = group.series.len().max(1);
        let rings: Vec<Vec<Slice>> =
            group.series.iter().map(|series| self.slices(series, first_angle, |_| true, None)).collect();
        // Only the parts of the outer ring are exploded.
        let explosion = rings.last().map_or(0.0, |ring| ring.iter().map(|slice| slice.explosion).fold(0.0, f64::max));
        let radius = area.width.min(area.height) / 2.0 / (1.0 + explosion);
        let hole = radius * hole / 100.0;
        let width = (radius - hole) / count as f64;
        for (position, (series, mut slices)) in group.series.iter().zip(rings).enumerate() {
            if position + 1 < count {
                slices.iter_mut().for_each(|slice| slice.explosion = 0.0);
            }
            let inner = hole + position as f64 * width;
            let ring = Ring::flat(area.center(), inner + width, inner);
            self.draw_slices(position, 0, &slices, ring);
            let total: f64 = slices.iter().map(|slice| slice.value).sum();
            let labels = slices.iter().map(|slice| self.slice_label(series, slice, total)).collect();
            self.slice_labels(position, series, &slices, labels, ring);
        }
    }

    fn two_pies(&mut self, group: &Group, area: Rect) {
        let GroupKind::PieOfPie { is_bar, split, position, custom, second_size } = &group.kind else { return };
        let Some(series) = group.series.first() else { return };
        let values = &series.values.values;
        let value = |index: usize| values.get(index).copied().flatten().unwrap_or(0.0).abs();
        let total: f64 = (0..values.len()).map(value).sum();
        let last = |count: usize| values.len().saturating_sub(count);
        let first_in_second = match split {
            PieSplit::Automatic => last(values.len().div_ceil(3)),
            PieSplit::Position => last(*position as usize),
            _ => usize::MAX,
        };
        let is_second = |index: usize| match split {
            PieSplit::Custom => custom.contains(&(index as u32)),
            PieSplit::Percent => value(index) < total * position / 100.0,
            PieSplit::Value => value(index) < *position,
            _ => index >= first_in_second,
        };
        let others: f64 = (0..values.len()).filter(|index| is_second(*index)).map(value).sum();
        let second = second_size / 100.0;
        // The width of both plots and the room between them, in radii of the first one.
        let gap = group.gap_width / 100.0;
        let second_width = if *is_bar { second } else { 2.0 * second };
        // The part for the second plot is on the right, toward it.
        let first_angle = if total > 0.0 { 90.0 + others / total * 180.0 } else { 0.0 };
        let slices = self.slices(series, first_angle, |index| !is_second(index), (others > 0.0).then_some(others));
        let explosion = slices.iter().map(|slice| slice.explosion).fold(0.0, f64::max);
        let all = 2.0 + 2.0 * explosion + gap * second + second_width;
        let radius = (area.width / all).min(area.height / 2.0 / second.max(1.0 + explosion)) * 0.9;
        let left = area.center().x - radius * all / 2.0 + explosion * radius;
        let center = Point::new(left + radius, area.center().y);
        let ring = Ring::flat(center, radius, 0.0);
        let labels = slices.iter().map(|slice| self.slice_label(series, slice, total)).collect();
        let size = radius * second;
        let start = left + radius * (2.0 + explosion + gap * second);
        if let Some(lines) = &group.series_lines {
            let half = if total > 0.0 { others / total * PI } else { 0.0 };
            let look = self.formats.object(lines, Object::Line);
            let (x, top, bottom) = if *is_bar {
                (start, center.y - size, center.y + size)
            } else {
                (start + size, center.y - size, center.y + size)
            };
            let center = slices.last().map_or(center, |slice| ring.center_of(slice));
            let edge = |angle: f64| paths::on_ellipse(center, (radius, radius), angle);
            let mut scene = Scene::new();
            self.line(
                &mut scene,
                &paths::segments([(edge(-half), Point::new(x, top)), (edge(half), Point::new(x, bottom))]),
                &look,
            );
            self.add(Part::SeriesLines(0), scene, Region::None);
        }
        self.draw_slices(0, 0, &slices, ring);
        self.slice_labels(0, series, &slices, labels, ring);
        let parts = self.slices(series, 0.0, is_second, None);
        // The percentages are those of the whole.
        let labels: Vec<Option<PointText>> =
            parts.iter().map(|slice| self.slice_label(series, slice, total)).collect();
        if !is_bar {
            let ring = Ring::flat(Point::new(start + size, center.y), size, 0.0);
            self.draw_slices(0, 0, &parts, ring);
            self.slice_labels(0, series, &parts, labels, ring);
            return;
        }
        let mut top = center.y - size;
        for (slice, label) in parts.iter().zip(labels) {
            let height = 2.0 * size * slice.sweep / TAU;
            let bar = Rect::new(start, top, size, height);
            top += height;
            let mut scene = Scene::new();
            self.paint(&mut scene, &paths::rectangle(bar), bar, &slice.look);
            let point = slice.point.unwrap_or(0);
            self.add(Part::Point { group: 0, series: 0, point }, scene, Region::Rectangle(bar));
            if let Some(label) = label {
                let anchor = Anchor::Bar { area: bar, is_horizontal: true, is_below: false };
                let place = label.place(anchor, LabelPosition::Center);
                self.draw_label(Part::Label { group: 0, series: 0, point }, &label, place);
            }
        }
    }
}

/// Whether a label fits into its part.
fn is_inside(slice: &Slice, center: Point, ring: Ring, area: Rect) -> bool {
    paths::corners(area).iter().all(|corner| {
        let (x, y) = (corner.x - center.x, (corner.y - center.y) / ring.flat);
        let angle = (y.atan2(x) - slice.start).rem_euclid(TAU);
        f64::hypot(x, y) <= ring.radius && angle <= slice.sweep
    })
}
