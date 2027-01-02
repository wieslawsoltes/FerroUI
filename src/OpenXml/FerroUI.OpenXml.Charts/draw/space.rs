//! Charts with depth: columns, lines and areas in a room with walls.

use super::axis::AxisLabels;
use super::cartesian::PlotPlane;
use super::data::SeriesSpans;
use super::format::Object;
use super::labels::{Anchor, PointValue};
use super::scale::Scale;
use super::solid::{self, box_faces, hull, polygon, Place, View};
use super::{paths, Canvas, Part, Region};
use crate::model::{Axis, AxisKind, BarShape, Group, GroupKind, Grouping, LabelPosition, TickMark, Wall};
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::properties::Appearance;
use ferroui_geometry::{Point, Rect};

/// The elevation and the turn of a chart whose part says none.
const ELEVATION: f64 = 15.0;
const TURN: f64 = 20.0;
/// The sides of what is drawn for a round column.
const ROUND: usize = 32;

/// A room with the scales of its axes.
pub(crate) struct Room {
    pub view: View,
    pub category: Scale,
    pub value: Scale,
    /// How many series are behind each other.
    pub rows: usize,
    pub is_swapped: bool,
}

impl Room {
    /// A place from its parts of the axes.
    pub fn place(&self, category: f64, value: f64, depth: f64) -> Place {
        let size = self.view.size;
        let (x, y) = if self.is_swapped { (value, category) } else { (category, value) };
        Place::new(x * size.x, y * size.y, depth * size.z)
    }

    /// The depth in front of everything, and the one of the back wall.
    pub fn front(&self) -> f64 {
        f64::from(u8::from(self.view.is_from_behind()))
    }

    pub fn back(&self) -> f64 {
        1.0 - self.front()
    }

    /// Where the side wall is, as a part of the horizontal axis.
    pub fn side(&self) -> f64 {
        f64::from(u8::from(self.view.has_wall_at_end()))
    }

    fn at(&self, x: f64, y: f64, z: f64) -> Place {
        let size = self.view.size;
        Place::new(x * size.x, y * size.y, z * size.z)
    }
}

/// A column: its box as parts of the axes, and what it is.
struct Column {
    from: Place,
    to: Place,
    series: usize,
    point: usize,
    shape: BarShape,
    /// The sizes of its ends as parts of its box, the one at the base first.
    ends: (f64, f64),
    look: Appearance,
}

impl<'a> Canvas<'a> {
    /// The room for a size of its box, fitted into an area. `None` in the size is what fills it.
    pub fn room_view(&self, width: Option<f64>, height: Option<f64>, depth: f64, area: Rect) -> View {
        let view = self.space.chart.view.unwrap_or_default();
        let (elevation, turn) = (view.elevation.unwrap_or(ELEVATION), view.turn.unwrap_or(TURN));
        let make = |width: f64, height: f64| {
            View::new(Place::new(width, height, depth), elevation, turn, view.has_right_angles, view.perspective)
        };
        let ratio = area.width / area.height.max(1.0);
        let base = width.or(height).unwrap_or(1.0);
        // The size that is free: the one whose picture has the form of the area.
        let (mut low, mut high) = (base * 0.1, base * 10.0);
        for _ in 0..40 {
            let middle = (low * high).sqrt();
            let extent = match width {
                Some(width) => make(width, middle).extent(),
                None => make(middle, base).extent(),
            };
            let is_wide = extent.width / extent.height.max(1e-9) > ratio;
            if is_wide == width.is_some() {
                low = middle
            } else {
                high = middle
            }
        }
        let free = (low * high).sqrt();
        let view = match (width, height) {
            (Some(width), Some(height)) => make(width, height),
            (Some(width), None) => make(width, free),
            (None, _) => make(free, base),
        };
        view.fitted(area)
    }

    pub fn space(&mut self, area: Rect) {
        let Some(plane) = self.planes(super::cartesian::missing_axes()).into_iter().next() else { return };
        let Some((index, group, stacks)) = plane.groups.first().cloned() else { return };
        let layout = self.space.chart.plot.layout;
        let outer = layout.map_or(area, |layout| layout.apply(area, self.size));
        let is_exact = layout.is_some_and(|layout| layout.is_inner);
        let depth_axis = group.axes.iter().filter_map(|id| self.axis(*id)).find(|axis| axis.kind == AxisKind::Series);
        let is_deep = group.grouping() == Some(Grouping::Standard);
        let rows = if is_deep { group.series.len().max(1) } else { 1 };
        let source = plane.source();
        let count = group.series.iter().map(|series| self.point_count(series)).max().unwrap_or(0).max(1);
        let is_bar = matches!(group.kind, GroupKind::Bar { .. });
        let category = Scale::of_categories(Some(plane.category), count, is_bar || !plane.value.crosses_in_category);
        let length = (if plane.is_swapped { outer.width } else { outer.height }) * 0.75;
        let value = match self.surface_scale(group) {
            Some(scale) => scale,
            None => self.value_scale(plane.value, plane.value_range(), &source, plane.is_swapped, length, true),
        };
        let value_labels = self.value_labels(plane.value, &value, &source);
        let is_surface = matches!(group.kind, GroupKind::Surface { .. });
        let names: AxisLabels = self.row_labels(depth_axis, group, is_deep, is_surface);

        // The form of the room: how wide a column is, and how deep the row behind it.
        let is_stacked = group.grouping().is_some_and(Grouping::is_stacked);
        let side_by_side = if is_stacked || is_deep { 1.0 } else { group.series.len().max(1) as f64 };
        let column = 1.0 / (side_by_side + group.gap_width / 100.0);
        let form = self.space.chart.view.unwrap_or_default();
        let row = if is_bar { column * (1.0 + group.gap_depth / 100.0) } else { 1.0 } * form.depth / 100.0;
        let along = count as f64;
        let along = if is_surface { (along - 1.0).max(1.0) } else { along };
        let depth = if is_surface {
            (group.series.len().saturating_sub(1)).max(1) as f64 * form.depth / 100.0
        } else {
            row * rows as f64
        };
        let height = form.height.map(|height| height / 100.0);

        let largest = value_labels.largest();
        let line = self.line_height(&self.base);
        let titles = |axis: &Axis, is_horizontal: bool| {
            self.axis_title(axis, is_horizontal, outer.height).map_or(0.0, |(block, turn)| {
                let size = block.turned(turn);
                if is_horizontal {
                    size.height + 4.0
                } else {
                    size.width + 4.0
                }
            })
        };
        let (bottom_axis, side_axis) =
            if plane.is_swapped { (plane.value, plane.category) } else { (plane.category, plane.value) };
        let mut inner = outer;
        let mut category_labels = AxisLabels::default();
        let mut room = None;
        for _ in 0..3 {
            let view = if plane.is_swapped {
                self.room_view(height.map(|height| along / height), Some(along), depth, inner)
            } else {
                self.room_view(Some(along), height.map(|height| along * height), depth, inner)
            };
            let current = Room { view, category, value, rows, is_swapped: plane.is_swapped };
            let ends = [0.0, 1.0].map(|part| current.view.at(current.place(part, 0.0, current.front())));
            let screen = if plane.is_swapped { (ends[0].y - ends[1].y).abs() } else { (ends[0].x - ends[1].x).abs() };
            category_labels = self.category_labels(plane.category, &category, &source, !plane.is_swapped, screen);
            room = Some(current);
            if is_exact {
                break;
            }
            let of_category = category_labels.largest();
            let (beside, below) =
                if plane.is_swapped { (of_category.width, largest.height) } else { (largest.width, of_category.height) };
            let beside = beside + 8.0 + titles(side_axis, false);
            let below = below + 8.0 + titles(bottom_axis, true);
            let behind = if names.labels.is_empty() { 0.0 } else { names.largest().width + 8.0 };
            let (left, right) = if view.has_wall_at_end() { (behind, beside) } else { (beside, behind) };
            let (left, right) = (left.min(outer.width * 0.4), right.min(outer.width * 0.4));
            inner = Rect::new(
                outer.x + left,
                outer.y + line * 0.5,
                outer.width - left - right,
                (outer.height - below.min(outer.height * 0.5) - line * 0.5).max(1.0),
            );
        }
        let Some(room) = room else { return };
        let corners: Vec<Point> = hull(
            &box_faces(Place::default(), room.view.size).iter().flat_map(|(face, _)| room.view.points(face)).collect::<Vec<_>>(),
        );
        self.drawing.plot = super::bounds_of(&corners).unwrap_or(inner);
        self.drawing.outer_plot = outer;
        let look = self.formats.object(&self.space.chart.plot.properties, Object::Wall);
        let mut scene = Scene::new();
        self.paint(&mut scene, &paths::rectangle(outer), outer, &look);
        self.add(Part::PlotArea, scene, Region::Rectangle(outer));
        self.walls(&room, &plane);
        match &group.kind {
            GroupKind::Bar { .. } => self.columns(&room, index, group, &stacks),
            GroupKind::Area { .. } => self.deep_areas(&room, index, group, &stacks),
            GroupKind::Line { .. } => self.ribbons(&room, index, group, &stacks),
            GroupKind::Surface { .. } => self.relief(&room, index, group),
            _ => {}
        }
        self.room_axes(&room, &plane, depth_axis, &category_labels, &value_labels, &names);
    }

    /// The names of the series along the depth.
    fn row_labels(&self, axis: Option<&Axis>, group: &Group, is_deep: bool, is_surface: bool) -> AxisLabels {
        let Some(axis) = axis.filter(|axis| (is_deep || is_surface) && !axis.is_deleted) else {
            return AxisLabels::default();
        };
        if axis.tick_labels == crate::model::TickLabels::None {
            return AxisLabels::default();
        }
        let look = self.axis_look(axis);
        let count = group.series.len() as f64;
        // The rows of a surface are lines, and those of other charts have a depth.
        let depth = |row: usize| {
            if is_surface {
                row as f64 / (count - 1.0).max(1.0)
            } else {
                (row as f64 + 0.5) / count
            }
        };
        let labels = group.series.iter().enumerate().map(|(row, series)| super::axis::AxisLabel {
            number: depth(row),
            block: self.plain_block(&self.series_name(series), &look, Some(self.size.width * 0.25)),
        });
        AxisLabels { labels: labels.collect(), ..AxisLabels::default() }
    }

    fn walls(&mut self, room: &Room, plane: &PlotPlane<'_>) {
        let (side, back) = (room.side(), room.back());
        let ground = f64::from(u8::from(room.view.is_from_below()));
        let chart = &self.space.chart;
        let default = Wall::default();
        let faces = [
            (
                Part::Floor,
                &chart.floor,
                [room.at(0.0, ground, 0.0), room.at(1.0, ground, 0.0), room.at(1.0, ground, 1.0), room.at(0.0, ground, 1.0)],
            ),
            (
                Part::SideWall,
                &chart.side_wall,
                [room.at(side, 0.0, 0.0), room.at(side, 1.0, 0.0), room.at(side, 1.0, 1.0), room.at(side, 0.0, 1.0)],
            ),
            (
                Part::BackWall,
                &chart.back_wall,
                [room.at(0.0, 0.0, back), room.at(0.0, 1.0, back), room.at(1.0, 1.0, back), room.at(1.0, 0.0, back)],
            ),
        ];
        for (part, wall, corners) in faces {
            let look = self.formats.object(&wall.as_ref().unwrap_or(&default).properties, Object::Wall);
            let corners = room.view.points(&corners);
            let path = polygon(&corners);
            let mut scene = Scene::new();
            self.paint(&mut scene, &path, path.bounds().unwrap_or_default(), &look);
            self.add(part, scene, Region::Polygon(corners));
        }
        // A line of the grid goes along one wall and on along the next one.
        for (axis, scale, is_value) in [(plane.category, &room.category, false), (plane.value, &room.value, true)] {
            for (is_minor, grid) in [(true, &axis.minor_grid), (false, &axis.major_grid)] {
                let Some(grid) = grid else { continue };
                let look = self.formats.object(grid, if is_minor { Object::MinorGrid } else { Object::MajorGrid });
                let is_upright = is_value == room.is_swapped;
                let mut lines = Vec::new();
                for number in scale.ticks(is_minor) {
                    let part = scale.part(number);
                    let bends = if is_upright {
                        // From the floor up the back wall.
                        [room.at(part, ground, room.front()), room.at(part, ground, back), room.at(part, 1.0 - ground, back)]
                    } else {
                        [room.at(side, part, room.front()), room.at(side, part, back), room.at(1.0 - side, part, back)]
                    };
                    let bends = room.view.points(&bends);
                    lines.extend([(bends[0], bends[1]), (bends[1], bends[2])]);
                }
                let mut scene = Scene::new();
                self.line(&mut scene, &paths::segments(lines.iter().copied()), &look);
                let part = if is_minor { Part::MinorGrid(axis.id) } else { Part::MajorGrid(axis.id) };
                self.add(part, scene, Region::None);
            }
        }
    }

    fn room_axes(
        &mut self,
        room: &Room,
        plane: &PlotPlane<'_>,
        depth_axis: Option<&Axis>,
        categories: &AxisLabels,
        values: &AxisLabels,
        names: &AxisLabels,
    ) {
        let (side, front) = (room.side(), room.front());
        // The labels are away from the room: to the left of it where the wall is on the left.
        let outward = if side == 0.0 { -1.0 } else { 1.0 };
        let (bottom, upright) = if room.is_swapped { (plane.value, plane.category) } else { (plane.category, plane.value) };
        let edges = [
            (Some(bottom), [room.at(0.0, 0.0, front), room.at(1.0, 0.0, front)]),
            (Some(upright), [room.at(side, 0.0, front), room.at(side, 1.0, front)]),
            (depth_axis, [room.at(1.0 - side, 0.0, 0.0), room.at(1.0 - side, 0.0, 1.0)]),
        ];
        let place = |id: u32, part: f64| {
            if id == bottom.id {
                room.at(part, 0.0, front)
            } else if id == upright.id {
                room.at(side, part, front)
            } else {
                room.at(1.0 - side, 0.0, part)
            }
        };
        for (axis, ends) in edges {
            let Some(axis) = axis.filter(|axis| !axis.is_deleted) else { continue };
            let look = self.formats.object(&axis.properties, Object::Axis);
            let ends = room.view.points(&ends);
            let mut lines = vec![(ends[0], ends[1])];
            if axis.major_tick != TickMark::None {
                let reach = if axis.id == upright.id { Point::new(outward * 5.0, 0.0) } else { Point::new(0.0, 5.0) };
                let tick = |part: f64| {
                    let at = room.view.at(place(axis.id, part));
                    (at, Point::new(at.x + reach.x, at.y + reach.y))
                };
                let scale = if axis.id == plane.value.id { &room.value } else { &room.category };
                if depth_axis.is_some_and(|depth| depth.id == axis.id) {
                    lines.extend((0..=room.rows).map(|row| tick(row as f64 / room.rows as f64)));
                } else {
                    lines.extend(scale.ticks(false).into_iter().map(|number| tick(scale.part(number))));
                }
            }
            let mut scene = Scene::new();
            self.line(&mut scene, &paths::segments(lines), &look);
            self.add(Part::Axis(axis.id), scene, Region::Line(ends));
        }
        let plot = self.drawing.plot;
        let (bottom_labels, side_labels) = if room.is_swapped { (values, categories) } else { (categories, values) };
        let (bottom_scale, side_scale) =
            if room.is_swapped { (&room.value, &room.category) } else { (&room.category, &room.value) };
        let mut lowest = plot.bottom();
        // The labels that are drawn: where the room is turned far, not all of them have a place.
        let mut taken: Vec<Rect> = Vec::new();
        let mut furthest = if outward < 0.0 { plot.x } else { plot.right() };
        let mut scene = Scene::new();
        let mut area: Option<Rect> = None;
        for label in &bottom_labels.labels {
            let at = room.view.at(room.at(bottom_scale.part(label.number), 0.0, front));
            let size = label.block.turned(bottom_labels.turn);
            let shift = if bottom_labels.turn.abs() % 90.0 == 0.0 {
                0.0
            } else {
                label.block.size.width / 2.0 * bottom_labels.turn.to_radians().cos() * bottom_labels.turn.signum()
            };
            let center = Point::new(at.x + shift, at.y + 6.0 + size.height / 2.0);
            let own = Rect::new(center.x - size.width / 2.0, center.y - size.height / 2.0, size.width, size.height);
            if bottom_labels.turn == 0.0 && taken.iter().any(|other| other.intersects(own)) {
                continue;
            }
            taken.push(own);
            lowest = lowest.max(own.bottom());
            label.block.draw(&mut scene, center, bottom_labels.turn);
            area = Some(area.map_or(own, |area| area.union(own)));
        }
        self.add(Part::Axis(bottom.id), scene, area.map_or(Region::None, Region::Rectangle));
        let mut scene = Scene::new();
        let mut area: Option<Rect> = None;
        for label in &side_labels.labels {
            let at = room.view.at(room.at(side, side_scale.part(label.number), front));
            let size = label.block.size;
            let center = Point::new(at.x + outward * (6.0 + size.width / 2.0), at.y);
            label.block.draw(&mut scene, center, 0.0);
            furthest =
                if outward < 0.0 { furthest.min(center.x - size.width / 2.0) } else { furthest.max(center.x + size.width / 2.0) };
            let own = Rect::new(center.x - size.width / 2.0, center.y - size.height / 2.0, size.width, size.height);
            area = Some(area.map_or(own, |area| area.union(own)));
        }
        self.add(Part::Axis(upright.id), scene, area.map_or(Region::None, Region::Rectangle));
        if let Some(axis) = depth_axis {
            let mut scene = Scene::new();
            for label in &names.labels {
                let at = room.view.at(room.at(1.0 - side, 0.0, label.number));
                let size = label.block.size;
                let center = Point::new(at.x - outward * (8.0 + size.width / 2.0), at.y + 4.0);
                let own = Rect::new(center.x - size.width / 2.0, center.y - size.height / 2.0, size.width, size.height);
                if taken.iter().any(|other| other.intersects(own.deflate(1.0))) {
                    continue;
                }
                taken.push(own);
                label.block.draw(&mut scene, center, 0.0);
            }
            self.add(Part::Axis(axis.id), scene, Region::None);
        }
        for (axis, is_horizontal) in [(bottom, true), (upright, false)] {
            let Some(model) = &axis.title else { continue };
            let length = if is_horizontal { plot.width } else { plot.height };
            let Some((block, turn)) = self.axis_title(axis, is_horizontal, length) else { continue };
            let size = block.turned(turn);
            let automatic = if is_horizontal {
                Rect::new(plot.center().x - size.width / 2.0, lowest + 2.0, size.width, size.height)
            } else if outward < 0.0 {
                Rect::new(furthest - 2.0 - size.width, plot.center().y - size.height / 2.0, size.width, size.height)
            } else {
                Rect::new(furthest + 2.0, plot.center().y - size.height / 2.0, size.width, size.height)
            };
            let area = model.layout.map_or(automatic, |layout| layout.apply(automatic, self.size));
            self.draw_title(Part::AxisTitle(axis.id), model, &block, turn, area);
        }
    }

    fn columns(&mut self, room: &Room, index: usize, group: &Group, stacks: &[SeriesSpans]) {
        let GroupKind::Bar { shape, .. } = &group.kind else { return };
        let is_stacked = group.grouping().is_some_and(Grouping::is_stacked);
        let is_deep = room.rows > 1 || group.grouping() == Some(Grouping::Standard);
        let side_by_side = if is_stacked || is_deep { 1.0 } else { group.series.len().max(1) as f64 };
        let width = 1.0 / (side_by_side + group.gap_width / 100.0);
        let thickness = 1.0 / (1.0 + group.gap_depth / 100.0) / room.rows as f64;
        let base = room.value.base();
        let mut columns = Vec::new();
        for (position, (series, stack)) in group.series.iter().zip(stacks).enumerate() {
            let row = if is_deep { position } else { 0 } as f64;
            let middle = (row + 0.5) / room.rows as f64;
            let offset = if is_stacked || is_deep { 0.0 } else { position as f64 };
            let start = -0.5 + (group.gap_width / 200.0 + offset) * width;
            let ends = stack.spans.iter().flatten().map(|(_, end)| end.abs()).fold(0.0, f64::max);
            for (point, span) in stack.spans.iter().enumerate() {
                let Some((from, to)) = *span else { continue };
                let from = if is_stacked { from } else { base };
                let clamp = |value: f64| room.value.part(room.value.clamp(value));
                let category = |number: f64| room.category.part(number);
                let number = (point + 1) as f64;
                let (a, b) = (category(number + start), category(number + start + width));
                let low = room.place(a.min(b), clamp(from).min(clamp(to)), middle - thickness / 2.0);
                let high = room.place(a.max(b), clamp(from).max(clamp(to)), middle + thickness / 2.0);
                let shape = series.shape.unwrap_or(*shape);
                // What is left of the form that goes to a point at the end of the whole, or of the
                // highest column of the series.
                let whole = match shape {
                    BarShape::ConeToMax | BarShape::PyramidToMax => ends,
                    _ if is_stacked => stacks
                        .iter()
                        .filter_map(|stack| stack.spans.get(point)?.as_ref())
                        .map(|(_, end)| end.abs())
                        .fold(0.0, f64::max),
                    _ => to.abs(),
                };
                let size = |value: f64| if whole > 0.0 { (1.0 - value.abs() / whole).clamp(0.0, 1.0) } else { 1.0 };
                let is_pointed = !matches!(shape, BarShape::Box | BarShape::Cylinder);
                let value = series.values.values.get(point).copied().flatten().unwrap_or(0.0);
                columns.push(Column {
                    from: low,
                    to: high,
                    series: position,
                    point,
                    shape,
                    ends: if !is_pointed {
                        (1.0, 1.0)
                    } else if clamp(to) >= clamp(from) {
                        (size(from), size(to))
                    } else {
                        (size(to), size(from))
                    },
                    look: self.bar_look(index, series, point, value),
                });
            }
        }
        // From the back to the front, and in a row toward the side that is nearer.
        let order = |column: &Column| {
            let z = if room.view.is_from_behind() { column.from.z } else { -column.from.z };
            let x = if room.view.has_wall_at_end() { -column.from.x } else { column.from.x };
            let y = if room.view.is_from_below() { -column.from.y } else { column.from.y };
            [z, x, y]
        };
        columns.sort_by(|a, b| {
            let (a, b) = (order(a), order(b));
            a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])).then(a[2].total_cmp(&b[2]))
        });
        let mut labels = Vec::new();
        for column in columns {
            let (scene, outline) = self.column(room, &column);
            let part = Part::Point { group: index, series: column.series, point: column.point };
            self.add(part, scene, Region::Polygon(outline));
            let series = &group.series[column.series];
            let value = series.values.values.get(column.point).copied().flatten().unwrap_or(0.0);
            let data =
                PointValue { value, format: series.values.format_of(column.point).map(|code| &**code), ..PointValue::default() };
            if let Some(text) = self.point_text(index, series, column.point, &data, None) {
                let middle = (column.from.z + column.to.z) / 2.0;
                let a = room.view.at(Place { z: middle, ..column.from });
                let b = room.view.at(Place { z: middle, ..column.to });
                let front = Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs());
                let default = if is_stacked { LabelPosition::Center } else { LabelPosition::OutsideEnd };
                let anchor = Anchor::Bar { area: front, is_horizontal: room.is_swapped, is_below: value < 0.0 };
                labels.push((
                    Part::Label { group: index, series: column.series, point: column.point },
                    text.place(anchor, default),
                    text,
                ));
            }
        }
        for (part, area, text) in labels {
            self.draw_label(part, &text, area);
        }
    }

    /// Draws a column, and gives its outline.
    fn column(&self, room: &Room, column: &Column) -> (Scene, Vec<Point>) {
        let mut scene = Scene::new();
        let look = Appearance { effects: None, shape: None, scene: None, ..column.look.clone() };
        let (from, to) = (column.from, column.to);
        let face = |scene: &mut Scene, corners: &[Point], dark: f64| {
            let path = polygon(corners);
            self.paint(scene, &path, path.bounds().unwrap_or_default(), &look);
            solid::shade(self, scene, &path, dark);
        };
        if column.shape == BarShape::Box {
            let mut all = Vec::new();
            for (corners, dark) in box_faces(from, to) {
                let corners = room.view.points(&corners);
                if room.view.is_visible(&corners) {
                    face(&mut scene, &corners, dark);
                }
                all.extend(corners);
            }
            return (scene, hull(&all));
        }
        // The two ends, around the axis of the column.
        let is_round = matches!(column.shape, BarShape::Cylinder | BarShape::Cone | BarShape::ConeToMax);
        let sides = if is_round { ROUND } else { 4 };
        let end = |is_far: bool| -> Vec<Point> {
            let size = if is_far { column.ends.1 } else { column.ends.0 };
            let middle = Place::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0, (from.z + to.z) / 2.0);
            let places: Vec<Place> = (0..sides)
                .map(|step| {
                    let turn = (step as f64 + if is_round { 0.0 } else { 0.5 }) / sides as f64 * std::f64::consts::TAU;
                    // The corners of a square are as far out as its sides are long.
                    let reach = if is_round { size / 2.0 } else { size / 2.0 * std::f64::consts::SQRT_2 };
                    let (a, b) = (turn.cos() * reach, turn.sin() * reach);
                    let depth = middle.z + b * (to.z - from.z);
                    if room.is_swapped {
                        Place::new(if is_far { to.x } else { from.x }, middle.y + a * (to.y - from.y), depth)
                    } else {
                        Place::new(middle.x + a * (to.x - from.x), if is_far { to.y } else { from.y }, depth)
                    }
                })
                .collect();
            room.view.points(&places)
        };
        let (near, far) = (end(false), end(true));
        let outline = hull(&near.iter().chain(&far).copied().collect::<Vec<_>>());
        if is_round {
            face(&mut scene, &outline, 0.0);
            // The light falls on the front: strips get darker toward the edges.
            let middle = |points: &[Point]| {
                let sum = points.iter().fold(Point::new(0.0, 0.0), |sum, point| Point::new(sum.x + point.x, sum.y + point.y));
                Point::new(sum.x / points.len() as f64, sum.y / points.len() as f64)
            };
            let (a, b) = (middle(&near), middle(&far));
            let (nx, ny) = (-(b.y - a.y), b.x - a.x);
            let length = f64::hypot(nx, ny).max(1e-9);
            let across = |point: &Point, center: Point| ((point.x - center.x) * nx + (point.y - center.y) * ny) / length;
            let widest = |points: &[Point], center| points.iter().map(|point| across(point, center)).fold(0.0, f64::max);
            let (wide_near, wide_far) = (widest(&near, a), widest(&far, b));
            let edge = |part: f64, center: Point, wide: f64| {
                Point::new(center.x + nx / length * part * wide, center.y + ny / length * part * wide)
            };
            const STRIPS: usize = 12;
            for strip in 0..STRIPS {
                let (p, q) = (strip as f64 / STRIPS as f64 * 2.0 - 1.0, (strip + 1) as f64 / STRIPS as f64 * 2.0 - 1.0);
                let light = ((p + q) / 2.0 + 0.25).abs().min(1.0);
                let corners = [edge(p, a, wide_near), edge(q, a, wide_near), edge(q, b, wide_far), edge(p, b, wide_far)];
                solid::shade(self, &mut scene, &polygon(&corners), light * light * 0.35);
            }
            let visible_far =
                room.view.is_visible(&if room.is_swapped { far.clone() } else { far.iter().rev().copied().collect() });
            let (cap, size) =
                if visible_far || !room.view.is_visible(&near) { (&far, column.ends.1) } else { (&near, column.ends.0) };
            if size > 0.01 {
                face(&mut scene, cap, if room.is_swapped { solid::SIDE } else { solid::TOP });
            }
            return (scene, outline);
        }
        for side in 0..sides {
            let next = (side + 1) % sides;
            let corners = [near[side], far[side], far[next], near[next]];
            let is_seen = room.view.is_visible(&corners) != room.is_swapped;
            if is_seen {
                // The back, the left, the front and the right one.
                face(
                    &mut scene,
                    &corners,
                    [solid::SIDE, solid::SIDE, 0.0, if room.is_swapped { solid::TOP } else { solid::SIDE }][side.min(3)],
                );
            }
        }
        if column.ends.1 > 0.01 {
            let top: Vec<Point> = far.iter().rev().copied().collect();
            if room.view.is_visible(&top) != room.is_swapped {
                face(&mut scene, &top, solid::TOP);
            }
        }
        (scene, outline)
    }

    /// The rows from the back to the front.
    pub fn rows(room: &Room) -> Box<dyn Iterator<Item = usize>> {
        if room.view.is_from_behind() {
            Box::new(0..room.rows)
        } else {
            Box::new((0..room.rows).rev())
        }
    }

    fn deep_areas(&mut self, room: &Room, index: usize, group: &Group, stacks: &[SeriesSpans]) {
        let thickness = 1.0 / (1.0 + group.gap_depth / 100.0) / room.rows as f64;
        let is_stacked = room.rows == 1 && group.grouping().is_some_and(Grouping::is_stacked);
        let base = room.value.base();
        for row in Self::rows(room) {
            let members: Vec<usize> = if room.rows == 1 { (0..group.series.len()).collect() } else { vec![row] };
            let middle = (row as f64 + 0.5) / room.rows as f64;
            let (near, far) = if room.view.is_from_behind() {
                (middle + thickness / 2.0, middle - thickness / 2.0)
            } else {
                (middle - thickness / 2.0, middle + thickness / 2.0)
            };
            for position in members {
                let series = &group.series[position];
                let look = self.filled_look(series, None, self.variation(series));
                let look = Appearance { effects: None, shape: None, scene: None, ..look };
                let clamp = |value: f64| room.value.part(room.value.clamp(value));
                let spans: Vec<(f64, f64, f64)> = stacks[position]
                    .spans
                    .iter()
                    .enumerate()
                    .filter_map(|(point, span)| {
                        let (from, to) = (*span)?;
                        let from = if is_stacked { from } else { base };
                        Some((room.category.part((point + 1) as f64), clamp(from), clamp(to)))
                    })
                    .collect();
                let (Some(first), Some(last)) = (spans.first().copied(), spans.last().copied()) else { continue };
                let mut scene = Scene::new();
                let mut face = |places: [Place; 4], dark: f64| {
                    let corners = room.view.points(&places);
                    let path = polygon(&corners);
                    self.paint(&mut scene, &path, path.bounds().unwrap_or_default(), &look);
                    solid::shade(self, &mut scene, &path, dark);
                };
                // The top, then the end at the side that is seen, and the front at last.
                let strip = |pair: &[(f64, f64, f64)]| {
                    [
                        room.place(pair[0].0, pair[0].2, near),
                        room.place(pair[0].0, pair[0].2, far),
                        room.place(pair[1].0, pair[1].2, far),
                        room.place(pair[1].0, pair[1].2, near),
                    ]
                };
                if room.view.has_wall_at_end() {
                    spans.windows(2).rev().for_each(|pair| face(strip(pair), solid::TOP));
                } else {
                    spans.windows(2).for_each(|pair| face(strip(pair), solid::TOP));
                }
                let end = if room.view.has_wall_at_end() { first } else { last };
                face(
                    [
                        room.place(end.0, end.1, near),
                        room.place(end.0, end.2, near),
                        room.place(end.0, end.2, far),
                        room.place(end.0, end.1, far),
                    ],
                    solid::SIDE,
                );
                let top = spans.iter().map(|(x, _, to)| room.place(*x, *to, near));
                let bottom = spans.iter().rev().map(|(x, from, _)| room.place(*x, *from, near));
                let outline = room.view.points(&top.chain(bottom).collect::<Vec<_>>());
                let path = polygon(&outline);
                self.paint(&mut scene, &path, path.bounds().unwrap_or_default(), &look);
                self.add(Part::Series { group: index, series: position }, scene, Region::Polygon(outline));
            }
        }
    }

    fn ribbons(&mut self, room: &Room, index: usize, group: &Group, stacks: &[SeriesSpans]) {
        let thickness = 1.0 / (1.0 + group.gap_depth / 100.0) / room.rows as f64;
        for row in Self::rows(room) {
            let members: Vec<usize> = if room.rows == 1 { (0..group.series.len()).collect() } else { vec![row] };
            let middle = (row as f64 + 0.5) / room.rows as f64;
            for position in members {
                let series = &group.series[position];
                let look = self.filled_look(series, None, self.variation(series));
                let look = Appearance { effects: None, shape: None, scene: None, ..look };
                let points: Vec<Option<(f64, f64)>> = stacks[position]
                    .spans
                    .iter()
                    .enumerate()
                    .map(|(point, span)| {
                        let value = room.value.clamp(span.as_ref()?.1);
                        Some((room.category.part((point + 1) as f64), room.value.part(value)))
                    })
                    .collect();
                let mut pairs: Vec<((f64, f64), (f64, f64))> =
                    points.windows(2).filter_map(|pair| Some((pair[0]?, pair[1]?))).collect();
                if room.view.has_wall_at_end() {
                    pairs.reverse();
                }
                let part = Part::Series { group: index, series: position };
                for ((x1, y1), (x2, y2)) in pairs {
                    let corners = room.view.points(&[
                        room.place(x1, y1, middle - thickness / 2.0),
                        room.place(x1, y1, middle + thickness / 2.0),
                        room.place(x2, y2, middle + thickness / 2.0),
                        room.place(x2, y2, middle - thickness / 2.0),
                    ]);
                    let path = polygon(&corners);
                    let mut scene = Scene::new();
                    self.paint(&mut scene, &path, path.bounds().unwrap_or_default(), &look);
                    // A steep part of the band gets less light.
                    let rise = (y2 - y1) * room.view.size.y / ((x2 - x1) * room.view.size.x).abs().max(1e-9);
                    solid::shade(self, &mut scene, &path, (0.12 + 0.15 * rise).clamp(0.0, 0.4));
                    self.add(part, scene, Region::Polygon(corners));
                }
            }
        }
    }
}
