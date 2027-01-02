//! Treemaps and sunbursts: the parts of a whole, and the parts of these.

use super::format::Variation;
use super::labels::PointValue;
use super::{paths, Canvas, Part, Region};
use crate::model::{Categories, DataLabels, Group, GroupKind, LegendPosition, Numbers, ParentLabels, Series, Texts};
use ferroui_drawingml::color::{DrawingColor, SchemeColor};
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{Appearance, Styled};
use ferroui_geometry::{Point, Rect};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

/// More levels than this are not drawn.
const MOST_LEVELS: usize = 32;
/// How much longer than wide the rectangles of a treemap would best be. All samples of Office fit to
/// numbers between 1.10 and 1.28.
const BEST_FORM: f64 = 1.2;
/// The room between a label and the edge of its tile.
const INSET: f64 = 5.0;

/// A part of the whole.
#[derive(Debug, Default)]
struct Node {
    name: Arc<str>,
    /// The first row of the data that is in it.
    row: usize,
    size: f64,
    children: Vec<Node>,
}

/// The branches with everything in them, and the number of levels.
struct Tree {
    branches: Vec<Node>,
    depth: usize,
}

impl Tree {
    fn of(series: &Series, name: impl Fn(usize) -> String) -> Self {
        let levels: Vec<&Vec<Option<Arc<str>>>> = match &series.categories {
            Some(Categories::Texts(texts)) if texts.levels.len() > 1 => texts.levels.iter().rev().take(MOST_LEVELS).collect(),
            _ => Vec::new(),
        };
        let mut tree = Self { branches: Vec::new(), depth: 1 };
        let mut path: Vec<Arc<str>> = Vec::new();
        for (row, size) in series.values.values.iter().enumerate() {
            let text = |level: &Vec<Option<Arc<str>>>| level.get(row).cloned().flatten().filter(|text| !text.is_empty());
            let texts: Vec<Option<Arc<str>>> = levels.iter().map(|level| text(level)).collect();
            // An empty cell before others goes on with the name above it; the row ends where no
            // further ones are.
            let length = texts.iter().rposition(Option::is_some).map_or(0, |last| last + 1);
            let mut next: Vec<Arc<str>> = Vec::with_capacity(length.max(1));
            for (level, text) in texts.into_iter().take(length).enumerate() {
                let is_same = level == 0 || path.get(..level) == Some(next.as_slice());
                let above = path.get(level).filter(|_| is_same).cloned();
                next.push(text.or(above).unwrap_or_else(|| "".into()));
            }
            if next.is_empty() {
                next.push(name(row).into());
            }
            let size = size.filter(|size| size.is_finite() && *size > 0.0);
            if let Some(size) = size {
                tree.add(&next, row, size);
            }
            path = next;
        }
        tree
    }

    fn add(&mut self, path: &[Arc<str>], row: usize, size: f64) {
        self.depth = self.depth.max(path.len());
        let mut nodes = &mut self.branches;
        for (level, name) in path.iter().enumerate() {
            let is_leaf = level + 1 == path.len();
            // Two rows with the same names are two parts.
            let known = nodes.iter().position(|node| node.name == *name && !(is_leaf && node.children.is_empty()));
            let at = known.unwrap_or_else(|| {
                nodes.push(Node { name: name.clone(), row, ..Node::default() });
                nodes.len() - 1
            });
            nodes[at].size += size;
            nodes = &mut nodes[at].children;
        }
    }
}

/// The first row of each branch of a treemap or a sunburst.
pub(crate) fn branch_rows(series: &Series) -> Vec<usize> {
    let name = |row: usize| match &series.categories {
        Some(Categories::Texts(texts)) => {
            texts.levels.first().and_then(|level| level.get(row)?.as_deref()).unwrap_or_default().to_owned()
        }
        _ => row.to_string(),
    };
    Tree::of(series, name).branches.iter().map(|node| node.row).collect()
}

/// The nodes with the largest one first.
fn by_size(nodes: &[Node]) -> Vec<&Node> {
    let mut nodes: Vec<&Node> = nodes.iter().collect();
    nodes.sort_by(|a, b| b.size.total_cmp(&a.size));
    nodes
}

/// Divides an area among sizes, which go from the largest to the smallest, into rectangles that are
/// near to squares (Bruls, Huizing and van Wijk, "Squarified Treemaps"), or rather a little longer
/// than wide in the direction of the area, as those of Office are.
fn squarified(sizes: &[f64], area: Rect) -> Vec<Rect> {
    let all: f64 = sizes.iter().sum();
    let mut places = Vec::with_capacity(sizes.len());
    if all <= 0.0 || area.width <= 0.0 || area.height <= 0.0 {
        places.resize(sizes.len(), Rect::new(area.x, area.y, 0.0, 0.0));
        return places;
    }
    let scale = area.width * area.height / all;
    let (mut rest, mut at) = (area, 0);
    while at < sizes.len() {
        let side = rest.width.min(rest.height).max(1e-9);
        // How far the rectangles of a row are from their best form.
        let worst = |sum: f64, most: f64, least: f64| {
            let depth = (sum * scale / side).powi(2);
            (BEST_FORM * most * scale / depth).max(depth / (BEST_FORM * least * scale).max(1e-300))
        };
        let (mut sum, mut end) = (sizes[at], at + 1);
        while end < sizes.len() && worst(sum + sizes[end], sizes[at], sizes[end]) <= worst(sum, sizes[at], sizes[end - 1]) {
            sum += sizes[end];
            end += 1;
        }
        let is_beside = rest.width <= rest.height;
        let thickness = if end == sizes.len() {
            if is_beside {
                rest.height
            } else {
                rest.width
            }
        } else {
            sum * scale / side
        };
        let mut from = 0.0;
        for size in &sizes[at..end] {
            let length = side * size / sum;
            places.push(if is_beside {
                Rect::new(rest.x + from, rest.y, length, thickness)
            } else {
                Rect::new(rest.x, rest.y + from, thickness, length)
            });
            from += length;
        }
        rest = if is_beside {
            Rect::new(rest.x, rest.y + thickness, rest.width, (rest.height - thickness).max(0.0))
        } else {
            Rect::new(rest.x + thickness, rest.y, (rest.width - thickness).max(0.0), rest.height)
        };
        at = end;
    }
    places
}

/// What the drawing of a tree needs beside its nodes.
struct Plan<'s> {
    series: &'s Series,
    /// A series with the nodes as its points, for their labels.
    labels: Option<Series>,
    variation: Variation,
}

impl Canvas<'_> {
    fn tree_of(&self, series: &Series) -> Tree {
        Tree::of(series, |row| self.category_text(series.categories.as_ref(), row, None))
    }

    /// The names of the branches with their first rows.
    pub fn branches_of(&self, series: &Series) -> Vec<(Arc<str>, usize)> {
        self.tree_of(series).branches.into_iter().map(|node| (node.name, node.row)).collect()
    }

    /// The look of a node, from the nearest one around it that has one of its own. `own` are the
    /// rows of the nodes from the branch to this one.
    fn node_look(&self, series: &Series, own: &[usize], variation: Variation, width: i64) -> Appearance {
        let own = own.iter().rev().copied().find(|row| series.point(*row).is_some());
        let mut look = self.filled_look(series, own, variation);
        if look.line.is_none() {
            // The parts are kept apart by lines in the color of the ground.
            let line = Line::solid(DrawingColor::scheme(SchemeColor::Background1), width);
            look.line = Some(Styled { value: line, placeholder: None });
        }
        look
    }

    pub fn branch_look(&self, series: &Series, row: usize, variation: Variation) -> Appearance {
        self.filled_look(series, Some(row), variation)
    }

    /// The label of a node, within a width.
    fn node_text(&self, plan: &mut Plan<'_>, node: &Node, width: Option<f64>) -> Option<super::labels::PointText> {
        let series = plan.labels.as_mut()?;
        series.categories = Some(Categories::Texts(Texts {
            formula: None,
            count: node.row + 1,
            levels: vec![(0..=node.row).map(|row| (row == node.row).then(|| node.name.clone())).collect()],
        }));
        let data = PointValue {
            value: node.size,
            format: plan.series.values.format_of(node.row).map(|code| &**code),
            percent: None,
            size: None,
        };
        self.point_text(0, series, node.row, &data, width)
    }

    pub fn hierarchy(&mut self, room: Rect) {
        let space = self.space;
        let Some(group) = space.chart.plot.groups.first() else { return };
        let look = self.formats.object(&space.chart.plot.properties, super::Object::PlotArea);
        let mut room = room;
        let has_legend = space.chart.legend.as_ref().is_some_and(|legend| legend.position == LegendPosition::Top);
        if group.kind == GroupKind::Treemap && has_legend {
            (room.y, room.height) = (room.y + 5.0, (room.height - 5.0).max(1.0));
        }
        let plot = space.chart.plot.layout.map_or(room, |layout| layout.apply(room, self.size));
        (self.drawing.plot, self.drawing.outer_plot) = (plot, plot);
        let mut scene = Scene::new();
        self.paint(&mut scene, &paths::rectangle(plot), plot, &look);
        self.add(Part::PlotArea, scene, Region::Rectangle(plot));
        // Only one series can be a whole.
        let Some(series) = group.series.first() else { return };
        let tree = self.tree_of(series);
        if group.kind == GroupKind::Sunburst {
            self.sunburst(group, series, &tree, plot);
        } else {
            self.treemap(group, series, &tree, plot);
        }
    }

    fn plan<'s>(&self, group: &Group, series: &'s Series, index: usize, tree: &Tree) -> Plan<'s> {
        let labels: Option<Arc<DataLabels>> = series.labels.clone().or_else(|| group.labels.clone());
        let labels = labels.map(|labels| Series {
            index: series.index,
            order: series.order,
            name: series.name.clone(),
            values: Numbers::default(),
            labels: Some(labels),
            ..Series::default()
        });
        Plan { series, labels, variation: Variation { index, count: tree.branches.len() } }
    }

    fn treemap(&mut self, group: &Group, series: &Series, tree: &Tree, plot: Rect) {
        let parents = series.layout().parent_labels;
        let branches = by_size(&tree.branches);
        let places = squarified(&branches.iter().map(|node| node.size).collect::<Vec<_>>(), plot);
        for (branch, place) in branches.into_iter().zip(places) {
            let index = tree.branches.iter().position(|node| std::ptr::eq(node, branch)).unwrap_or(0);
            let mut plan = self.plan(group, series, index, tree);
            let mut inner = place;
            let mut banner = None;
            let text = if branch.children.is_empty() || parents == ParentLabels::None {
                None
            } else {
                self.node_text(&mut plan, branch, None)
            };
            if let Some(text) = text {
                let size = text.block.size;
                let height = size.height + 2.0 * INSET;
                if size.width + 2.0 * INSET <= place.width && height <= place.height / 2.0 {
                    let area = Rect::new(place.x + INSET, place.y + INSET, size.width, size.height);
                    banner = Some((text, area));
                    if parents == ParentLabels::Banner {
                        let strip = Rect::new(place.x, place.y, place.width, height);
                        inner = Rect::new(place.x, place.y + height, place.width, place.height - height);
                        let look = self.node_look(series, &[branch.row], plan.variation, 19_050);
                        let mut scene = Scene::new();
                        self.paint(&mut scene, &paths::rectangle(strip), strip, &look);
                        let part = Part::Point { group: 0, series: 0, point: branch.row };
                        self.add(part, scene, Region::Rectangle(strip));
                    }
                }
            }
            let over = banner.as_ref().filter(|_| parents == ParentLabels::Overlapping).map(|(_, area)| *area);
            self.tile(&mut plan, branch, &mut vec![branch.row], inner, over);
            if let Some((text, area)) = banner {
                self.draw_label(Part::Label { group: 0, series: 0, point: branch.row }, &text, area);
            }
        }
    }

    /// Draws a node and what is in it. `over` is where the name of its branch will be.
    fn tile(&mut self, plan: &mut Plan<'_>, node: &Node, rows: &mut Vec<usize>, place: Rect, over: Option<Rect>) {
        if place.width < 0.5 || place.height < 0.5 {
            return;
        }
        if !node.children.is_empty() {
            let children = by_size(&node.children);
            // What a node has beside its children is a part without a name.
            let own = node.size - children.iter().map(|child| child.size).sum::<f64>();
            let sizes: Vec<f64> =
                children.iter().map(|child| child.size).chain((own > node.size * 1e-9).then_some(own)).collect();
            let mut places = squarified(&sizes, place).into_iter();
            for child in &children {
                let Some(place) = places.next() else { break };
                rows.push(child.row);
                self.tile(plan, child, rows, place, over);
                rows.pop();
            }
            return;
        }
        let look = self.node_look(plan.series, rows, plan.variation, 19_050);
        let mut scene = Scene::new();
        self.paint(&mut scene, &paths::rectangle(place), place, &look);
        self.add(Part::Point { group: 0, series: 0, point: node.row }, scene, Region::Rectangle(place));
        let room = place.width - 2.0 * INSET;
        let Some(text) = self.node_text(plan, node, Some(room)) else { return };
        let size = text.block.size;
        let area = Rect::new(place.x + INSET, place.bottom() - INSET - size.height, size.width, size.height);
        let is_free = over.is_none_or(|over| !over.intersects(area));
        if size.width <= room + 0.5 && size.height + INSET <= place.height && is_free {
            self.draw_label(Part::Label { group: 0, series: 0, point: node.row }, &text, area);
        }
    }

    fn sunburst(&mut self, group: &Group, series: &Series, tree: &Tree, plot: Rect) {
        let center = plot.center();
        let radius = plot.width.min(plot.height) / 2.0;
        // The hole in the middle is as wide as a ring.
        let ring = radius / (tree.depth + 1) as f64;
        let all: f64 = tree.branches.iter().map(|node| node.size).sum();
        if all <= 0.0 || ring < 0.5 {
            return;
        }
        let mut start = -FRAC_PI_2;
        for branch in by_size(&tree.branches) {
            let index = tree.branches.iter().position(|node| std::ptr::eq(node, branch)).unwrap_or(0);
            let mut plan = self.plan(group, series, index, tree);
            self.ring_part(&mut plan, branch, &mut vec![branch.row], (center, ring), (start, TAU / all));
            start += branch.size / all * TAU;
        }
    }

    /// Draws a node and the ones around it. `turn` is where it starts, and the angle of a size.
    fn ring_part(&mut self, plan: &mut Plan<'_>, node: &Node, rows: &mut Vec<usize>, rings: (Point, f64), turn: (f64, f64)) {
        let ((center, ring), (start, scale)) = (rings, turn);
        let sweep = node.size * scale;
        let inner = ring * rows.len() as f64;
        let outer = inner + ring;
        if sweep * outer < 0.25 {
            return;
        }
        let look = self.node_look(plan.series, rows, plan.variation, 9_525);
        let path = paths::sector(center, outer, inner, start, sweep);
        let bounds = path.bounds().unwrap_or_default();
        let mut scene = Scene::new();
        self.paint(&mut scene, &path, bounds, &look);
        let steps = (sweep / 0.15).ceil().clamp(1.0, 64.0) as usize;
        let arc = |radius: f64| {
            (0..=steps).map(move |step| paths::on_ellipse(center, (radius, radius), start + sweep * step as f64 / steps as f64))
        };
        let outline: Vec<Point> = arc(outer).chain(arc(inner).rev()).collect();
        self.add(Part::Point { group: 0, series: 0, point: node.row }, scene, Region::Polygon(outline));
        let mut text = self.node_text(plan, node, None);
        if let Some(text) = text.as_mut().filter(|text| {
            let size = text.block.size;
            size.width + 2.0 <= ring && size.height <= sweep.min(FRAC_PI_2) * (inner + ring / 2.0)
        }) {
            // The text goes along the radius, and is never upside down.
            let angle = start + sweep / 2.0;
            let degrees = angle.to_degrees().rem_euclid(360.0);
            text.turn = if (90.0..270.0).contains(&degrees) { degrees - 180.0 } else { degrees };
            let middle = paths::on_ellipse(center, (inner + ring / 2.0, inner + ring / 2.0), angle);
            let size = text.size();
            let area = Rect::new(middle.x - size.width / 2.0, middle.y - size.height / 2.0, size.width, size.height);
            self.draw_label(Part::Label { group: 0, series: 0, point: node.row }, text, area);
        }
        let mut start = start;
        for child in by_size(&node.children) {
            rows.push(child.row);
            self.ring_part(plan, child, rows, rings, (start, scale));
            rows.pop();
            start += child.size * scale;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cover_the_whole_area() {
        let area = Rect::new(10.0, 20.0, 560.0, 254.0);
        let places = squarified(&[253.0, 161.0, 142.0], area);
        // As Office places the branches of a treemap with these sizes: beside each other.
        let widths: Vec<i64> = places.iter().map(|place| place.width.round() as i64).collect();
        assert_eq!(widths, [255, 162, 143]);
        assert!(places.iter().all(|place| (place.height - 254.0).abs() < 1e-9));
        let all: f64 = squarified(&[9.0, 5.0, 4.0, 2.0, 1.0, 0.5], area).iter().map(|place| place.width * place.height).sum();
        assert!((all - 560.0 * 254.0).abs() < 1e-6);
        assert_eq!(squarified(&[], area), []);
        assert_eq!(squarified(&[0.0], area).len(), 1);
    }

    #[test]
    fn empty_cells_go_on_with_the_name_above_or_end_the_row() {
        let text = |texts: &[&str]| -> Vec<Option<Arc<str>>> {
            texts.iter().map(|text| (!text.is_empty()).then(|| Arc::from(*text))).collect()
        };
        let levels = vec![text(&["x", "y", "", "x"]), text(&["s", "", "t", "s"]), text(&["a", "", "", "b"])];
        let series = Series {
            categories: Some(Categories::Texts(Texts { formula: None, count: 4, levels })),
            values: Numbers { values: vec![Some(1.0), Some(2.0), Some(4.0), Some(8.0)], ..Numbers::default() },
            ..Series::default()
        };
        let tree = Tree::of(&series, |_| String::new());
        assert_eq!(tree.depth, 3);
        let [a, b] = tree.branches.as_slice() else { panic!("{:?}", tree.branches) };
        assert_eq!((&*a.name, a.size, a.children.len(), &*b.name, b.row), ("a", 7.0, 2, "b", 3));
        assert_eq!((a.children[0].children.len(), &*a.children[1].name, a.children[1].children.len()), (2, "t", 0));
    }
}
