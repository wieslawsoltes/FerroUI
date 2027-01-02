//! The algorithm of the lines and arrows between nodes (`conn`). They are made when everything else
//! has its place.

use super::cycle::reach;
use super::solve::{finite, Length2, Solver};
use crate::model::{AlgorithmKind, ConstraintKind, ConstraintOperator, ParameterKind, PointKind};
use ferroui_drawingml::geometry::{PathCommand, PathFill, ShapePath};
use ferroui_geometry::Point;
use ferroui_openxml::SmallStr;

/// The room at both ends of an arrow that no constraint gives, as parts of the distance.
const BEGIN_PADDING: f64 = 0.25;
const END_PADDING: f64 = 0.22;
/// An arc is made of curves of at most this many degrees.
const ARC_STEP: f64 = 45.0;

/// A node with its place in the frame, in millimetres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Placed {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Placed {
    pub fn center(&self) -> Length2 {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    fn size(&self) -> Length2 {
        (self.width, self.height)
    }

    fn holds(&self, (x, y): Length2) -> bool {
        (self.x..=self.x + self.width).contains(&x) && (self.y..=self.y + self.height).contains(&y)
    }
}

/// What a connector looks like.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ConnectorShape {
    /// A block arrow: a preset shape, turned clockwise by an angle in degrees.
    Arrow {
        shape: SmallStr,
        angle: f64,
        stem: f64,
    },
    /// A block arrow or a band along a circle: a preset shape with its adjustments. Its box is the
    /// one around the whole circle.
    Round {
        shape: &'static str,
        adjusts: Vec<(&'static str, f64)>,
    },
    /// Lines or curves through the frame, in millimetres.
    Path {
        commands: Vec<PathCommand>,
        is_closed: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Connector {
    pub shape: ConnectorShape,
    /// The box of an arrow before it is turned, or the one around the lines.
    pub place: Placed,
    /// The middle of the way, where a text goes.
    pub middle: Length2,
    /// Whether there are arrowheads on the line.
    pub begins_with_arrow: bool,
    pub ends_with_arrow: bool,
    /// From node to node.
    pub distance: f64,
}

/// A place at the edge of a node where a line can start or end, and the way out of the node.
#[derive(Clone, Copy, Debug)]
struct Site {
    point: Length2,
    out: Length2,
}

fn site(name: &str, place: &Placed) -> Option<Site> {
    let (left, right) = (place.x, place.x + place.width);
    let (top, bottom) = (place.y, place.y + place.height);
    let (center, middle) = place.center();
    let (point, out) = match name {
        "tCtr" => ((center, top), (0.0, -1.0)),
        "bCtr" => ((center, bottom), (0.0, 1.0)),
        "midL" => ((left, middle), (-1.0, 0.0)),
        "midR" => ((right, middle), (1.0, 0.0)),
        "tL" => ((left, top), (0.0, -1.0)),
        "tR" => ((right, top), (0.0, -1.0)),
        "bL" => ((left, bottom), (0.0, 1.0)),
        "bR" => ((right, bottom), (0.0, 1.0)),
        "ctr" => ((center, middle), (0.0, 0.0)),
        _ => return None,
    };
    Some(Site { point, out })
}

fn minus(one: Length2, two: Length2) -> Length2 {
    (one.0 - two.0, one.1 - two.1)
}

fn along(from: Length2, direction: Length2, length: f64) -> Length2 {
    (from.0 + direction.0 * length, from.1 + direction.1 * length)
}

fn unit(vector: Length2) -> Option<Length2> {
    let length = vector.0.hypot(vector.1);
    (length > 1e-6 && length.is_finite()).then_some((vector.0 / length, vector.1 / length))
}

impl Solver<'_> {
    /// The nodes that a connector goes from and to.
    fn ends(&self, connector: usize) -> Option<(usize, usize)> {
        let found = self.node(connector);
        let parameter = |kind| found.parameter(kind).filter(|name| !name.is_empty());
        let names = (
            parameter(ParameterKind::SourceNode),
            parameter(ParameterKind::DestinationNode),
        );
        let context = &self.graph.nodes[found.context];
        let siblings = context
            .parent
            .map(|parent| &self.graph.nodes[parent].children);
        let sibling = |offset: isize| {
            siblings?
                .get(context.place.checked_add_signed(offset)?)
                .copied()
        };
        let parent = found.parent?;
        let is_in_line = matches!(
            self.node(parent).kind(),
            AlgorithmKind::Linear | AlgorithmKind::Snake | AlgorithmKind::Cycle
        );
        if context.kind == PointKind::SiblingTransition && is_in_line {
            // The nodes on both sides of it, as they stand in the layout.
            let children = self.placed_children(parent);
            let is_node = |&&child: &&usize| {
                let kind = self.graph.nodes[self.node(child).context].kind;
                matches!(kind, PointKind::Node | PointKind::Assistant)
            };
            let before = children
                .iter()
                .filter(is_node)
                .rfind(|&&child| child < connector);
            let after = children
                .iter()
                .filter(is_node)
                .find(|&&child| child > connector);
            let first = self.graph.nodes[found.context].parent.and_then(|parent| {
                // A circle ends where it began, and not in its middle.
                children.iter().filter(is_node).find(|&&child| {
                    self.graph.nodes[self.node(child).context].parent == Some(parent)
                })
            });
            let (before, after) = (*before?, *after.or(first)?);
            let inner = |node: usize, name: Option<&str>| {
                name.and_then(|name| {
                    (node..self.tree.nodes[node].end)
                        .find(|&one| *self.node(one).definition.name == *name)
                })
                .unwrap_or(node)
            };
            let ends = (inner(before, names.0), inner(after, names.1));
            return (ends.0 != ends.1).then_some(ends);
        }
        // Nodes beside the connector that stand for no point, such as the ends of an arc.
        if let (PointKind::Document | PointKind::Node, (Some(from), Some(to))) =
            (context.kind, names)
        {
            let siblings = self.tree.siblings(connector).iter().copied();
            let named = |name: &str| {
                let is_named = |&node: &usize| *self.node(node).definition.name == *name;
                siblings.clone().find(is_named)
            };
            if let (Some(from), Some(to)) = (named(from), named(to)) {
                return (from != to).then_some((from, to));
            }
        }
        let (source, destination) = match context.kind {
            PointKind::ParentTransition => (context.parent?, sibling(1)?),
            PointKind::SiblingTransition => {
                let first = || {
                    let all = siblings?.iter();
                    all.copied()
                        .find(|&one| self.graph.nodes[one].kind != PointKind::ParentTransition)
                };
                (sibling(-1)?, sibling(2).or_else(first)?)
            }
            _ => (context.parent?, found.context),
        };
        // A name can also be that of a node beside the connector.
        let beside = |name: Option<&str>, point: usize| {
            let nodes = self.by_context.get(point).into_iter().flatten();
            let is_named =
                |node: usize| name.is_some_and(|name| *self.node(node).definition.name == *name);
            if nodes.copied().any(is_named) {
                return None;
            }
            self.tree
                .siblings(connector)
                .iter()
                .copied()
                .find(|&node| is_named(node))
        };
        let shown = |point, name| beside(name, point).or_else(|| self.shown_as(point, name));
        let ends = (shown(source, names.0)?, shown(destination, names.1)?);
        (ends.0 != ends.1).then_some(ends)
    }

    /// The layout node that shows a point of the data: the one of a name, or the first one that is
    /// seen.
    fn shown_as(&self, point: usize, name: Option<&str>) -> Option<usize> {
        let nodes = || {
            let all = self.by_context.get(point).into_iter().flatten().copied();
            all.filter(|&node| self.node(node).kind() != AlgorithmKind::Connector)
        };
        let named =
            name.and_then(|name| nodes().find(|&node| *self.node(node).definition.name == *name));
        named.or_else(|| {
            nodes().find(|&node| {
                self.node(node).has_visible_shape() || self.node(node).kind() == AlgorithmKind::Text
            })
        })
    }

    /// Finds the length of the ways that constraints make equal: that of the shortest one.
    pub(crate) fn share_distances(&mut self, places: &[Placed]) {
        let tree = self.tree;
        for one in tree.constraints.iter().flatten() {
            let constraint = &one.constraint;
            if constraint.kind != ConstraintKind::ConnectionDistance
                || constraint.operator != ConstraintOperator::Equal
            {
                continue;
            }
            let length = |node: usize| {
                let (source, destination) = self.ends(node)?;
                let (from, to) = (places[source], places[destination]);
                let (begin, end) = self.sites(node, (source, from), (destination, to));
                let way = minus(end.point, begin.point);
                Some(way.0.hypot(way.1))
            };
            let connectors = one.targets.iter().map(|&target| target as usize);
            let connectors: Vec<usize> = connectors
                .filter(|&node| self.node(node).kind() == AlgorithmKind::Connector)
                .collect();
            let lengths = connectors.iter().filter_map(|&node| length(node));
            let shortest = lengths.fold(f64::INFINITY, f64::min);
            if shortest.is_finite() {
                for node in connectors {
                    self.distances[node] = Some(shortest);
                }
            }
        }
    }

    /// The shape of a connector between nodes that have their places.
    pub(crate) fn connector(&mut self, node: usize, places: &[Placed]) -> Option<Connector> {
        let (source, destination) = self.ends(node)?;
        let (from, to) = (places[source], places[destination]);
        let found = self.node(node);
        let parameter = |kind| found.parameter(kind);
        let route = parameter(ParameterKind::ConnectionRoute).unwrap_or("stra");
        let is_line = parameter(ParameterKind::Dimension) == Some("1D");
        let is_curve = matches!(route, "curve" | "longCurve");
        let circle = self.circle(node).filter(|_| is_curve);
        let arrows = (
            parameter(ParameterKind::BeginStyle) == Some("arr"),
            parameter(ParameterKind::EndStyle) != Some("noArr"),
        );
        if let (Some(middle), Some(parent)) = (circle, found.parent) {
            let center = (places[parent].x + middle.0, places[parent].y + middle.1);
            let arc = self.arc_between(node, (source, from), (destination, to), center)?;
            return self.arc(node, arc, is_line, arrows);
        }

        let (begin, end) = self.sites(node, (source, from), (destination, to));
        let way = minus(end.point, begin.point);
        let whole = way.0.hypot(way.1);
        // Connectors of equal length are all as long as the shortest one, in the middle of their way.
        let distance = self.distances[node].map_or(whole, |distance| distance.min(whole));
        self.set(node, ConstraintKind::ConnectionDistance, distance);
        self.apply(node);
        if is_curve {
            let corner = found
                .parent
                .map(|parent| (places[parent].x, places[parent].y));
            let ends = (begin.point, end.point);
            if let Some(arc) = self.arc_of_diameter(node, ends, corner, route == "longCurve") {
                return self.arc(node, arc, is_line, arrows);
            }
        }
        let length = |kind| self.value(node, kind).filter(|value| value.is_finite());
        let padding =
            |kind, part: f64| length(kind).unwrap_or(if is_line { 0.0 } else { distance * part });
        let begin_padding = padding(ConstraintKind::BeginPadding, BEGIN_PADDING);
        let end_padding = padding(ConstraintKind::EndPadding, END_PADDING);
        let direction = unit(way)?;
        if !is_line {
            let extent = self.extent(node);
            let long = distance - begin_padding - end_padding;
            if long <= 0.0 {
                return None;
            }
            let head = length(ConstraintKind::ArrowheadHeight).filter(|head| *head > 0.0);
            let high = head.unwrap_or(finite(extent.1, 0.0));
            let before = (whole - distance) / 2.0 + begin_padding;
            let middle = along(begin.point, direction, before + long / 2.0);
            let stem = length(ConstraintKind::StemThickness).filter(|_| high > 0.0);
            // A shape of its own can be turned, such as a triangle that points to the right then.
            let template = found.shape.filter(|shape| {
                let kind = shape.kind.as_deref();
                kind.is_some_and(|kind| kind != "conn" && kind != "none")
            });
            let (shape, turn) = match template.and_then(|shape| shape.kind.clone()) {
                Some(kind) => (kind, template.map_or(0.0, |shape| shape.rotation)),
                None => (arrow_shape(arrows).into(), 0.0),
            };
            let is_across = (turn / 90.0).round().rem_euclid(2.0) == 1.0;
            let size = if is_across {
                (high, long)
            } else {
                (long, high)
            };
            return Some(Connector {
                shape: ConnectorShape::Arrow {
                    shape,
                    angle: (way.1.atan2(way.0).to_degrees() + turn).rem_euclid(360.0),
                    stem: stem.map_or(0.6, |stem| (stem / high).clamp(0.0, 1.0)),
                },
                place: Placed {
                    x: middle.0 - size.0 / 2.0,
                    y: middle.1 - size.1 / 2.0,
                    width: size.0,
                    height: size.1,
                },
                middle,
                begins_with_arrow: false,
                ends_with_arrow: false,
                distance,
            });
        }

        let points = match route {
            "bend" => {
                let bend = length(ConstraintKind::BendDistance);
                bend_route(begin, end, parameter(ParameterKind::BendPoint), bend)
            }
            _ => vec![begin.point, end.point],
        };
        let points = shorten(points, begin_padding, end_padding);
        if points.len() < 2 {
            return None;
        }
        let middle = middle_of(&points);
        let mut commands = vec![PathCommand::MoveTo(to_point(points[0]))];
        if matches!(route, "curve" | "longCurve") {
            // A curve that leaves and enters the nodes straight.
            let (start, stop) = (points[0], points[points.len() - 1]);
            let bow = distance * 0.4;
            let first = along(start, begin.out, bow);
            let second = along(stop, end.out, bow);
            commands.push(PathCommand::CubicTo(
                to_point(first),
                to_point(second),
                to_point(stop),
            ));
        } else {
            commands.extend(
                points[1..]
                    .iter()
                    .map(|&point| PathCommand::LineTo(to_point(point))),
            );
        }
        Some(Self::path(commands, middle, arrows, distance, false))
    }

    fn path(
        commands: Vec<PathCommand>,
        middle: Length2,
        arrows: (bool, bool),
        distance: f64,
        is_closed: bool,
    ) -> Connector {
        let path = ShapePath {
            commands,
            fill: if is_closed {
                PathFill::Normal
            } else {
                PathFill::None
            },
            is_stroked: true,
            is_extrusion_allowed: false,
        };
        let bounds = path.bounds().unwrap_or_default();
        Connector {
            place: Placed {
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
            },
            shape: ConnectorShape::Path {
                commands: path.commands,
                is_closed,
            },
            middle,
            begins_with_arrow: arrows.0 && !is_closed,
            ends_with_arrow: arrows.1 && !is_closed,
            distance,
        }
    }

    /// Where a connector starts and ends. Of several places the nearest two are taken.
    fn sites(&self, node: usize, from: (usize, Placed), to: (usize, Placed)) -> (Site, Site) {
        let found = self.node(node);
        let way = minus(to.1.center(), from.1.center());
        let direction = unit(way).unwrap_or((1.0, 0.0));
        let automatic = |(node, place): (usize, Placed), out: Length2| {
            let length = reach(place.size(), self.is_round(node), out);
            Site {
                point: along(place.center(), out, length),
                out,
            }
        };
        let back = (-direction.0, -direction.1);
        // Two nodes on a circle have two arrows, each on its side of the line between them.
        let radial = |(node, place): (usize, Placed), out: Length2, side: Length2| {
            let size = place.size();
            let shift = size.0.min(size.1) * 0.3;
            let point = along(place.center(), side, shift);
            let whole = reach(size, self.is_round(node), out);
            let length = if self.is_round(node) {
                (whole * whole - shift * shift).max(0.0).sqrt()
            } else {
                whole
            };
            Site {
                point: along(point, out, length),
                out,
            }
        };
        let side = (direction.1, -direction.0);
        let is_bent = matches!(
            found.parameter(ParameterKind::ConnectionRoute),
            Some("bend" | "curve" | "longCurve")
        );
        let list = |kind, end: (usize, Placed), out: Length2| -> Vec<Site> {
            let names = found.parameter(kind).unwrap_or("auto");
            let sites: Vec<Site> = names
                .split_whitespace()
                .filter_map(|name| match name {
                    "radial" => Some(radial(end, out, side)),
                    name => site(name, &end.1),
                })
                .collect();
            if !sites.is_empty() {
                return sites;
            }
            if is_bent {
                // A line with corners leaves in one of the four directions.
                let is_across = direction.0.abs() >= direction.1.abs();
                let name = match (is_across, if is_across { out.0 } else { out.1 } >= 0.0) {
                    (true, true) => "midR",
                    (true, false) => "midL",
                    (false, true) => "bCtr",
                    (false, false) => "tCtr",
                };
                return site(name, &end.1).into_iter().collect();
            }
            vec![automatic(end, out)]
        };
        let begins = list(ParameterKind::BeginPoints, from, direction);
        let ends = list(ParameterKind::EndPoints, to, back);
        let mut best = (begins[0], ends[0]);
        let mut shortest = f64::INFINITY;
        for &begin in &begins {
            for &end in &ends {
                let way = minus(end.point, begin.point);
                let length = way.0.hypot(way.1);
                if length < shortest - 1e-6 {
                    (best, shortest) = ((begin, end), length);
                }
            }
        }
        best
    }

    /// The part of the circle that the nodes are on between two of them.
    fn arc_between(
        &self,
        node: usize,
        from: (usize, Placed),
        to: (usize, Placed),
        center: Length2,
    ) -> Option<Arc> {
        let start = minus(from.1.center(), center);
        let stop = minus(to.1.center(), center);
        let radius = start.0.hypot(start.1);
        if radius < 1e-3 || !radius.is_finite() {
            return None;
        }
        let parent = self.node(node).parent?;
        let is_backward = self
            .node(parent)
            .parameter(ParameterKind::SpanAngle)
            .is_some_and(|span| span.trim().starts_with('-'));
        let whole = Arc::between(center, radius, angle(start), angle(stop), is_backward);
        // Where the circle leaves the first node and reaches the second one.
        let is_in = |(node, place): (usize, Placed), at: Length2| {
            if !self.is_round(node) {
                return place.holds(at);
            }
            let (x, y) = minus(at, place.center());
            let (wide, high) = (place.width / 2.0, place.height / 2.0);
            wide > 0.0 && high > 0.0 && (x / wide).powi(2) + (y / high).powi(2) <= 1.0
        };
        const SAMPLES: u32 = 256;
        let at = |index: u32| {
            whole.begin + (whole.end - whole.begin) * f64::from(index) / f64::from(SAMPLES)
        };
        let first = (0..SAMPLES).find(|&index| !is_in(from, whole.point(at(index))))?;
        let last = (first..=SAMPLES)
            .rev()
            .find(|&index| !is_in(to, whole.point(at(index))))?;
        Some(Arc {
            begin: at(first),
            end: at(last),
            ..whole
        })
    }

    /// The arc between two points on a circle that the constraints of the connector give. The circle
    /// goes the other way round when its diameter is negative.
    fn arc_of_diameter(
        &self,
        node: usize,
        (from, to): (Length2, Length2),
        corner: Option<Length2>,
        is_long: bool,
    ) -> Option<Arc> {
        let value = |kind| self.value(node, kind).filter(|value| value.is_finite());
        let diameter = value(ConstraintKind::Diameter).filter(|diameter| *diameter != 0.0)?;
        let is_backward = diameter < 0.0;
        let way = minus(to, from);
        // A whole circle needs to say where it is.
        let middle = value(ConstraintKind::Left)
            .zip(value(ConstraintKind::Top))
            .zip(corner);
        let center = match middle.filter(|_| unit(way).is_none()) {
            Some(((left, top), corner)) => (corner.0 + left, corner.1 + top),
            None => {
                let half = way.0.hypot(way.1) / 2.0;
                let direction = unit(way)?;
                let radius = (diameter.abs() / 2.0).max(half);
                let away = (radius * radius - half * half).max(0.0).sqrt();
                let side = if is_backward == is_long { away } else { -away };
                let middle = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
                along(middle, (-direction.1, direction.0), side)
            }
        };
        let (start, stop) = (minus(from, center), minus(to, center));
        let radius = (start.0.hypot(start.1) + stop.0.hypot(stop.1)) / 2.0;
        (radius > 1e-3 && radius.is_finite())
            .then(|| Arc::between(center, radius, angle(start), angle(stop), is_backward))
    }

    /// A connector along a part of a circle.
    fn arc(
        &mut self,
        node: usize,
        arc: Arc,
        is_line: bool,
        arrows: (bool, bool),
    ) -> Option<Connector> {
        let (center, radius) = (arc.center, arc.radius);
        // An arrow that only points back is one that goes the other way.
        let is_turned = !is_line && arrows == (true, false);
        let (begin, end) = if is_turned {
            (arc.end, arc.begin)
        } else {
            (arc.begin, arc.end)
        };
        let distance = (end - begin).abs().to_radians() * radius;
        if distance < 1e-3 {
            return None;
        }
        self.set(node, ConstraintKind::ConnectionDistance, distance);
        self.apply(node);
        let value = |kind| {
            self.value(node, kind)
                .filter(|value: &f64| value.is_finite())
        };
        let padding = |kind, part: f64| value(kind).unwrap_or(distance * part).clamp(0.0, distance);
        let (before, behind) = if is_line {
            (0.05, 0.05)
        } else {
            (BEGIN_PADDING, END_PADDING)
        };
        let before = padding(ConstraintKind::BeginPadding, before) / distance;
        let behind = padding(ConstraintKind::EndPadding, behind) / distance;
        if before + behind >= 0.98 {
            return None;
        }
        let whole = end - begin;
        let (begin, end) = (begin + whole * before, end - whole * behind);
        let middle = arc.point((begin + end) / 2.0);
        if is_line {
            let mut commands = vec![PathCommand::MoveTo(to_point(arc.point(begin)))];
            arc_to(&mut commands, center, radius, begin, end);
            return Some(Self::path(commands, middle, arrows, distance, false));
        }
        // Office makes the stem thinner and the head wider than the node is high, and the middle of
        // both is a little inside of the circle.
        let high = finite(self.extent(node).1, 0.0).min(radius);
        let head_width = value(ConstraintKind::ArrowheadHeight);
        let has_head = arrows.0 || arrows.1;
        let (stem, thickness, inside) = match head_width {
            Some(width) => (high, high + width * 4.0 / 3.0, 0.0),
            None if has_head => (high * 0.6, high * 1.4, high * 0.05),
            None => (high * 0.6, high * 0.6, high * 0.15),
        };
        let stem = value(ConstraintKind::StemThickness).unwrap_or(stem);
        let (stem, thickness) = (stem.min(thickness), thickness.min(radius));
        let head = value(ConstraintKind::ArrowheadWidth).unwrap_or(match head_width {
            Some(_) => thickness * 0.4,
            None => high * 0.5,
        });
        let head = 2.0 * (head / (2.0 * radius)).clamp(0.0, 1.0).asin();
        let head = head.to_degrees().min((end - begin).abs() * 0.6);
        let round = radius - inside + thickness / 2.0;
        let (stem, wide) = (stem / (2.0 * round), thickness / (4.0 * round));
        // The ends in the direction of a clock.
        let (first, last) = if whole < 0.0 {
            (end, begin)
        } else {
            (begin, end)
        };
        let (shape, first, last) = match arrows {
            (false, false) => ("blockArc", first, last),
            (true, true) => ("leftRightCircularArrow", first + head, last - head),
            _ if whole < 0.0 => ("leftCircularArrow", last, first + head),
            _ => ("circularArrow", first, last - head),
        };
        let angle = |angle: f64| (angle.rem_euclid(360.0) * 60_000.0).min(21_599_999.0);
        let adjusts = match shape {
            "blockArc" => vec![
                ("adj1", angle(first)),
                ("adj2", angle(last)),
                ("adj3", stem * 100_000.0),
            ],
            _ => vec![
                ("adj1", stem * 100_000.0),
                ("adj2", head * 60_000.0),
                ("adj3", angle(last)),
                ("adj4", angle(first)),
                ("adj5", wide * 100_000.0),
            ],
        };
        Some(Connector {
            shape: ConnectorShape::Round { shape, adjusts },
            place: Placed {
                x: center.0 - round,
                y: center.1 - round,
                width: round * 2.0,
                height: round * 2.0,
            },
            middle,
            begins_with_arrow: false,
            ends_with_arrow: false,
            distance,
        })
    }
}

/// A part of a circle. The angles are in degrees from the right, clockwise.
#[derive(Clone, Copy, Debug)]
struct Arc {
    center: Length2,
    radius: f64,
    begin: f64,
    end: f64,
}

impl Arc {
    fn between(center: Length2, radius: f64, begin: f64, end: f64, is_backward: bool) -> Self {
        let sweep = if is_backward {
            -(begin - end).rem_euclid(360.0)
        } else {
            (end - begin).rem_euclid(360.0)
        };
        let sweep = if sweep.abs() < 1e-3 { 360.0 } else { sweep };
        Self {
            center,
            radius,
            begin,
            end: begin + sweep,
        }
    }

    fn point(&self, angle: f64) -> Length2 {
        let (sin, cos) = angle.to_radians().sin_cos();
        (
            self.center.0 + cos * self.radius,
            self.center.1 + sin * self.radius,
        )
    }
}

fn angle((x, y): Length2) -> f64 {
    y.atan2(x).to_degrees()
}

fn arrow_shape(arrows: (bool, bool)) -> &'static str {
    match arrows {
        (false, true) => "rightArrow",
        (true, true) => "leftRightArrow",
        (true, false) => "leftArrow",
        (false, false) => "rect",
    }
}

fn to_point((x, y): Length2) -> Point {
    Point::new(x, y)
}

/// Adds the curves of an arc from an angle to another one.
fn arc_to(commands: &mut Vec<PathCommand>, center: Length2, radius: f64, begin: f64, end: f64) {
    let count = ((end - begin).abs() / ARC_STEP).ceil().clamp(1.0, 16.0);
    let step = (end - begin) / count;
    // How long the handles of a curve are that follows a circle.
    let handle = 4.0 / 3.0 * (step.to_radians() / 4.0).tan() * radius;
    for index in 0..count as usize {
        let from = begin + step * index as f64;
        let (sin, cos) = from.to_radians().sin_cos();
        let (next_sin, next_cos) = (from + step).to_radians().sin_cos();
        let first = (
            center.0 + cos * radius - sin * handle,
            center.1 + sin * radius + cos * handle,
        );
        let end = (center.0 + next_cos * radius, center.1 + next_sin * radius);
        let second = (end.0 + next_sin * handle, end.1 - next_cos * handle);
        commands.push(PathCommand::CubicTo(
            to_point(first),
            to_point(second),
            to_point(end),
        ));
    }
}

/// A line that only goes across and down.
fn bend_route(begin: Site, end: Site, place: Option<&str>, distance: Option<f64>) -> Vec<Length2> {
    let (start, stop) = (begin.point, end.point);
    let is_down = |out: Length2| out.1.abs() > out.0.abs();
    let (from, to) = (is_down(begin.out), is_down(end.out));
    if from != to {
        let corner = if from {
            (start.0, stop.1)
        } else {
            (stop.0, start.1)
        };
        return vec![start, corner, stop];
    }
    // The lines are turned so that both ends go down.
    let turn = |point: Length2| if from { point } else { (point.1, point.0) };
    let (first, last) = (turn(start), turn(stop));
    if (first.0 - last.0).abs() < 1e-3 {
        return vec![start, stop];
    }
    let whole = last.1 - first.1;
    let limit = whole.abs();
    let distance = distance.map_or(limit / 2.0, |distance| distance.clamp(0.0, limit));
    let level = match place {
        Some("end") => last.1 - distance * whole.signum(),
        Some("beg") => first.1 + distance * whole.signum(),
        _ => first.1 + whole / 2.0,
    };
    vec![start, turn((first.0, level)), turn((last.0, level)), stop]
}

/// Takes lengths from both ends of a line.
fn shorten(mut points: Vec<Length2>, begin: f64, end: f64) -> Vec<Length2> {
    for length in [begin, end] {
        // The far end is done after the points were turned around.
        let mut left = length;
        while left > 0.0 && points.len() >= 2 {
            let way = minus(points[1], points[0]);
            let long = way.0.hypot(way.1);
            if long > left {
                points[0] = along(points[0], (way.0 / long, way.1 / long), left);
                left = 0.0;
            } else {
                left -= long;
                points.remove(0);
            }
        }
        points.reverse();
    }
    points
}

/// The point in the middle of the way along a line.
fn middle_of(points: &[Length2]) -> Length2 {
    let length = |pair: &[Length2]| {
        let way = minus(pair[1], pair[0]);
        way.0.hypot(way.1)
    };
    let mut left = points.windows(2).map(length).sum::<f64>() / 2.0;
    for pair in points.windows(2) {
        let long = length(pair);
        if long >= left && long > 0.0 {
            let way = minus(pair[1], pair[0]);
            return along(pair[0], (way.0 / long, way.1 / long), left);
        }
        left -= long;
    }
    points[0]
}
