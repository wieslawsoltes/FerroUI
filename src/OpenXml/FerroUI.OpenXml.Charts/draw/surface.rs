//! Surfaces: values over a grid of categories and series, in bands of colors.

use super::axis::{AxisLabels, AxisView, LabelSource};
use super::data::range_of;
use super::format::{Object, Variation};
use super::scale::Scale;
use super::solid::{polygon, shade, Place};
use super::space::Room;
use super::{paths, Canvas, Part, Region};
use crate::model::{AxisKind, Group, GroupKind};
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{Appearance, Styled};
use ferroui_geometry::{Point, Rect};

/// The most cells of a surface that is drawn; of a larger one, every other row and column and so on.
const MOST_CELLS: usize = 20_000;

/// A corner of a cell: its parts of the two axes, and its value.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Corner {
    category: f64,
    row: f64,
    value: f64,
}

/// The part of a polygon between two values.
fn band(corners: &[Corner], low: f64, high: f64) -> Vec<Corner> {
    let cut = |corners: &[Corner], is_in: &dyn Fn(f64) -> bool, limit: f64| -> Vec<Corner> {
        let mut result = Vec::with_capacity(corners.len() + 2);
        for (index, a) in corners.iter().enumerate() {
            let b = corners[(index + 1) % corners.len()];
            if is_in(a.value) {
                result.push(*a);
            }
            if is_in(a.value) != is_in(b.value) {
                let part = (limit - a.value) / (b.value - a.value);
                let mix = |from: f64, to: f64| from + (to - from) * part;
                result.push(Corner { category: mix(a.category, b.category), row: mix(a.row, b.row), value: limit });
            }
        }
        result
    };
    let above = cut(corners, &|value| value >= low, low);
    if above.is_empty() { above } else { cut(&above, &|value| value <= high, high) }
}

impl<'a> Canvas<'a> {
    /// The scale of the values of a surface. It does not depend on the plot area, for the legend
    /// has an entry for each band.
    pub fn surface_scale(&self, group: &Group) -> Option<Scale> {
        if !matches!(group.kind, GroupKind::Surface { .. }) {
            return None;
        }
        let missing = super::cartesian::missing_axis(AxisKind::Value);
        let axes = group.axes.iter().filter_map(|id| self.axis(*id));
        let axis = axes.into_iter().find(|axis| axis.kind == AxisKind::Value).unwrap_or(&missing);
        let values = group.series.iter().flat_map(|series| series.values.values.iter().copied().flatten());
        let source = self.surface_source(group);
        Some(self.value_scale(axis, range_of(values), &source, false, self.size.height * 0.5, true))
    }

    fn surface_source<'s>(&self, group: &'s Group) -> LabelSource<'s> {
        LabelSource {
            numbers: group.series.first().map(|series| &series.values),
            categories: group.series.iter().find_map(|series| series.categories.as_ref()),
            is_percent: false,
        }
    }

    pub fn band_text(&self, number: f64) -> String {
        let data = self.space.series().next().map(|(_, series)| &series.values);
        self.format_number(number, None, data, 0)
    }

    /// How a band of a surface looks.
    pub fn band_look(&self, group: &Group, band: usize, count: usize) -> Appearance {
        let GroupKind::Surface { is_wireframe, bands } = &group.kind else { return Appearance::default() };
        let own = bands.iter().find(|(index, _)| *index as usize == band).map(|(_, properties)| properties);
        let default = Default::default();
        let variation = Variation { index: band, count: count.max(1) };
        let mut look = if *is_wireframe {
            self.formats.line(own.unwrap_or(&default), variation)
        } else {
            self.formats.filled(own.unwrap_or(&default), variation)
        };
        look.effects = None;
        look.shape = None;
        look.scene = None;
        look
    }

    /// The cells of a surface as triangles, a row after the other.
    fn cells(&self, group: &Group, scale: &Scale, category: &Scale) -> Vec<Vec<[Corner; 3]>> {
        let rows = group.series.len();
        let columns = group.series.iter().map(|series| series.values.values.len()).max().unwrap_or(0);
        let step = ((rows * columns) as f64 / MOST_CELLS as f64).sqrt().ceil().max(1.0) as usize;
        let corner = |row: usize, column: usize| -> Option<Corner> {
            let value = group.series[row].values.values.get(column).copied().flatten().unwrap_or(0.0);
            Some(Corner {
                category: category.part((column + 1) as f64),
                row: row as f64 / (rows as f64 - 1.0).max(1.0),
                value: scale.clamp(value),
            })
        };
        let steps = |count: usize| (0..count.saturating_sub(step)).step_by(step);
        steps(rows)
            .map(|row| {
                steps(columns)
                    .filter_map(|column| {
                        let (a, b) = (corner(row, column)?, corner(row, column + step)?);
                        let (c, d) = (corner(row + step, column + step)?, corner(row + step, column)?);
                        // The fold goes along the diagonal that bends less.
                        Some(if (a.value - c.value).abs() <= (b.value - d.value).abs() {
                            [[a, b, c], [a, c, d]]
                        } else {
                            [[a, b, d], [b, c, d]]
                        })
                    })
                    .flatten()
                    .collect()
            })
            .collect()
    }

    /// Draws a part of a band. Its edge has the color of the band too, so that no gap shows between
    /// it and the next one.
    fn draw_band(&self, scene: &mut Scene, points: &[Point], look: &Appearance, is_wireframe: bool, dark: f64) {
        let path = polygon(points);
        let bounds = path.bounds().unwrap_or_default();
        if is_wireframe {
            self.stroke(scene, &path, bounds, look);
            return;
        }
        let has_line = look.line.as_ref().is_some_and(|line| line.value.is_visible());
        let edge = look.fill.as_ref().filter(|_| !has_line).map(|fill| Styled {
            value: Line { width: Some(6_350), fill: Some(fill.value.clone()), ..Line::default() },
            placeholder: fill.placeholder,
        });
        let filled = Appearance { line: edge.or_else(|| look.line.clone()), ..look.clone() };
        self.paint(scene, &path, bounds, &filled);
        shade(self, scene, &path, dark);
    }

    /// Draws a surface with its depth.
    pub fn relief(&mut self, room: &Room, index: usize, group: &Group) {
        let GroupKind::Surface { is_wireframe, .. } = group.kind else { return };
        let ticks = room.value.ticks(false);
        let count = ticks.len().saturating_sub(1);
        let looks: Vec<Appearance> = (0..count).map(|band| self.band_look(group, band, count)).collect();
        let mut rows = self.cells(group, &room.value, &room.category);
        let series: Vec<usize> = (0..rows.len()).collect();
        let order: Box<dyn Iterator<Item = usize>> =
            if room.view.is_from_behind() { Box::new(series.into_iter()) } else { Box::new(series.into_iter().rev()) };
        for row in order {
            let cells = &mut rows[row];
            if room.view.has_wall_at_end() {
                cells.reverse();
            }
            let mut scene = Scene::new();
            let mut outline = Vec::new();
            for triangle in cells.iter() {
                let place = |corner: &Corner| room.place(corner.category, room.value.part(corner.value), corner.row);
                // The light comes from above and from the front.
                let [a, b, c] = [place(&triangle[0]), place(&triangle[1]), place(&triangle[2])];
                let (u, v) = (minus(b, a), minus(c, a));
                let normal =
                    Place::new(u.y * v.z - u.z * v.y, u.z * v.x - u.x * v.z, u.x * v.y - u.y * v.x);
                let length = f64::hypot(f64::hypot(normal.x, normal.y), normal.z).max(1e-12);
                let light = (normal.y.abs() * 0.8 + normal.z.abs() * 0.6 - normal.x * normal.y.signum() * 0.3) / length;
                let dark = ((1.0 - light) * 0.45).clamp(0.0, 0.45);
                for (band_index, look) in looks.iter().enumerate() {
                    let part = band(triangle, ticks[band_index], ticks[band_index + 1]);
                    if part.len() > 2 {
                        let points: Vec<Point> = part.iter().map(|corner| room.view.at(place(corner))).collect();
                        self.draw_band(&mut scene, &points, look, is_wireframe, dark);
                    }
                }
                outline.extend([a, b, c].map(|place| room.view.at(place)));
            }
            self.add(Part::Series { group: index, series: row }, scene, Region::Polygon(super::solid::hull(&outline)));
        }
    }

    /// Draws a surface from above.
    pub fn contour(&mut self, room: Rect) {
        let Some(group) = self.space.chart.plot.groups.first() else { return };
        let Some(scale) = self.surface_scale(group) else { return };
        let layout = self.space.chart.plot.layout;
        let outer = layout.map_or(room, |layout| layout.apply(room, self.size));
        let is_exact = layout.is_some_and(|layout| layout.is_inner);
        let missing = super::cartesian::missing_axes();
        let space = self.space;
        let axis = |kind| {
            let mut axes = group.axes.iter().filter_map(|id| space.axis(*id));
            axes.find(|axis| axis.kind == kind)
        };
        let category_axis = axis(AxisKind::Category).unwrap_or(&missing[0]);
        let count = group.series.iter().map(|series| self.point_count(series)).max().unwrap_or(0).max(1);
        let category = Scale::of_categories(Some(category_axis), count, false);
        let source = self.surface_source(group);
        let across = Scale::of_categories(None, group.series.len(), false);
        let names: Vec<_> = axis(AxisKind::Series).filter(|axis| !axis.is_deleted).map_or_else(Vec::new, |axis| {
            let look = self.axis_look(axis);
            let text = |series| self.plain_block(&self.series_name(series), &look, Some(self.size.width * 0.25));
            group.series.iter().map(text).collect()
        });
        let beside = names.iter().map(|name| name.size.width + 8.0).fold(0.0, f64::max);
        let mut plot = outer;
        let mut view = AxisView::new(category_axis, category, &across, true);
        for _ in 0..2 {
            view.labels = if category_axis.is_deleted {
                AxisLabels::default()
            } else {
                self.category_labels(category_axis, &category, &source, true, plot.width)
            };
            if is_exact {
                break;
            }
            let mut sides = view.sides(plot.size());
            sides.right = sides.right.max(beside);
            sides.top = sides.top.max(6.0);
            plot = sides.within(outer);
        }
        self.drawing.plot = plot;
        self.drawing.outer_plot = outer;
        self.add(Part::PlotArea, Scene::new(), Region::Rectangle(plot));
        let GroupKind::Surface { is_wireframe, .. } = group.kind else { return };
        let ticks = scale.ticks(false);
        let bands = ticks.len().saturating_sub(1);
        let looks: Vec<Appearance> = (0..bands).map(|band| self.band_look(group, band, bands)).collect();
        for (row, cells) in self.cells(group, &scale, &category).iter().enumerate() {
            let mut scene = Scene::new();
            let at = |corner: &Corner| {
                Point::new(plot.x + corner.category * plot.width, plot.bottom() - corner.row * plot.height)
            };
            for triangle in cells {
                for (index, look) in looks.iter().enumerate() {
                    let part = band(triangle, ticks[index], ticks[index + 1]);
                    if part.len() > 2 {
                        let points: Vec<Point> = part.iter().map(at).collect();
                        self.draw_band(&mut scene, &points, look, is_wireframe, 0.0);
                    }
                }
            }
            let height = plot.height / (group.series.len() as f64 - 1.0).max(1.0);
            let area = Rect::new(plot.x, plot.bottom() - (row as f64 + 1.0) * height, plot.width, height);
            self.add(Part::Series { group: 0, series: row }, scene, Region::Rectangle(area));
        }
        self.axis_line(&view, plot);
        self.axis_texts(&view, plot);
        if let Some(axis) = axis(AxisKind::Series) {
            let look = self.formats.object(&axis.properties, Object::Axis);
            let mut scene = Scene::new();
            let x = super::axis::sharp(plot.right());
            self.line(&mut scene, &paths::segments([(Point::new(x, plot.y), Point::new(x, plot.bottom()))]), &look);
            for (row, name) in names.iter().enumerate() {
                let part = row as f64 / (names.len() as f64 - 1.0).max(1.0);
                let center = Point::new(plot.right() + 6.0 + name.size.width / 2.0, plot.bottom() - part * plot.height);
                name.draw(&mut scene, center, 0.0);
            }
            self.add(Part::Axis(axis.id), scene, Region::None);
        }
    }
}

fn minus(a: Place, b: Place) -> Place {
    Place::new(a.x - b.x, a.y - b.y, a.z - b.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_band_is_what_is_between_two_values() {
        let corner = |category, row, value| Corner { category, row, value };
        let triangle = [corner(0.0, 0.0, 0.0), corner(1.0, 0.0, 10.0), corner(0.0, 1.0, 0.0)];
        let part = band(&triangle, 2.0, 5.0);
        assert_eq!(part.len(), 4);
        assert!(part.iter().all(|corner| (2.0..=5.0).contains(&corner.value)));
        assert!((part[0].category - 0.2).abs() < 1e-12);
        assert!(band(&triangle, 11.0, 12.0).is_empty());
    }
}
