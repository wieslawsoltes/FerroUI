//! The outline of a shape as points that a user moves, each with a handle at both sides for the
//! curves that meet in it.

use super::{PathCommand, PathFill, ShapePath};
use ferroui_geometry::Point;

/// A point of an outline.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PathNode {
    pub at: Point,
    /// The handle for the curve that ends here; `None` for a straight line.
    pub before: Option<Point>,
    /// The handle for the curve that begins here.
    pub after: Option<Point>,
}

/// How the two handles of a point belong together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeKind {
    /// Each handle goes its own way.
    Corner,
    /// The handles are on a line, and equally long.
    Smooth,
    /// The handles are on a line.
    Straight,
}

/// Points with the lines and curves from each to the next.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figure {
    pub nodes: Vec<PathNode>,
    /// Whether the last point goes on to the first.
    pub is_closed: bool,
}

/// All points of the geometry of a shape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub paths: Vec<OutlinePath>,
}

/// One of the paths of an [`Outline`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutlinePath {
    pub figures: Vec<Figure>,
    pub fill: PathFill,
    pub is_stroked: bool,
    pub is_extrusion_allowed: bool,
}

/// A point of an [`Outline`], or the part of it that begins there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NodeIndex {
    pub path: usize,
    pub figure: usize,
    pub node: usize,
}

fn between(from: Point, to: Point, t: f64) -> Point {
    Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t)
}

fn distance(from: Point, to: Point) -> f64 {
    (to.x - from.x).hypot(to.y - from.y)
}

/// The point as far from `at` as `length`, away from `from`.
fn opposite(at: Point, from: Point, length: f64) -> Point {
    let whole = distance(at, from);
    if whole < 1.0e-9 {
        return at;
    }
    between(at, from, -length / whole)
}

impl PathNode {
    pub fn kind(&self) -> NodeKind {
        let (Some(before), Some(after)) = (self.before, self.after) else { return NodeKind::Corner };
        let (one, two) = ((self.at.x - before.x, self.at.y - before.y), (after.x - self.at.x, after.y - self.at.y));
        let (first, second) = (one.0.hypot(one.1), two.0.hypot(two.1));
        let (cross, along) = (one.0 * two.1 - one.1 * two.0, one.0 * two.0 + one.1 * two.1);
        // The coordinates in a file are rounded, so the line is not quite one.
        if first < 1.0e-6 || second < 1.0e-6 || along <= 0.0 || cross.abs() > 0.01 * first * second {
            NodeKind::Corner
        } else if (first - second).abs() <= 0.01 * first.max(second) {
            NodeKind::Smooth
        } else {
            NodeKind::Straight
        }
    }

    fn moved(self, by: Point) -> Self {
        let moved = |point: Point| Point::new(point.x + by.x, point.y + by.y);
        Self { at: moved(self.at), before: self.before.map(moved), after: self.after.map(moved) }
    }
}

impl Figure {
    /// How many lines and curves there are.
    pub fn segments(&self) -> usize {
        match self.is_closed {
            true => self.nodes.len(),
            false => self.nodes.len().saturating_sub(1),
        }
    }

    /// The four points of a part: where it begins, its handles, and where it ends.
    fn segment(&self, index: usize) -> Option<[Point; 4]> {
        let (from, to) = (self.nodes.get(index)?, self.nodes.get((index + 1) % self.nodes.len())?);
        (index < self.segments()).then(|| [from.at, from.after.unwrap_or(from.at), to.before.unwrap_or(to.at), to.at])
    }

    fn is_curve(&self, index: usize) -> bool {
        let next = (index + 1) % self.nodes.len().max(1);
        self.nodes.get(index).is_some_and(|node| node.after.is_some())
            || self.nodes.get(next).is_some_and(|node| node.before.is_some())
    }

    fn write(&self, commands: &mut Vec<PathCommand>) {
        let Some(first) = self.nodes.first() else { return };
        commands.push(PathCommand::MoveTo(first.at));
        for index in 0..self.segments() {
            let Some([_, one, two, to]) = self.segment(index) else { continue };
            let is_last = self.is_closed && index + 1 == self.nodes.len();
            match self.is_curve(index) {
                true => commands.push(PathCommand::CubicTo(one, two, to)),
                // The close draws this line.
                false if is_last => {}
                false => commands.push(PathCommand::LineTo(to)),
            }
        }
        if self.is_closed {
            commands.push(PathCommand::Close);
        }
    }

    fn close(&mut self) {
        self.is_closed = true;
        // The point where the figure began is there twice when its last line goes back to it.
        if let [first, .., last] = &self.nodes[..] {
            if self.nodes.len() > 1 && distance(first.at, last.at) < 1.0e-3 {
                let before = last.before;
                self.nodes[0].before = before;
                self.nodes.pop();
            }
        }
    }
}

fn read_figures(path: &ShapePath) -> Vec<Figure> {
    let mut figures: Vec<Figure> = Vec::new();
    let mut open: Option<Figure> = None;
    let mut start = Point::new(0.0, 0.0);
    for command in &path.commands {
        if let PathCommand::LineTo(_) | PathCommand::CubicTo(..) = command {
            let begin = || Figure { nodes: vec![PathNode { at: start, ..PathNode::default() }], is_closed: false };
            open.get_or_insert_with(begin);
        }
        match (*command, &mut open) {
            (PathCommand::MoveTo(to), figure) => {
                figures.extend(figure.take());
                start = to;
            }
            (PathCommand::LineTo(to), Some(figure)) => figure.nodes.push(PathNode { at: to, ..PathNode::default() }),
            (PathCommand::CubicTo(one, two, to), Some(figure)) => {
                if let Some(last) = figure.nodes.last_mut() {
                    last.after = Some(one);
                }
                figure.nodes.push(PathNode { at: to, before: Some(two), after: None });
            }
            (PathCommand::Close, figure) => {
                if let Some(mut figure) = figure.take() {
                    figure.close();
                    figures.push(figure);
                }
            }
            _ => {}
        }
    }
    figures.extend(open);
    figures
}

impl Outline {
    pub fn new(paths: &[ShapePath]) -> Self {
        let paths = paths.iter().map(|path| OutlinePath {
            figures: read_figures(path),
            fill: path.fill,
            is_stroked: path.is_stroked,
            is_extrusion_allowed: path.is_extrusion_allowed,
        });
        Self { paths: paths.collect() }
    }

    pub fn to_paths(&self) -> Vec<ShapePath> {
        let paths = self.paths.iter().map(|path| {
            let mut commands = Vec::new();
            path.figures.iter().for_each(|figure| figure.write(&mut commands));
            ShapePath {
                commands,
                fill: path.fill,
                is_stroked: path.is_stroked,
                is_extrusion_allowed: path.is_extrusion_allowed,
            }
        });
        paths.filter(|path| !path.commands.is_empty()).collect()
    }

    /// Every point, from the back to the front.
    pub fn nodes(&self) -> impl Iterator<Item = (NodeIndex, &PathNode)> {
        self.paths.iter().enumerate().flat_map(|(path, item)| {
            item.figures.iter().enumerate().flat_map(move |(figure, item)| {
                item.nodes.iter().enumerate().map(move |(node, item)| (NodeIndex { path, figure, node }, item))
            })
        })
    }

    pub fn figure(&self, at: NodeIndex) -> Option<&Figure> {
        self.paths.get(at.path)?.figures.get(at.figure)
    }

    pub fn node(&self, at: NodeIndex) -> Option<&PathNode> {
        self.figure(at)?.nodes.get(at.node)
    }

    fn figure_mut(&mut self, at: NodeIndex) -> Option<&mut Figure> {
        self.paths.get_mut(at.path)?.figures.get_mut(at.figure)
    }

    fn node_mut(&mut self, at: NodeIndex) -> Option<&mut PathNode> {
        self.figure_mut(at)?.nodes.get_mut(at.node)
    }

    /// The point before (`is_back`) or after another one, with the way around in a closed figure.
    pub fn next(&self, at: NodeIndex, is_back: bool) -> Option<NodeIndex> {
        let figure = self.figure(at)?;
        let count = figure.nodes.len();
        let node = match (is_back, figure.is_closed) {
            (true, true) => (at.node + count - 1) % count,
            (true, false) => at.node.checked_sub(1)?,
            (false, true) => (at.node + 1) % count,
            (false, false) => Some(at.node + 1).filter(|node| *node < count)?,
        };
        Some(NodeIndex { node, ..at })
    }

    /// Whether the part that begins at a point is a curve; `None` when there is no such part.
    pub fn is_curve(&self, at: NodeIndex) -> Option<bool> {
        let figure = self.figure(at)?;
        (at.node < figure.segments()).then(|| figure.is_curve(at.node))
    }

    /// Moves a point with its handles.
    pub fn move_node(&mut self, at: NodeIndex, to: Point) -> bool {
        let Some(node) = self.node_mut(at) else { return false };
        *node = node.moved(Point::new(to.x - node.at.x, to.y - node.at.y));
        true
    }

    /// Moves a handle of a point. The other one follows as `kind` says.
    pub fn move_handle(&mut self, at: NodeIndex, is_after: bool, to: Point, kind: NodeKind) -> bool {
        let Some(node) = self.node_mut(at) else { return false };
        let place = node.at;
        let (moved, other) = match is_after {
            true => (&mut node.after, &mut node.before),
            false => (&mut node.before, &mut node.after),
        };
        *moved = Some(to);
        if let Some(other) = other {
            match kind {
                NodeKind::Corner => {}
                NodeKind::Smooth => *other = opposite(place, to, distance(place, to)),
                NodeKind::Straight => *other = opposite(place, to, distance(place, *other)),
            }
        }
        true
    }

    /// Makes the curves that meet in a point go on into each other, or lets them have a corner.
    pub fn set_kind(&mut self, at: NodeIndex, kind: NodeKind) -> bool {
        let Some(node) = self.node(at).copied() else { return false };
        if kind == NodeKind::Corner {
            // Handles at the ends of its lines belong to the point alone, but stay where they are.
            return node.kind() != NodeKind::Corner && self.move_apart(at);
        }
        let (Some(back), Some(next)) = (self.next(at, true), self.next(at, false)) else { return false };
        let (Some(back), Some(next)) = (self.node(back).map(|it| it.at), self.node(next).map(|it| it.at)) else {
            return false;
        };
        // The direction of the line from the point before to the one after.
        let whole = distance(back, next);
        let (mut one, mut two) = (distance(node.at, back) / 3.0, distance(node.at, next) / 3.0);
        let direction = match (node.before, node.after) {
            (Some(before), Some(after)) if distance(before, after) > 1.0e-6 => {
                (one, two) = (distance(node.at, before), distance(node.at, after));
                let length = distance(before, after);
                Point::new((after.x - before.x) / length, (after.y - before.y) / length)
            }
            _ if whole > 1.0e-6 => Point::new((next.x - back.x) / whole, (next.y - back.y) / whole),
            _ => return false,
        };
        if kind == NodeKind::Smooth {
            (one, two) = ((one + two) / 2.0, (one + two) / 2.0);
        }
        let Some(node) = self.node_mut(at) else { return false };
        node.before = Some(Point::new(node.at.x - direction.x * one, node.at.y - direction.y * one));
        node.after = Some(Point::new(node.at.x + direction.x * two, node.at.y + direction.y * two));
        true
    }

    /// Turns a handle a little, by which the point becomes a corner.
    fn move_apart(&mut self, at: NodeIndex) -> bool {
        let Some(node) = self.node_mut(at) else { return false };
        let Some(after) = node.after else { return false };
        let (x, y) = (after.x - node.at.x, after.y - node.at.y);
        let (sin, cos) = 2.0_f64.to_radians().sin_cos();
        node.after = Some(Point::new(node.at.x + x * cos - y * sin, node.at.y + x * sin + y * cos));
        true
    }

    /// Puts a point on the part that begins at `at`, without changing what it looks like.
    pub fn insert(&mut self, at: NodeIndex, t: f64) -> Option<NodeIndex> {
        let figure = self.figure_mut(at)?;
        let [from, one, two, to] = figure.segment(at.node)?;
        let is_curve = figure.is_curve(at.node);
        let count = figure.nodes.len();
        let node = if is_curve {
            let (a, b, c) = (between(from, one, t), between(one, two, t), between(two, to, t));
            let (d, e) = (between(a, b, t), between(b, c, t));
            figure.nodes[at.node].after = Some(a);
            figure.nodes[(at.node + 1) % count].before = Some(c);
            PathNode { at: between(d, e, t), before: Some(d), after: Some(e) }
        } else {
            PathNode { at: between(from, to, t), ..PathNode::default() }
        };
        figure.nodes.insert(at.node + 1, node);
        Some(NodeIndex { node: at.node + 1, ..at })
    }

    /// Takes a point away. A figure of which only one point would be left goes with it. `false` for
    /// the last figure, without which there is no shape.
    pub fn remove(&mut self, at: NodeIndex) -> bool {
        if self.node(at).is_none() {
            return false;
        }
        let is_last_figure = self.paths.iter().map(|path| path.figures.len()).sum::<usize>() == 1;
        let path = &mut self.paths[at.path];
        if path.figures[at.figure].nodes.len() > 2 {
            path.figures[at.figure].nodes.remove(at.node);
            return true;
        }
        if is_last_figure {
            return false;
        }
        path.figures.remove(at.figure);
        true
    }

    /// Takes the part away that begins at a point: a closed figure is open there, an open one is in
    /// two parts.
    pub fn remove_segment(&mut self, at: NodeIndex) -> bool {
        let Some(path) = self.paths.get_mut(at.path) else { return false };
        let Some(figure) = path.figures.get_mut(at.figure) else { return false };
        if at.node >= figure.segments() {
            return false;
        }
        if figure.is_closed {
            let next = (at.node + 1) % figure.nodes.len();
            figure.nodes.rotate_left(next);
            figure.is_closed = false;
            figure.trim();
            return true;
        }
        let mut rest = Figure { nodes: figure.nodes.split_off(at.node + 1), is_closed: false };
        figure.trim();
        rest.trim();
        let parts: Vec<Figure> =
            [std::mem::take(figure), rest].into_iter().filter(|figure| figure.nodes.len() > 1).collect();
        if parts.is_empty() {
            return false;
        }
        path.figures.splice(at.figure..=at.figure, parts);
        true
    }

    /// Makes a curve of the part that begins at a point, or a straight line.
    pub fn set_curved(&mut self, at: NodeIndex, is_curved: bool) -> bool {
        let Some(figure) = self.figure_mut(at) else { return false };
        let Some([from, _, _, to]) = figure.segment(at.node) else { return false };
        if figure.is_curve(at.node) == is_curved {
            return false;
        }
        let next = (at.node + 1) % figure.nodes.len();
        let handle = |t: f64| is_curved.then(|| between(from, to, t));
        figure.nodes[at.node].after = handle(1.0 / 3.0);
        figure.nodes[next].before = handle(2.0 / 3.0);
        true
    }

    /// Opens a closed figure at a point, which is then at both ends.
    pub fn open(&mut self, at: NodeIndex) -> Option<NodeIndex> {
        let figure = self.figure_mut(at).filter(|figure| figure.is_closed && at.node < figure.nodes.len())?;
        figure.nodes.rotate_left(at.node);
        let first = figure.nodes[0];
        figure.nodes.push(PathNode { after: None, ..first });
        figure.nodes[0].before = None;
        figure.is_closed = false;
        Some(NodeIndex { node: figure.nodes.len() - 1, ..at })
    }

    /// Joins the ends of a figure.
    pub fn close(&mut self, at: NodeIndex) -> bool {
        let Some(figure) = self.figure_mut(at).filter(|figure| !figure.is_closed && figure.nodes.len() > 2) else {
            return false;
        };
        figure.close();
        true
    }

    /// The part that is nearest to a point: where it begins, where on it that is (from 0 to 1), and
    /// how far away.
    pub fn nearest(&self, point: Point) -> Option<(NodeIndex, f64, f64)> {
        let mut best: Option<(NodeIndex, f64, f64)> = None;
        for (at, _) in self.nodes() {
            let Some([from, one, two, to]) = self.figure(at).and_then(|figure| figure.segment(at.node)) else {
                continue;
            };
            let on_curve = |t: f64| {
                let (a, b, c) = (between(from, one, t), between(one, two, t), between(two, to, t));
                between(between(a, b, t), between(b, c, t), t)
            };
            let is_curve = self.is_curve(at) == Some(true);
            let place = |t: f64| if is_curve { on_curve(t) } else { between(from, to, t) };
            // Coarse first, then finer around the best place.
            let (mut t, mut step) = (0.0, 1.0 / 16.0);
            let mut near = f64::INFINITY;
            for index in 0..=16 {
                let length = distance(place(f64::from(index) * step), point);
                if length < near {
                    (near, t) = (length, f64::from(index) * step);
                }
            }
            while step > 1.0e-4 {
                step /= 2.0;
                for other in [t - step, t + step] {
                    let length = distance(place(other.clamp(0.0, 1.0)), point);
                    if length < near {
                        (near, t) = (length, other.clamp(0.0, 1.0));
                    }
                }
            }
            if best.is_none_or(|(_, _, known)| near < known) {
                best = Some((at, t, near));
            }
        }
        best
    }
}

impl Figure {
    /// The ends of an open figure have no handle on their outer side.
    fn trim(&mut self) {
        if let Some(first) = self.nodes.first_mut() {
            first.before = None;
        }
        if let Some(last) = self.nodes.last_mut() {
            last.after = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::PresetShape;

    fn outline(name: &str) -> Outline {
        Outline::new(&PresetShape::from_name(name).unwrap().definition().evaluate(100.0, 100.0, &[]).paths)
    }

    fn at(node: usize) -> NodeIndex {
        NodeIndex { node, ..NodeIndex::default() }
    }

    fn figure(outline: &Outline) -> &Figure {
        &outline.paths[0].figures[0]
    }

    /// The bounds and the kinds of the parts stay the same on the way to points and back.
    #[test]
    fn every_shape_survives_the_way_to_points() {
        for shape in PresetShape::all() {
            let paths = shape.definition().evaluate(120.0, 80.0, &[]).paths;
            let back = Outline::new(&paths).to_paths();
            for (one, two) in paths.iter().filter(|path| path.commands.len() > 1).zip(&back) {
                let (one, two) = (one.bounds().unwrap(), two.bounds().unwrap());
                let differs = (one.x - two.x).abs() + (one.y - two.y).abs() + (one.width - two.width).abs();
                assert!(differs < 0.01, "{}: {one:?} {two:?}", shape.name());
            }
            assert_eq!(Outline::new(&back).to_paths(), back, "{}", shape.name());
        }
    }

    #[test]
    fn a_closed_figure_has_its_first_point_once() {
        let (square, circle) = (outline("rect"), outline("ellipse"));
        assert_eq!((figure(&square).nodes.len(), figure(&square).segments()), (4, 4));
        assert_eq!(figure(&circle).nodes.len(), 4);
        assert!(figure(&circle).nodes.iter().all(|node| node.kind() == NodeKind::Smooth));
        assert!(figure(&square).nodes.iter().all(|node| node.kind() == NodeKind::Corner));
    }

    #[test]
    fn handles_follow_each_other() {
        let mut circle = outline("ellipse");
        let node = *circle.node(at(0)).unwrap();
        let to = Point::new(node.at.x + 20.0, node.at.y);
        assert!(circle.move_handle(at(0), true, to, NodeKind::Smooth));
        let moved = circle.node(at(0)).unwrap();
        assert_eq!(moved.before, Some(Point::new(node.at.x - 20.0, node.at.y)));
        assert!(circle.move_handle(at(0), true, Point::new(0.0, 0.0), NodeKind::Corner));
        assert_eq!(circle.node(at(0)).unwrap().before, Some(Point::new(node.at.x - 20.0, node.at.y)));
        assert_eq!(circle.node(at(0)).unwrap().kind(), NodeKind::Corner);
        assert!(circle.set_kind(at(0), NodeKind::Straight));
        assert_ne!(circle.node(at(0)).unwrap().kind(), NodeKind::Corner);
        assert!(circle.set_kind(at(0), NodeKind::Corner));
        assert_eq!(circle.node(at(0)).unwrap().kind(), NodeKind::Corner);
        let mut square = outline("rect");
        assert!(square.set_kind(at(1), NodeKind::Smooth));
        assert_eq!(square.node(at(1)).unwrap().kind(), NodeKind::Smooth);
        assert_eq!((square.is_curve(at(0)), square.is_curve(at(2))), (Some(true), Some(false)));
    }

    #[test]
    fn points_come_and_go() {
        let mut circle = outline("ellipse");
        let before = circle.to_paths()[0].bounds().unwrap();
        let added = circle.insert(at(1), 0.3).unwrap();
        assert_eq!((added, figure(&circle).nodes.len()), (at(2), 5));
        let after = circle.to_paths()[0].bounds().unwrap();
        assert!((before.width - after.width).abs() < 1.0e-6 && (before.y - after.y).abs() < 1.0e-6);
        assert!(circle.remove(added));
        assert_eq!(figure(&circle).nodes.len(), 4);

        let mut square = outline("rect");
        assert!(square.remove(at(0)) && square.remove(at(0)) && !square.remove(at(0)));
        let (found, t, distance) = outline("rect").nearest(Point::new(50.0, -4.0)).unwrap();
        assert_eq!(found, at(0));
        assert!((t - 0.5).abs() < 0.001 && (distance - 4.0).abs() < 0.001);
    }

    #[test]
    fn figures_are_opened_and_closed() {
        let mut square = outline("rect");
        let end = square.open(at(2)).unwrap();
        assert_eq!((end.node, figure(&square).is_closed), (4, false));
        assert!(square.close(end) && figure(&square).nodes.len() == 4);
        assert!(square.remove_segment(at(0)));
        assert_eq!((figure(&square).is_closed, figure(&square).segments()), (false, 3));
        assert!(square.remove_segment(at(1)));
        assert_eq!(square.paths[0].figures.len(), 2);
        assert!(!square.close(at(0)), "a line cannot be closed");
        assert!(square.set_curved(at(0), true) && !square.set_curved(at(0), true));
    }
}
