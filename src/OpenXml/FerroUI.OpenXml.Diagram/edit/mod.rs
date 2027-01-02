//! Changes of a diagram: its nodes as the outline that a text pane shows, and its looks.
//!
//! After a change the presentation points, which say what each shape stands for, are made again. What
//! a user changed of a shape stays when the shape is still there.

mod rebuild;

use crate::gallery::{ColorsKind, LayoutKind, StyleKind};
use crate::layout::Graph;
use crate::model::{
    Connection, ConnectionKind, DataModel, HierarchyBranch, LayoutDefinition, Point, PointKind,
    Variables,
};
use crate::Diagram;
use ferroui_drawingml::text::TextBody;
use ferroui_openxml::{Element, Ns, SmallStr};
use std::collections::HashSet;

/// A line of the outline.
#[derive(Clone, Debug, PartialEq)]
pub struct OutlineEntry {
    /// The identifier of the node, for the functions that change it.
    pub id: SmallStr,
    /// 0 for the nodes of the first level.
    pub level: usize,
    /// The node stands beside the line from its parent to the other children.
    pub is_assistant: bool,
    /// The text, with line feeds between its paragraphs.
    pub text: String,
}

/// Where a new node goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodePlace {
    /// On the same level, behind the node and everything under it.
    After,
    /// On the same level, before the node.
    Before,
    /// Between the node and its parent.
    Above,
    /// The last one of the children of the node.
    Below,
    /// A child of the node that is an assistant.
    Assistant,
}

/// What a user changes of a shape. The same as no change is the default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeChange {
    /// Factors of the size that the layout gives.
    pub scale: (f64, f64),
    /// The way from the place that the layout gives, in parts of the size that it gives.
    pub offset: (f64, f64),
    /// The rotation in degrees, clockwise.
    pub angle: f64,
}

impl Default for ShapeChange {
    fn default() -> Self {
        Self {
            scale: (1.0, 1.0),
            offset: (0.0, 0.0),
            angle: 0.0,
        }
    }
}

/// The most nodes that a diagram gets by editing.
const MAXIMUM_NODES: usize = 4_000;

impl DataModel {
    /// A diagram without nodes.
    pub fn empty() -> Self {
        let mut data = Self::default();
        let id = data.new_id();
        let mut document = Point::new(id, PointKind::Document);
        document.text = Some(TextBody::default());
        data.points.push(document);
        data
    }

    /// An identifier that no point and no connection has. They are made from what is there already,
    /// so the same changes give the same file.
    fn new_id(&self) -> SmallStr {
        let used: HashSet<&str> = self
            .points
            .iter()
            .map(|point| &*point.id)
            .chain(self.connections.iter().map(|connection| &*connection.id))
            .collect();
        let mut seed = used.len() as u64;
        loop {
            let id = id_of(seed);
            if !used.contains(&*id) {
                return id;
            }
            seed += 1;
        }
    }

    /// The connection of a node to its parent.
    fn parent_connection(&self, id: &str) -> Option<usize> {
        self.connections.iter().position(|connection| {
            connection.kind == ConnectionKind::ParentOf && *connection.destination == *id
        })
    }

    /// The connections to the children of a node, in their order.
    fn children(&self, id: &str) -> Vec<usize> {
        let mut children: Vec<usize> = (0..self.connections.len())
            .filter(|&index| {
                let connection = &self.connections[index];
                connection.kind == ConnectionKind::ParentOf && *connection.source == *id
            })
            .collect();
        children.sort_by_key(|&index| self.connections[index].source_order);
        children
    }

    fn child_ids(&self, id: &str) -> Vec<SmallStr> {
        let children = self.children(id);
        children
            .into_iter()
            .map(|index| self.connections[index].destination.clone())
            .collect()
    }

    /// Makes a node a child of another one, at a place among its children.
    fn attach(&mut self, node: &str, parent: &SmallStr, place: usize) {
        let Some(own) = self.parent_connection(node) else {
            return;
        };
        let mut children = self.children(parent);
        children.retain(|&index| index != own);
        children.insert(place.min(children.len()), own);
        self.connections[own].source = parent.clone();
        for (order, index) in children.into_iter().enumerate() {
            self.connections[index].source_order = order as u32;
        }
    }

    /// Adds a node, or an assistant, with its connection and its transitions.
    fn insert(&mut self, kind: PointKind, text: &str, parent: &SmallStr, place: usize) -> SmallStr {
        let id = self.new_id();
        let mut point = Point::new(id.clone(), kind);
        point.text = Some(TextBody::new(text));
        if text.is_empty() {
            mark_empty(&mut point);
        }
        self.points.push(point);
        let connection = self.new_id();
        self.connections.push(Connection::new(
            connection,
            ConnectionKind::ParentOf,
            parent,
            &id,
        ));
        let last = self.connections.len() - 1;
        self.connections[last].source_order = u32::MAX;
        self.attach(&id, parent, place);
        self.add_transitions(last);
        id
    }

    /// Adds the transitions of a connection that the data does not have.
    fn add_transitions(&mut self, connection: usize) {
        for kind in [PointKind::ParentTransition, PointKind::SiblingTransition] {
            let found = &self.connections[connection];
            let named = match kind {
                PointKind::ParentTransition => &found.parent_transition,
                _ => &found.sibling_transition,
            };
            if named.as_ref().is_some_and(|id| self.point(id).is_some()) {
                continue;
            }
            let id = self.new_id();
            let mut point = Point::new(id.clone(), kind);
            point.connection = Some(self.connections[connection].id.clone());
            point.text = Some(TextBody::default());
            self.points.push(point);
            let found = &mut self.connections[connection];
            match kind {
                PointKind::ParentTransition => found.parent_transition = Some(id),
                _ => found.sibling_transition = Some(id),
            }
        }
    }

    /// The nodes in the order of the outline, with the transitions between them left out.
    fn outline(&self) -> Vec<(usize, usize)> {
        let graph = Graph::new(self);
        let nodes = graph.nodes.iter().filter(|node| node.depth > 0);
        nodes
            .filter_map(|node| {
                let point = node.point?;
                self.points[point]
                    .is_node()
                    .then_some((point, node.depth - 1))
            })
            .collect()
    }
}

/// A GUID with a number in it.
fn id_of(number: u64) -> SmallStr {
    // The numbers are mixed, so that the identifiers of two diagrams that are put together later
    // are rarely the same ones as those of other programs.
    let mix = |value: u64| {
        let value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        value ^ (value >> 31)
    };
    let first = mix(number.wrapping_add(0x9E37_79B9_7F4A_7C15));
    let second = mix(first ^ number);
    format!(
        "{{{:08X}-{:04X}-4{:03X}-{:04X}-{:012X}}}",
        first >> 32,
        (first >> 16) & 0xFFFF,
        first & 0xFFF,
        0x8000 | (second >> 48) & 0x3FFF,
        second & 0xFFFF_FFFF_FFFF
    )
    .into()
}

/// A node without a text shows what it is for in an editor.
fn mark_empty(point: &mut Point) {
    point.set_property("phldrT", Some("[Text]"));
    point.set_property("phldr", Some("1"));
}

impl Diagram {
    /// Makes a diagram with a layout of the gallery. Each text has its level in the outline, from 0.
    pub fn create(kind: LayoutKind, texts: &[(usize, &str)]) -> Self {
        let mut diagram = Self {
            data: DataModel::empty(),
            layout: kind.definition(),
            style: StyleKind::Simple.definition(),
            colors: ColorsKind::DEFAULT.definition(),
        };
        diagram.add_outline(texts);
        diagram.finish();
        diagram
    }

    /// Adds nodes for the lines of an outline behind those that are there.
    fn add_outline(&mut self, texts: &[(usize, &str)]) {
        let Some(document) = self.data.document().map(|document| document.id.clone()) else {
            return;
        };
        // The last node of each level.
        let mut open = vec![document];
        for &(level, text) in texts.iter().take(MAXIMUM_NODES) {
            // No line can be more than one level deeper than the one before it.
            open.truncate(level.saturating_add(1));
            let Some(parent) = open.last().cloned() else {
                break;
            };
            let id = self.data.insert(PointKind::Node, text, &parent, usize::MAX);
            open.push(id);
        }
    }

    /// The lines of the text pane.
    pub fn outline(&self) -> Vec<OutlineEntry> {
        let entry = |(point, level): (usize, usize)| {
            let point = &self.data.points[point];
            OutlineEntry {
                id: point.id.clone(),
                level,
                is_assistant: point.kind == PointKind::Assistant,
                text: point.text.as_ref().map(TextBody::text).unwrap_or_default(),
            }
        };
        self.data.outline().into_iter().map(entry).collect()
    }

    /// Replaces all nodes by those of an outline.
    pub fn set_outline(&mut self, texts: &[(usize, &str)]) {
        let nodes: HashSet<SmallStr> = self
            .data
            .points
            .iter()
            .filter(|point| point.kind != PointKind::Document)
            .map(|point| point.id.clone())
            .collect();
        self.data.points.retain(|point| !nodes.contains(&point.id));
        self.data.connections.clear();
        self.add_outline(texts);
        self.finish();
    }

    fn node(&self, id: &str) -> Option<&Point> {
        self.data.point(id).filter(|point| point.is_node())
    }

    /// The parent of a node with the place of the node among its children.
    fn place_of(&self, id: &str) -> Option<(SmallStr, usize)> {
        let own = self.data.parent_connection(id)?;
        let parent = self.data.connections[own].source.clone();
        let place = self
            .data
            .children(&parent)
            .iter()
            .position(|&index| index == own)?;
        Some((parent, place))
    }

    /// Adds a node next to another one, or behind everything when there is no such node. Gives its
    /// identifier.
    pub fn add_node(&mut self, at: Option<&str>, place: NodePlace, text: &str) -> Option<SmallStr> {
        if self
            .data
            .points
            .iter()
            .filter(|point| point.is_node())
            .count()
            >= MAXIMUM_NODES
        {
            return None;
        }
        let Some(at) = at else {
            let document = self.data.document()?.id.clone();
            let id = self
                .data
                .insert(PointKind::Node, text, &document, usize::MAX);
            self.finish();
            return Some(id);
        };
        let kind = self.node(at)?.kind;
        let at: SmallStr = at.into();
        let id = match place {
            NodePlace::After | NodePlace::Before => {
                let (parent, index) = self.place_of(&at)?;
                let index = index + usize::from(place == NodePlace::After);
                self.data.insert(kind, text, &parent, index)
            }
            NodePlace::Above => {
                let (parent, index) = self.place_of(&at)?;
                let id = self.data.insert(kind, text, &parent, index);
                self.data.attach(&at, &id, 0);
                if let Some(point) = self.data.point_mut(&at) {
                    point.kind = PointKind::Node;
                }
                id
            }
            NodePlace::Below => self.data.insert(PointKind::Node, text, &at, usize::MAX),
            NodePlace::Assistant => {
                // Behind the other assistants, and before the other children.
                let children = self.data.child_ids(&at);
                let is_assistant = |id: &&SmallStr| {
                    self.data
                        .point(id)
                        .is_some_and(|point| point.kind == PointKind::Assistant)
                };
                let count = children.iter().take_while(is_assistant).count();
                self.data.insert(PointKind::Assistant, text, &at, count)
            }
        };
        self.finish();
        Some(id)
    }

    /// Deletes a node. Its first child takes its place, and the other children go under that one, as
    /// in an outline whose line is deleted.
    pub fn delete_node(&mut self, id: &str) -> bool {
        let Some((parent, place)) = self.node(id).and_then(|_| self.place_of(id)) else {
            return false;
        };
        let children = self.data.child_ids(id);
        if let Some((first, others)) = children.split_first() {
            for (index, child) in others.iter().enumerate() {
                self.data.attach(child, first, index);
            }
            self.data.attach(first, &parent, place);
        }
        self.remove(&HashSet::from([SmallStr::from(id)]));
        true
    }

    /// Deletes a node with everything under it.
    pub fn delete_branch(&mut self, id: &str) -> bool {
        let Some(nodes) = self.branch(id) else {
            return false;
        };
        self.remove(&nodes);
        true
    }

    /// A node and everything under it.
    fn branch(&self, id: &str) -> Option<HashSet<SmallStr>> {
        let outline = self.data.outline();
        let at = outline
            .iter()
            .position(|(point, _)| *self.data.points[*point].id == *id)?;
        let level = outline[at].1;
        let inside = outline[at + 1..]
            .iter()
            .take_while(|(_, deeper)| *deeper > level);
        let nodes = std::iter::once(&outline[at]).chain(inside);
        Some(
            nodes
                .map(|(point, _)| self.data.points[*point].id.clone())
                .collect(),
        )
    }

    /// Takes points out of the data with their connections and transitions.
    fn remove(&mut self, nodes: &HashSet<SmallStr>) {
        let mut points = nodes.clone();
        for connection in &self.data.connections {
            let is_own = connection.kind == ConnectionKind::ParentOf
                && nodes.contains(&connection.destination);
            if is_own {
                points.extend(connection.parent_transition.clone());
                points.extend(connection.sibling_transition.clone());
            }
        }
        self.data.points.retain(|point| !points.contains(&point.id));
        self.data.connections.retain(|connection| {
            !points.contains(&connection.source) && !points.contains(&connection.destination)
        });
        self.finish();
    }

    /// Moves a node one level up in the outline: it follows its parent, and the children behind it
    /// go under it, so that the order of the lines stays.
    pub fn promote(&mut self, id: &str) -> bool {
        let Some((parent, place)) = self.node(id).and_then(|_| self.place_of(id)) else {
            return false;
        };
        // The nodes of the first level are as high as they can be.
        let Some((above, at)) = self.node(&parent).and_then(|_| self.place_of(&parent)) else {
            return false;
        };
        for child in self.data.child_ids(&parent).into_iter().skip(place + 1) {
            self.data.attach(&child, &id.into(), usize::MAX);
        }
        self.data.attach(id, &above, at + 1);
        if let Some(point) = self.data.point_mut(id) {
            point.kind = PointKind::Node;
        }
        self.finish();
        true
    }

    /// Moves a node with everything under it one level down: it goes under the node before it.
    pub fn demote(&mut self, id: &str) -> bool {
        let Some((parent, place)) = self.node(id).and_then(|_| self.place_of(id)) else {
            return false;
        };
        let children = self.data.child_ids(&parent);
        let Some(before) = place.checked_sub(1).and_then(|place| children.get(place)) else {
            return false;
        };
        self.data.attach(id, before, usize::MAX);
        if let Some(point) = self.data.point_mut(id) {
            point.kind = PointKind::Node;
        }
        self.finish();
        true
    }

    /// Exchanges a node with the one before it on its level, each with everything under it.
    pub fn move_up(&mut self, id: &str) -> bool {
        self.move_by(id, false)
    }

    /// Exchanges a node with the one behind it on its level, each with everything under it.
    pub fn move_down(&mut self, id: &str) -> bool {
        self.move_by(id, true)
    }

    fn move_by(&mut self, id: &str, is_down: bool) -> bool {
        let Some((parent, place)) = self.node(id).and_then(|_| self.place_of(id)) else {
            return false;
        };
        let count = self.data.children(&parent).len();
        let to = if is_down {
            Some(place + 1)
        } else {
            place.checked_sub(1)
        };
        let Some(to) = to.filter(|to| *to < count) else {
            return false;
        };
        self.data.attach(id, &parent, to);
        self.finish();
        true
    }

    /// The text of a node or of a transition.
    pub fn text(&self, id: &str) -> Option<&TextBody> {
        self.data.point(id)?.text.as_ref()
    }

    /// Changes the text of a node or of a transition. The new text looks like the old one.
    pub fn set_text(&mut self, id: &str, text: &str) -> bool {
        let Some(point) = self.data.point(id) else {
            return false;
        };
        let mut body = point.text.clone().unwrap_or_default();
        body.set_text(text);
        self.set_text_body(id, body)
    }

    /// Changes the text of a node or of a transition with the looks of its characters.
    pub fn set_text_body(&mut self, id: &str, text: TextBody) -> bool {
        let Some(point) = self.data.point_mut(id) else {
            return false;
        };
        if text.is_empty() && point.is_node() {
            mark_empty(point);
        } else {
            point.set_property("phldrT", None);
            point.set_property("phldr", None);
        }
        point.text = Some(text);
        true
    }

    /// Chooses whether the characters of a node have the sizes that are in its text, and not ones that
    /// are fitted to the shape.
    pub fn keep_text_size(&mut self, id: &str, keeps: bool) -> bool {
        let Some(point) = self.data.point_mut(id).filter(|point| point.is_node()) else {
            return false;
        };
        point.set_property("custT", keeps.then_some("1"));
        true
    }

    /// Changes the layout to one of the gallery.
    pub fn set_layout(&mut self, kind: LayoutKind) {
        self.set_layout_definition(kind.definition());
    }

    /// Changes the layout. The direction stays when the new layout has one, and the pictures of the
    /// nodes when it shows pictures.
    pub fn set_layout_definition(&mut self, layout: LayoutDefinition) {
        let pictures = self.pictures();
        let is_reversed = self.is_reversed();
        self.layout = layout;
        self.finish();
        if is_reversed {
            self.set_reversed(true);
        }
        for (id, picture) in pictures {
            self.put_picture(&id, Some(&picture));
        }
    }

    /// Changes the style to one of the gallery.
    pub fn set_style(&mut self, kind: StyleKind) {
        self.style = kind.definition();
        self.name_definitions();
    }

    /// Changes the colors to some of the gallery.
    pub fn set_colors(&mut self, kind: ColorsKind) {
        self.colors = kind.definition();
        self.name_definitions();
    }

    /// Whether the diagram goes from right to left.
    pub fn is_reversed(&self) -> bool {
        self.root_variables()
            .and_then(|variables| variables.is_reversed)
            .unwrap_or(false)
    }

    /// Whether the layout can go in the other direction.
    pub fn can_be_reversed(&self) -> bool {
        self.layout
            .root
            .variables()
            .is_some_and(|variables| variables.is_reversed.is_some())
    }

    /// Lets the diagram go from left to right, or from right to left.
    pub fn set_reversed(&mut self, is_reversed: bool) -> bool {
        if !self.can_be_reversed() {
            return false;
        }
        let Some(root) = self.root_point() else {
            return false;
        };
        let value = if is_reversed { "rev" } else { "norm" };
        self.set_variable(root, "dir", value);
        self.finish();
        true
    }

    /// How the children of a node of an organization chart are placed.
    pub fn branch_layout(&self, id: &str) -> Option<HierarchyBranch> {
        let index = self.presentation_of(id, |node| {
            node.definition
                .variables()
                .is_some_and(|variables| variables.branch.is_some())
        });
        let point = &self.data.points[*index.first()?];
        let chosen = point.properties.as_ref()?.child(Ns::DGM, "presLayoutVars");
        chosen.map(Variables::read)?.branch
    }

    /// Changes how the children of a node of an organization chart are placed.
    pub fn set_branch_layout(&mut self, id: &str, branch: HierarchyBranch) -> bool {
        use ferroui_drawingml::xml::Named;
        let found = self.presentation_of(id, |node| {
            node.definition
                .variables()
                .is_some_and(|variables| variables.branch.is_some())
        });
        for &point in &found {
            self.set_variable(point, "hierBranch", branch.name());
        }
        self.finish();
        !found.is_empty()
    }

    /// The relationship of the picture of a node, in the data part.
    pub fn picture(&self, id: &str) -> Option<SmallStr> {
        let places = self.presentation_of(id, |node| {
            node.shape.is_some_and(|shape| shape.is_picture_placeholder)
        });
        let fill = places
            .into_iter()
            .find_map(|point| picture_of(&self.data.points[point]))?;
        fill.child(Ns::A, "blip")?
            .attr_ns(Ns::R, "embed")
            .map(SmallStr::from)
    }

    /// Whether the layout has a place for a picture of a node.
    pub fn can_have_picture(&self, id: &str) -> bool {
        !self.picture_places(id).is_empty()
    }

    /// Gives a node a picture, which is the relationship of the data part with that identifier, or
    /// takes the picture away. Nothing changes when the layout does not show pictures.
    pub fn set_picture(&mut self, id: &str, relationship: Option<&str>) -> bool {
        let fill = relationship.map(|relationship| {
            let blip = Element::new(Ns::A, "blip")
                .with_declaration(Ns::R)
                .with_attr_ns(Ns::R, "embed", relationship);
            Element::new(Ns::A, "blipFill")
                .with_child(blip)
                .with_child(Element::new(Ns::A, "srcRect"))
                .with_child(
                    Element::new(Ns::A, "stretch").with_child(Element::new(Ns::A, "fillRect")),
                )
        });
        self.put_picture(id, fill.as_ref())
    }

    fn picture_places(&self, id: &str) -> Vec<usize> {
        self.presentation_of(id, |node| {
            node.shape.is_some_and(|shape| shape.is_picture_placeholder)
        })
    }

    fn put_picture(&mut self, id: &str, fill: Option<&Element>) -> bool {
        let places = self.picture_places(id);
        for &place in &places {
            let shape = &mut self.data.points[place].shape;
            let shape = shape.get_or_insert_with(|| Element::new(Ns::DGM, "spPr"));
            shape.children.retain(|node| match node {
                ferroui_openxml::xml::Node::Element(child) => !is_fill(child),
                ferroui_openxml::xml::Node::Text(_) => false,
            });
            if let Some(fill) = fill {
                // The fill is behind the place and the form of the shape.
                let at = shape
                    .elements()
                    .take_while(|child| is_before_fill(child))
                    .count();
                shape
                    .children
                    .insert(at, ferroui_openxml::xml::Node::Element(fill.clone()));
            }
        }
        !places.is_empty()
    }

    /// The pictures of all nodes.
    fn pictures(&self) -> Vec<(SmallStr, Element)> {
        let mut pictures: Vec<(SmallStr, Element)> = Vec::new();
        for point in &self.data.points {
            let (Some(id), Some(picture)) = (point.property("presAssocID"), picture_of(point))
            else {
                continue;
            };
            if pictures.iter().all(|(known, _)| **known != *id) {
                pictures.push((id.into(), picture.clone()));
            }
        }
        pictures
    }

    /// Changes the size, the place or the rotation of a shape. `presentation` is the presentation
    /// point of the shape, as [`crate::ShapeSource`] gives it.
    pub fn change_shape(&mut self, presentation: &str, change: ShapeChange) -> bool {
        let Some(point) = self.data.point_mut(presentation) else {
            return false;
        };
        if point.kind != PointKind::Presentation {
            return false;
        }
        let percent = |value: f64, none: f64| {
            let is_change = value.is_finite() && (value - none).abs() > 1e-6;
            is_change.then(|| format!("{}", (value.clamp(-1_000.0, 1_000.0) * 100_000.0).round()))
        };
        let angle = change.angle.rem_euclid(360.0);
        let angle = (angle.is_finite() && angle > 1e-6).then(|| (angle * 60_000.0).round());
        let values = [
            ("custScaleX", percent(change.scale.0.abs(), 1.0)),
            ("custScaleY", percent(change.scale.1.abs(), 1.0)),
            ("custLinFactX", percent(change.offset.0, 0.0)),
            ("custLinFactY", percent(change.offset.1, 0.0)),
            ("custLinFactNeighborX", None),
            ("custLinFactNeighborY", None),
            ("custAng", angle.map(|angle| format!("{angle}"))),
        ];
        for (name, value) in values {
            point.set_property(name, value.as_deref());
        }
        true
    }

    /// Takes back what a user changed of the shapes: their sizes, places and looks, and the sizes of
    /// their characters. The texts and the pictures stay.
    pub fn reset_shapes(&mut self) {
        let pictures = self.pictures();
        for point in &mut self.data.points {
            if point.kind == PointKind::Presentation {
                point.shape = None;
                if let Some(properties) = &mut point.properties {
                    properties
                        .attributes
                        .retain(|attribute| !attribute.local.starts_with("cust"));
                }
            } else if point.is_node() {
                point.shape = None;
                point.set_property("custT", None);
            }
        }
        for (id, picture) in pictures {
            self.put_picture(&id, Some(&picture));
        }
    }
}

/// The picture that a shape is filled with.
fn picture_of(point: &Point) -> Option<&Element> {
    point.shape.as_ref()?.child(Ns::A, "blipFill")
}

fn is_fill(element: &Element) -> bool {
    matches!(
        &*element.local,
        "noFill" | "solidFill" | "gradFill" | "blipFill" | "pattFill" | "grpFill"
    )
}

fn is_before_fill(element: &Element) -> bool {
    matches!(&*element.local, "xfrm" | "custGeom" | "prstGeom")
}
