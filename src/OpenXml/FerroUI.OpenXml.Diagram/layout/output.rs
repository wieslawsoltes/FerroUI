//! Turns the placed layout nodes into shapes.

use super::connector::{Connector, ConnectorShape, Placed};
use super::graph::Graph;
use super::look::{LabelPlace, Looks};
use super::solve::{is_vertical, Length2, Solver};
use super::tree::Tree;
use super::{DiagramLayout, ShapeSource, EMU};
use crate::model::{AlgorithmKind, ChildOrder, ParameterKind, PointKind};
use crate::Diagram;
use ferroui_drawingml::diagram::DiagramShape;
use ferroui_drawingml::geometry::{GeometryDefinition, PathFill, PresetShape, ShapePath};
use ferroui_drawingml::line::{ArrowKind, LineEnd};
use ferroui_drawingml::properties::{Geometry, PresetGeometry, ShapeProperties, ThemeContext};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::Point;
use ferroui_openxml::SmallStr;
use std::collections::HashMap;
use std::sync::Arc;

/// The labels of the layout nodes, and the place of each node among those with its label.
pub(crate) struct LabelPlaces {
    pub labels: Vec<SmallStr>,
    pub places: Vec<LabelPlace>,
}

/// The label of a layout node: its own one, or the one that Office takes for its kind.
fn label_of(graph: &Graph, tree: &Tree<'_>, labels: &[SmallStr], node: usize) -> SmallStr {
    let node = &tree.nodes[node];
    if let Some(label) = &node.definition.style_label {
        return label.clone();
    }
    // The text on a connector is as the connector.
    let connector = node
        .parent
        .filter(|&parent| tree.nodes[parent].kind() == AlgorithmKind::Connector);
    if let Some(label) = connector.and_then(|connector| labels.get(connector)) {
        return label.clone();
    }
    let context = &graph.nodes[node.context];
    let level = context.depth.clamp(1, 4);
    if context.kind == PointKind::Assistant && node.kind() != AlgorithmKind::Connector {
        return format!("asst{}", context.depth.saturating_sub(1).min(4)).into();
    }
    let dimension = match node.parameter(ParameterKind::Dimension) {
        Some("1D") => "1D",
        _ => "2D",
    };
    match context.kind {
        PointKind::SiblingTransition => format!("sibTrans{dimension}1").into(),
        PointKind::ParentTransition => format!("parChTrans{dimension}{level}").into(),
        _ if node.kind() == AlgorithmKind::Connector => {
            format!("parChTrans{dimension}{level}").into()
        }
        _ => format!("node{level}").into(),
    }
}

/// Counts the shapes of each label. Shapes that cannot be seen do not count.
pub(crate) fn label_places(graph: &Graph, tree: &Tree<'_>) -> LabelPlaces {
    let mut counts: HashMap<SmallStr, usize> = HashMap::new();
    let mut labels = Vec::with_capacity(tree.nodes.len());
    let mut places = Vec::with_capacity(tree.nodes.len());
    for (index, node) in tree.nodes.iter().enumerate() {
        let label = label_of(graph, tree, &labels, index);
        let count = counts.entry(label.clone()).or_default();
        let has_shape = node.shape.is_some_and(|shape| shape.kind.is_some());
        let mut index = *count;
        if node.has_visible_shape() {
            *count += 1;
        } else if has_shape {
            // It looks like the shape before it.
            index = index.saturating_sub(1);
        }
        labels.push(label);
        places.push(LabelPlace { index, count: 0 });
    }
    for (place, label) in places.iter_mut().zip(&labels) {
        place.count = counts.get(label).copied().unwrap_or(0);
    }
    LabelPlaces { labels, places }
}

/// Office cuts off the parts of an EMU.
fn emu(length: f64) -> i64 {
    (length * EMU + 1e-4).floor() as i64
}

fn bounds(place: &Placed) -> EmuRect {
    EmuRect::new(
        emu(place.x),
        emu(place.y),
        emu(place.width),
        emu(place.height),
    )
}

/// How much room there is to the node beside another one in a line: that of what is between them.
fn neighbor_room(solver: &Solver<'_>, node: usize) -> Length2 {
    let (scale, size) = (solver.node(node).custom_scale(), solver.sizes[node]);
    let own = (size.0 / scale.0, size.1 / scale.1);
    let Some(parent) = solver.node(node).parent.map(|parent| solver.node(parent)) else {
        return own;
    };
    if parent.kind() != AlgorithmKind::Linear {
        return own;
    }
    let siblings = &parent.children;
    let at = siblings.iter().position(|&one| one == node).unwrap_or(0);
    let down = is_vertical(parent);
    let room = |index: Option<usize>| {
        let &beside = siblings.get(index?)?;
        let size = solver.sizes[beside];
        let size = if down { size.1 } else { size.0 };
        let is_space = solver.node(beside).kind() == AlgorithmKind::Space;
        (is_space && !solver.node(beside).has_visible_shape() && size > 0.0).then_some(size)
    };
    let room = room(Some(at + 1)).or_else(|| room(at.checked_sub(1)));
    match (room, down) {
        (Some(room), true) => (own.0, room),
        (Some(room), false) => (room, own.1),
        (None, _) => own,
    }
}

/// The places of all nodes in the frame, with what the user moved.
fn places(solver: &Solver<'_>, frame: Length2) -> Vec<Placed> {
    let count = solver.tree.nodes.len();
    let mut places: Vec<Placed> = Vec::with_capacity(count);
    let mut moved = vec![(0.0, 0.0); count];
    for (index, node) in solver.tree.nodes.iter().enumerate() {
        let origin = node
            .parent
            .map_or((0.0, 0.0), |parent| (places[parent].x, places[parent].y));
        let size = solver.sizes[index];
        let (mut x, mut y) = solver.places[index];
        x += origin.0;
        y += origin.1;
        let (own, beside) = (node.custom.offset, node.custom.neighbor_offset);
        if own != (0.0, 0.0) || beside != (0.0, 0.0) {
            let room = neighbor_room(solver, index);
            // What is moved stays in the frame.
            let way = |at: f64, by: f64, size: f64, frame: f64| match by == 0.0 {
                true => 0.0,
                false => (at + by).min(frame - size).max(0.0) - at,
            };
            let scale = node.custom_scale();
            let across = own.0 * size.0 / scale.0 + beside.0 * room.0;
            let down = own.1 * size.1 / scale.1 + beside.1 * room.1;
            moved[index] = (
                way(x, across, size.0, frame.0),
                way(y, down, size.1, frame.1),
            );
            x += moved[index].0;
            y += moved[index].1;
        }
        if let Some(name) = &node.definition.moves_with {
            let siblings = solver.tree.siblings(index).iter();
            let leader = siblings
                .copied()
                .find(|&one| solver.node(one).definition.name == *name);
            if let Some(leader) = leader.filter(|&leader| leader != index) {
                x += moved[leader].0;
                y += moved[leader].1;
            }
        }
        places.push(Placed {
            x,
            y,
            width: size.0.max(0.0),
            height: size.1.max(0.0),
        });
    }
    places
}

/// Collects the shapes in their order from the back to the front.
struct Output<'s, 'a> {
    diagram: &'s Diagram,
    solver: &'s Solver<'a>,
    looks: Looks<'s>,
    labels: LabelPlaces,
    places: Vec<Placed>,
    connectors: HashMap<usize, Connector>,
    made: DiagramLayout,
}

pub(super) fn shapes(
    diagram: &Diagram,
    solver: &mut Solver<'_>,
    theme: ThemeContext<'_>,
    frame: Length2,
) -> DiagramLayout {
    let mut places = places(solver, frame);
    solver.share_distances(&places);
    let mut connectors = HashMap::new();
    let mut texts: HashMap<usize, Vec<usize>> = HashMap::new();
    for node in 0..solver.tree.nodes.len() {
        if solver.node(node).kind() != AlgorithmKind::Connector {
            continue;
        }
        let Some(connector) = solver.connector(node, &places) else {
            continue;
        };
        place_labels(solver, node, &connector, &mut places, &mut texts);
        places[node] = connector.place;
        connectors.insert(node, connector);
    }
    let mut groups: Vec<Vec<usize>> = texts.into_values().collect();
    groups.sort_unstable();
    for group in &groups {
        solver.fit_group(group);
    }
    let looks = Looks {
        style: &diagram.style,
        colors: &diagram.colors,
        theme,
    };
    let labels = label_places(solver.graph, solver.tree);
    let made = DiagramLayout::default();
    let mut output = Output {
        diagram,
        solver,
        looks,
        labels,
        places,
        connectors,
        made,
    };
    output.visit();
    output.made
}

/// Puts the texts of a connector into its middle.
fn place_labels(
    solver: &mut Solver<'_>,
    node: usize,
    connector: &Connector,
    places: &mut [Placed],
    texts: &mut HashMap<usize, Vec<usize>>,
) {
    use crate::model::ConstraintKind as K;
    let tree = solver.tree;
    // A text without a size of its own is as big as the arrow.
    let size = match connector.shape {
        ConnectorShape::Arrow { .. } => (connector.place.width, connector.place.height),
        ConnectorShape::Round { .. } | ConnectorShape::Path { .. } => (0.0, 0.0),
    };
    solver.set(node, K::Width, size.0);
    solver.set(node, K::Height, size.1);
    for &child in &tree.nodes[node].children {
        solver.arrange(child);
        let (width, height) = solver.sizes[child];
        places[child] = Placed {
            x: connector.middle.0 - width / 2.0,
            y: connector.middle.1 - height / 2.0,
            width,
            height,
        };
        if solver.texts[child]
            .as_ref()
            .is_some_and(|text| !text.is_empty())
        {
            texts
                .entry(solver.font_group(child))
                .or_default()
                .push(child);
        }
    }
}

impl Output<'_, '_> {
    /// Makes the shapes of all nodes, from the back to the front.
    fn visit(&mut self) {
        let nodes = &self.solver.tree.nodes;
        let mut order = Vec::with_capacity(nodes.len());
        // The nodes that are not done, the next one last, each with the order of the node above it.
        let mut open = vec![(0, ChildOrder::Bottom)];
        while let Some((node, above)) = open.pop() {
            order.push(node);
            let found = &nodes[node];
            if found.kind() == AlgorithmKind::Connector {
                continue;
            }
            // The first child is at the back, or at the front. That is also so for the nodes below
            // the children, as long as they do not say something else.
            let own = found.definition.child_order.unwrap_or(above);
            let children = found.children.iter().map(|&child| (child, own));
            if own == ChildOrder::Top {
                open.extend(children);
            } else {
                open.extend(children.rev());
            }
        }
        // Shapes can be moved over others. All nodes count, also those that are not seen. One after
        // the other goes to its place, where it is under what was there when it came from above.
        let mut keys: Vec<(i64, i64, i64, usize)> = (0_i64..)
            .zip(order)
            .map(|(index, node)| {
                let offset = nodes[node].shape.map_or(0, |shape| shape.order_offset);
                let moved = i64::from(offset.signum());
                let last = if moved < 0 { -index } else { index };
                ((index + i64::from(offset)).max(0), moved, last, node)
            })
            .collect();
        keys.sort_unstable();
        for (.., node) in keys {
            self.shape(node);
        }
    }

    /// The point of the data and the presentation point of a layout node.
    fn source(&self, node: usize) -> ShapeSource {
        let found = self.solver.node(node);
        let points = &self.diagram.data.points;
        let point = self.solver.graph.nodes[found.context].point;
        ShapeSource {
            point: point
                .map(|point| points[point].id.clone())
                .unwrap_or_default(),
            presentation: found.saved.map(|point| points[point].id.clone()),
            name: found.definition.name.clone(),
            has_text: false,
            is_picture_placeholder: found
                .shape
                .is_some_and(|shape| shape.is_picture_placeholder),
        }
    }

    /// What the user said about the look of a shape.
    fn own(&self, node: usize) -> Option<ShapeProperties> {
        let point = &self.diagram.data.points[self.solver.node(node).saved?];
        let own = point.shape.as_ref()?;
        own.elements()
            .next()
            .is_some()
            .then(|| ShapeProperties::read(own))
    }

    fn push(&mut self, mut shape: DiagramShape, mut source: ShapeSource) {
        shape.model_id = source
            .presentation
            .clone()
            .unwrap_or_else(|| source.point.clone());
        source.has_text = shape.text.is_some();
        self.made.shapes.push(shape);
        self.made.sources.push(source);
    }

    fn shape(&mut self, node: usize) {
        if let Some(connector) = self.connectors.remove(&node) {
            self.connector(node, &connector);
            return;
        }
        let found = self.solver.node(node);
        let Some(template) = found
            .shape
            .filter(|_| found.kind() != AlgorithmKind::Connector)
        else {
            return;
        };
        let text = self.solver.texts[node].as_ref();
        let is_seen = template.kind.is_some() && !template.hides_geometry;
        let has_text = text.is_some_and(|text| !text.is_empty());
        if template.kind.is_none() || !is_seen && !has_text {
            return;
        }
        let place = self.places[node];
        // A turned shape is described as it is before it is turned.
        let quarter = self.solver.quarter_turns(node);
        let center = place.center();
        let upright = if quarter % 2 == 1 {
            Placed {
                x: center.0 - place.height / 2.0,
                y: center.1 - place.width / 2.0,
                width: place.height,
                height: place.width,
            }
        } else {
            turned_inside(&place, template.rotation)
        };
        let turned = found.custom.angle + self.solver.turns[node];
        let mut transform = Transform2D::new(bounds(&upright));
        transform.set_rotation_degrees(template.rotation + turned);
        transform.flips_horizontally = found.custom.flips.0;
        transform.flips_vertically = found.custom.flips.1;
        let geometry = self
            .solver
            .geometry(node)
            .unwrap_or_else(Geometry::rectangle);
        let label = (self.labels.labels[node].clone(), self.labels.places[node]);
        let own = self.own(node);
        let (mut properties, style) = self.looks.of(
            &label.0,
            label.1,
            Some(geometry),
            !is_seen,
            false,
            own.as_ref(),
        );
        properties.transform = Some(transform);

        let mut shape = DiagramShape {
            properties,
            style: Some(style),
            ..DiagramShape::default()
        };
        if let Some(text) = text {
            let sizes = self.solver.font_sizes(node);
            shape.text = Some(text.write(sizes, self.solver.insets(node, sizes)));
            let area = self.solver.text_area(node, place.width, place.height).0;
            let is_turned = self.solver.is_text_turned(node);
            let quarters = self.solver.text_quarters(node);
            let around = if is_turned { &upright } else { &place };
            let (width, height) = match quarters % 2 {
                0 => (around.width, around.height),
                _ => (around.height, around.width),
            };
            let area = Placed {
                x: center.0 - width / 2.0 + area.x,
                y: center.1 - height / 2.0 + area.y,
                width: area.width,
                height: area.height,
            };
            let angle = if is_turned {
                template.rotation + turned
            } else {
                turned - 90.0 * f64::from(quarters)
            };
            let mut place = turned_about(&area, center, angle);
            let is_upside_down = (90.0 + 1e-6..270.0 - 1e-6).contains(&angle.rem_euclid(360.0));
            if is_upside_down && found.parameter(ParameterKind::AutoTextRotation) == Some("grav") {
                place.set_rotation_degrees(angle + 180.0);
            }
            shape.text_transform = Some(place);
        }
        let source = self.source(node);
        self.push(shape, source);
    }

    fn connector(&mut self, node: usize, connector: &Connector) {
        let solver = self.solver;
        let label = (self.labels.labels[node].clone(), self.labels.places[node]);
        let own = self.own(node);
        let (geometry, transform, is_line) = match &connector.shape {
            ConnectorShape::Arrow { shape, angle, stem } => {
                let preset = PresetShape::from_name(shape);
                let geometry = preset.map_or_else(Geometry::rectangle, |shape| {
                    let adjusts = match shape.name().ends_with("Arrow") {
                        false => Vec::new(),
                        true => vec![("adj1".into(), stem * 100_000.0), ("adj2".into(), 50_000.0)],
                    };
                    Geometry::Preset(PresetGeometry { shape, adjusts })
                });
                let mut transform = Transform2D::new(bounds(&connector.place));
                transform.set_rotation_degrees(*angle);
                (geometry, transform, false)
            }
            ConnectorShape::Round { shape, adjusts } => {
                let geometry =
                    PresetShape::from_name(shape).map_or_else(Geometry::rectangle, |shape| {
                        let adjusts = adjusts.iter();
                        let adjusts = adjusts.map(|&(name, value)| (name.into(), value.round()));
                        Geometry::Preset(PresetGeometry {
                            shape,
                            adjusts: adjusts.collect(),
                        })
                    });
                (geometry, Transform2D::new(bounds(&connector.place)), false)
            }
            ConnectorShape::Path {
                commands,
                is_closed,
            } => {
                let (geometry, bounds) = custom(&connector.place, commands, *is_closed);
                (geometry, Transform2D::new(bounds), !is_closed)
            }
        };
        let (mut properties, style) = self.looks.of(
            &label.0,
            label.1,
            Some(geometry),
            false,
            is_line,
            own.as_ref(),
        );
        properties.transform = Some(transform);
        if is_line {
            let mut line = properties.line.as_deref().cloned().unwrap_or_default();
            let head = |own: Option<LineEnd>, has: bool| {
                own.or_else(|| has.then(|| LineEnd::new(ArrowKind::Arrow)))
            };
            line.head = head(line.head, connector.begins_with_arrow);
            line.tail = head(line.tail, connector.ends_with_arrow);
            properties.line = Some(Arc::new(line));
        }
        let mut shape = DiagramShape {
            properties,
            style: Some(style),
            ..DiagramShape::default()
        };
        let children = solver.node(node).children.iter().copied();
        let label = children.into_iter().find_map(|child| {
            Some((
                child,
                solver.texts[child]
                    .as_ref()
                    .filter(|text| !text.is_empty())?,
            ))
        });
        if let Some((child, text)) = label {
            let sizes = solver.font_sizes(child);
            shape.text = Some(text.write(sizes, solver.insets(child, sizes)));
            shape.text_transform = Some(self.label_place(child, connector));
        }
        let source = self.source(node);
        self.push(shape, source);
    }

    /// Where the text of a connector is: in the stem of an arrow, turned with it as far as it does
    /// not stand on its head, or upright in the middle of a line.
    fn label_place(&self, child: usize, connector: &Connector) -> Transform2D {
        let place = self.places[child];
        let ConnectorShape::Arrow { angle, stem, .. } = connector.shape else {
            return Transform2D::new(bounds(&place));
        };
        // The head of the arrow has less room.
        let height = place.height.min(connector.place.height * stem);
        let width = place
            .width
            .min(connector.place.width - connector.place.height * 0.25);
        let width = width
            .max(connector.place.width * 0.5)
            .min(connector.place.width);
        let (x, y) = connector.middle;
        let area = Placed {
            x: x - width / 2.0,
            y: y - height / 2.0,
            width,
            height,
        };
        let is_upside_down = (90.0 + 1e-6..270.0 - 1e-6).contains(&angle);
        let mut transform = Transform2D::new(bounds(&area));
        transform.set_rotation_degrees(if is_upside_down { angle - 180.0 } else { angle });
        transform
    }
}

/// The box that is as big as a place after it is turned by an angle that is not a quarter turn.
fn turned_inside(place: &Placed, angle: f64) -> Placed {
    let (sin, cos) = angle.to_radians().sin_cos();
    let (sin, cos) = (sin.abs(), cos.abs());
    let both = cos * cos - sin * sin;
    if sin < 1e-3 || cos < 1e-3 {
        return *place;
    }
    let (width, height) = (place.width, place.height);
    let size = (
        (width * cos - height * sin) / both,
        (height * cos - width * sin) / both,
    );
    // Long places, and those turned by half of a quarter, get a box of their own form.
    let is_found = both.abs() > 1e-3 && size.0 > 0.0 && size.1 > 0.0;
    let size = match is_found {
        true => size,
        false => {
            let part =
                (width / (width * cos + height * sin)).min(height / (width * sin + height * cos));
            (width * part, height * part)
        }
    };
    let center = place.center();
    Placed {
        x: center.0 - size.0 / 2.0,
        y: center.1 - size.1 / 2.0,
        width: size.0,
        height: size.1,
    }
}

/// A part of a shape that is turned with the shape about its middle.
fn turned_about(area: &Placed, center: (f64, f64), angle: f64) -> Transform2D {
    let (x, y) = area.center();
    let (dx, dy) = (x - center.0, y - center.1);
    let (sin, cos) = angle.to_radians().sin_cos();
    let (x, y) = (
        center.0 + dx * cos - dy * sin,
        center.1 + dx * sin + dy * cos,
    );
    let place = Placed {
        x: x - area.width / 2.0,
        y: y - area.height / 2.0,
        ..*area
    };
    let mut transform = Transform2D::new(bounds(&place));
    transform.set_rotation_degrees(angle);
    transform
}

/// The outline of a line, with the box around it. A straight line gets a box with some height, as
/// a shape without one has no place for its text and cannot be taken with the pointer.
fn custom(
    place: &Placed,
    commands: &[ferroui_drawingml::geometry::PathCommand],
    is_closed: bool,
) -> (Geometry, EmuRect) {
    const LEAST: f64 = 0.5;
    // As wide as Office makes it, a tenth of an inch.
    const STRAIGHT: f64 = 2.54;
    let wide = |start: f64, length: f64| match length < LEAST {
        true => (start + length / 2.0 - STRAIGHT / 2.0, STRAIGHT),
        false => (start, length),
    };
    let (x, width) = wide(place.x, place.width);
    let (y, height) = wide(place.y, place.height);
    let to_shape = |point: Point| Point::new((point.x - x) * EMU, (point.y - y) * EMU);
    let path = ShapePath {
        commands: commands
            .iter()
            .map(|command| command.map(to_shape))
            .collect(),
        fill: if is_closed {
            PathFill::Normal
        } else {
            PathFill::None
        },
        is_stroked: true,
        is_extrusion_allowed: true,
    };
    let definition = GeometryDefinition::of_paths(&[path], width * EMU, height * EMU);
    let bounds = EmuRect::new(emu(x), emu(y), emu(width), emu(height));
    (Geometry::Custom(Arc::new(definition)), bounds)
}
