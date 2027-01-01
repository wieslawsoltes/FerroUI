//! Finds the sizes and the places of the layout nodes: applies the constraints, lets the algorithms
//! place what is in each node, and changes what the rules allow when it does not fit.
//!
//! Lengths are in millimetres and font sizes in points, as the definitions have them.

use super::graph::Graph;
use super::text::{FontSizes, NodeText};
use super::tree::{PresentationNode, Tree};
use crate::model::{
    AlgorithmKind, ConstraintKind, ConstraintOperator, DataModel, ParameterKind, Rule,
};
use ferroui_document_text::TextContext;
use ferroui_drawingml::geometry::PresetShape;
use ferroui_drawingml::properties::{Geometry, PresetGeometry};
use ferroui_drawingml::theme::FontScheme;
use ferroui_drawingml::xml::Named;
use ferroui_geometry::{Rect, Size};

/// Pixels for a millimetre.
pub(super) const PIXELS: f64 = 96.0 / 25.4;
/// Pixels for a point.
const POINT: f64 = 96.0 / 72.0;
/// Contents are made smaller in steps of this.
const SCALE_STEPS: f64 = 2_048.0;
/// A text makes its shape higher in steps of this part of the height it had.
const GROWTH_STEPS: f64 = 32.0;
/// Shapes that a rule lets become wider do so in this many steps.
const WIDENING_STEPS: u32 = 8;
/// The insets of a text that no constraint gives, as a part of its font size.
const INSET: f64 = 0.56;
/// The font size of a text that no constraint gives.
const DEFAULT_FONT_SIZE: f64 = 65.0;
/// The greatest size of characters in a file, in points.
const MAXIMUM_FONT_SIZE: f64 = 4_000.0;
/// How many layout nodes are looked at, before the contents are only scaled.
const BUDGET: usize = 6_000_000;
const NONE: u32 = u32::MAX;

pub(super) type Length2 = (f64, f64);

/// A measure with the node whose constraint gave it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Value {
    value: f64,
    owner: u32,
}

const UNSET: Value = Value {
    value: f64::NAN,
    owner: NONE,
};

/// The direction that a measure is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    X,
    Y,
    Both,
    None,
}

/// The direction of each measure. The ones that a definition uses as its variables have that of what
/// they are taken from.
fn directions(tree: &Tree<'_>) -> [Direction; KINDS] {
    let mut directions = [Direction::Both; KINDS];
    for &(kind, _) in ConstraintKind::NAMES {
        directions[kind as usize] = direction(kind);
    }
    let constraints = || tree.constraints.iter().flatten().map(|one| one.constraint);
    for constraint in constraints() {
        let found = direction(constraint.reference_kind);
        if is_variable(constraint.kind) && matches!(found, Direction::X | Direction::Y) {
            directions[constraint.kind as usize] = found;
        }
    }
    directions
}

/// Whether a measure only means what a definition does with it.
fn is_variable(kind: ConstraintKind) -> bool {
    kind.name().starts_with("user")
}

fn direction(kind: ConstraintKind) -> Direction {
    use ConstraintKind as K;
    match kind {
        K::Width
        | K::WidthOffset
        | K::Left
        | K::LeftOffset
        | K::Right
        | K::RightOffset
        | K::CenterX
        | K::CenterXOffset
        | K::ArrowheadWidth => Direction::X,
        K::Height
        | K::HeightOffset
        | K::Top
        | K::TopOffset
        | K::Bottom
        | K::BottomOffset
        | K::CenterY
        | K::CenterYOffset
        | K::ArrowheadHeight => Direction::Y,
        K::None
        | K::PrimaryFontSize
        | K::SecondaryFontSize
        | K::LeftMargin
        | K::RightMargin
        | K::TopMargin
        | K::BottomMargin
        | K::BeginMargin
        | K::EndMargin
        | K::PyramidAccentRatio => Direction::None,
        _ => Direction::Both,
    }
}

const KINDS: usize = ConstraintKind::NAMES.len();
const MARGINS: [ConstraintKind; 4] = [
    ConstraintKind::LeftMargin,
    ConstraintKind::TopMargin,
    ConstraintKind::RightMargin,
    ConstraintKind::BottomMargin,
];

/// The layout while it is made.
pub(super) struct Solver<'a> {
    pub graph: &'a Graph,
    pub tree: &'a Tree<'a>,
    pub context: &'a TextContext,
    /// The layout nodes that were made for each point of the data.
    pub by_context: Vec<Vec<usize>>,
    directions: [Direction; KINDS],
    /// The column of each measure in `values`, for the measures that the definition uses.
    columns: [u8; KINDS],
    width: usize,
    values: Vec<Value>,
    /// How much smaller the contents of a node are made.
    scales: Vec<Length2>,
    /// Factors that rules found for a measure of a node.
    factors: Vec<(u32, ConstraintKind, f64)>,
    /// The nodes whose font sizes are equal, and the largest size of each group.
    font_groups: Vec<u32>,
    font_limits: Vec<[f64; 2]>,
    /// The nodes whose heights are equal, and the smallest height of each group.
    height_groups: Vec<u32>,
    heights: Vec<f64>,
    /// For each inset that is in proportion to a font size of its text, which one it is and what
    /// part of it.
    relative_margins: Vec<[Option<(ConstraintKind, f64)>; 4]>,
    /// For the first and the second font size of a node, what part of the other one it is.
    follows: Vec<[Option<f64>; 2]>,
    pub texts: Vec<Option<NodeText>>,
    /// The size of what is in a node.
    pub sizes: Vec<Length2>,
    /// The place of a node in the one around it.
    pub places: Vec<Length2>,
    /// The place where a parent or children in a hierarchy are in the middle.
    pub anchors: Vec<Length2>,
    /// What the algorithm of the node around turns a node by, in degrees.
    pub turns: Vec<f64>,
    /// Adjust values that the algorithm of a node around it gives.
    pub adjusts: Vec<Option<f64>>,
    spent: usize,
    /// Whether something was made smaller or bigger than its constraints said.
    pub is_changed: bool,
}

impl<'a> Solver<'a> {
    pub fn new(
        data: &DataModel,
        graph: &'a Graph,
        tree: &'a Tree<'a>,
        context: &'a TextContext,
        fonts: &FontScheme,
    ) -> Self {
        let count = tree.nodes.len();
        let mut columns = [u8::MAX; KINDS];
        let mut width = 0;
        let mut add = |kind: ConstraintKind| {
            if columns[kind as usize] == u8::MAX {
                columns[kind as usize] = width as u8;
                width += 1;
            }
        };
        add(ConstraintKind::Width);
        add(ConstraintKind::Height);
        for resolved in tree.constraints.iter().flatten() {
            add(resolved.constraint.kind);
            add(resolved.constraint.reference_kind);
        }
        let directions = directions(tree);
        let texts = tree.nodes.iter().map(|node| {
            (node.kind() == AlgorithmKind::Text)
                .then(|| NodeText::new(data, graph, node, context, fonts))
                .flatten()
        });
        let texts: Vec<Option<NodeText>> = texts.collect();
        let mut by_context = vec![Vec::new(); graph.nodes.len()];
        for (index, node) in tree.nodes.iter().enumerate() {
            by_context[node.context].push(index);
        }
        Self {
            graph,
            tree,
            context,
            by_context,
            columns,
            width,
            values: vec![UNSET; count * width],
            scales: vec![(1.0, 1.0); count],
            factors: Vec::new(),
            font_groups: groups(tree, is_font_size),
            font_limits: vec![[f64::INFINITY; 2]; count],
            height_groups: groups(tree, |kind| kind == ConstraintKind::Height),
            heights: vec![f64::NEG_INFINITY; count],
            relative_margins: vec![[None; 4]; count],
            follows: vec![[None; 2]; count],
            directions,
            texts,
            sizes: vec![(0.0, 0.0); count],
            places: vec![(0.0, 0.0); count],
            anchors: vec![(0.0, 0.0); count],
            turns: vec![0.0; count],
            adjusts: vec![None; count],
            spent: 0,
            is_changed: false,
        }
    }

    fn direction(&self, kind: ConstraintKind) -> Direction {
        self.directions[kind as usize]
    }

    pub fn node(&self, node: usize) -> &'a PresentationNode<'a> {
        &self.tree.nodes[node]
    }

    /// A measure that a constraint gave, and none when there is no constraint for it.
    pub fn value(&self, node: usize, kind: ConstraintKind) -> Option<f64> {
        let column = self.columns[kind as usize];
        if column == u8::MAX {
            return None;
        }
        let value = self.values[node * self.width + usize::from(column)].value;
        (!value.is_nan()).then_some(value)
    }

    fn slot(&mut self, node: usize, kind: ConstraintKind) -> Option<&mut Value> {
        let column = self.columns[kind as usize];
        (column != u8::MAX).then(|| &mut self.values[node * self.width + usize::from(column)])
    }

    /// The width and the height of a node.
    pub fn extent(&self, node: usize) -> Length2 {
        let length = |kind, offset| {
            let offset = self.value(node, offset).unwrap_or(0.0);
            (self.length(node, kind) + offset).max(0.0)
        };
        (
            length(ConstraintKind::Width, ConstraintKind::WidthOffset),
            length(ConstraintKind::Height, ConstraintKind::HeightOffset),
        )
    }

    /// The width or the height of a node without its offset: from its constraint, from those of two
    /// of its edges, or that of the node around it.
    fn length(&self, node: usize, kind: ConstraintKind) -> f64 {
        let (mut at, mut scale) = (node, 1.0);
        loop {
            if let Some(value) = self
                .value(at, kind)
                .or_else(|| self.between_edges(at, kind))
            {
                return (value * scale).max(0.0);
            }
            match self.node(at).parent {
                Some(parent) => {
                    at = parent;
                    let around = self.scales[parent];
                    scale *= if kind == ConstraintKind::Width {
                        around.0
                    } else {
                        around.1
                    };
                }
                None => return 0.0,
            }
        }
    }

    /// The length that two edges of a node give.
    fn between_edges(&self, node: usize, kind: ConstraintKind) -> Option<f64> {
        let edge = |kind| self.value(node, kind).filter(|value| value.is_finite());
        let [near, center, far] = edges(kind);
        match (edge(near), edge(center), edge(far)) {
            (Some(near), _, Some(far)) => Some(far - near),
            (Some(near), Some(center), _) => Some((center - near) * 2.0),
            (_, Some(center), Some(far)) => Some((far - center) * 2.0),
            _ => None,
        }
    }

    /// Where an edge or the middle of a node is, when its constraints are about others.
    fn edge(&self, node: usize, kind: ConstraintKind) -> Option<f64> {
        use ConstraintKind as K;
        let (length, part) = match kind {
            K::Left => (K::Width, 0.0),
            K::CenterX => (K::Width, 0.5),
            K::Right => (K::Width, 1.0),
            K::Top => (K::Height, 0.0),
            K::CenterY => (K::Height, 0.5),
            K::Bottom => (K::Height, 1.0),
            _ => return None,
        };
        let size = finite(self.length(node, length), 0.0);
        let parts = [0.0, 0.5, 1.0];
        let known = edges(length).into_iter().zip(parts);
        let known = known.filter_map(|(edge, part)| Some((self.value(node, edge)?, part)));
        let (at, known) = known.into_iter().next().unwrap_or((0.0, 0.0));
        Some(at + (part - known) * size)
    }

    /// Sets a measure from outside the constraints, such as the length of a connector.
    pub fn set(&mut self, node: usize, kind: ConstraintKind, value: f64) {
        if let Some(slot) = self.slot(node, kind) {
            *slot = Value { value, owner: 0 };
        }
    }

    /// The first of the nodes whose font size is the one of a node.
    pub fn font_group(&self, node: usize) -> usize {
        self.font_groups[node] as usize
    }

    pub fn font_sizes(&self, node: usize) -> FontSizes {
        let limits = self.font_limits[self.font_groups[node] as usize];
        let primary = self.value(node, ConstraintKind::PrimaryFontSize);
        let primary = primary
            .filter(|size| *size > 0.0)
            .unwrap_or(DEFAULT_FONT_SIZE)
            .min(limits[0]);
        let secondary = self.value(node, ConstraintKind::SecondaryFontSize);
        let secondary = secondary
            .filter(|size| *size > 0.0)
            .map(|size| size.min(limits[1]));
        // Sizes that come from others are whole points, as the ones that are fitted.
        let whole = |size: f64| size.floor().clamp(1.0, MAXIMUM_FONT_SIZE);
        let (primary, secondary) = (whole(primary), secondary.map(whole));
        match (self.follows[node], secondary) {
            ([Some(part), _], Some(secondary)) => {
                FontSizes::new(whole(secondary * part).min(limits[0]), Some(secondary))
            }
            ([None, Some(part)], Some(_)) => {
                FontSizes::new(primary, Some(whole(primary * part).min(limits[1])))
            }
            _ => FontSizes::new(primary, secondary),
        }
    }

    /// The insets of the text at a font size: left, top, right and bottom, in points.
    pub fn insets(&self, node: usize, sizes: FontSizes) -> [f64; 4] {
        let mut insets = [INSET * sizes.primary; 4];
        for (index, kind) in MARGINS.into_iter().enumerate() {
            if let Some((kind, factor)) = self.relative_margins[node][index] {
                let is_primary = kind == ConstraintKind::PrimaryFontSize;
                insets[index] = factor
                    * if is_primary {
                        sizes.primary
                    } else {
                        sizes.secondary
                    };
            } else if let Some(value) = self.value(node, kind) {
                insets[index] = value;
            }
        }
        insets
    }

    /// A measure that the constraints of a node give, and not one from around it.
    fn own_value(&self, node: usize, kind: ConstraintKind) -> Option<f64> {
        self.value(node, kind).or_else(|| match kind {
            ConstraintKind::Width | ConstraintKind::Height => self.between_edges(node, kind),
            _ => None,
        })
    }

    fn measured_value(&self, node: usize, kind: ConstraintKind) -> Option<f64> {
        match kind {
            ConstraintKind::Width | ConstraintKind::Height => Some(self.length(node, kind)),
            ConstraintKind::PrimaryFontSize => Some(self.font_sizes(node).primary),
            ConstraintKind::SecondaryFontSize => Some(self.font_sizes(node).secondary),
            kind => self.value(node, kind).or_else(|| self.edge(node, kind)),
        }
    }

    /// Applies the constraints of a node to it and to what is in it.
    pub fn apply(&mut self, owner: usize) {
        self.apply_behind(owner, owner);
    }

    /// Applies the constraints of a node again, when what is in it up to the node `done` has its
    /// place. What is measured on that may be smaller now.
    pub fn apply_behind(&mut self, owner: usize, done: usize) {
        for _ in 0..4 {
            let missing = self.apply_once(owner, done, false);
            let is_known = |&(node, kind)| self.own_value(node, kind).is_some();
            if !missing.iter().any(is_known) {
                break;
            }
            // A constraint came before the one that it depends on.
        }
        if self.tree.constraints[owner]
            .iter()
            .any(|one| one.is_limited)
        {
            // What is measured on something that a limit made smaller later is so, too.
            self.apply_once(owner, done, true);
        }
    }

    /// How much smaller everything in the nodes around a node is made.
    fn scale_around(&self, node: usize) -> Length2 {
        let mut scale = (1.0, 1.0);
        let mut next = self.node(node).parent;
        while let Some(parent) = next {
            scale.0 *= self.scales[parent].0;
            scale.1 *= self.scales[parent].1;
            next = self.node(parent).parent;
        }
        scale
    }

    /// Applies the constraints of a node in their order, and gives the measures that some of them
    /// depend on and that have no values.
    fn apply_once(
        &mut self,
        owner: usize,
        done: usize,
        again: bool,
    ) -> Vec<(usize, ConstraintKind)> {
        let mut missing = Vec::new();
        let tree = self.tree;
        let scale = self.scales[owner];
        let around = self.scale_around(owner);
        // The measures of the node itself that are about what is in it, and are as small as that.
        let mut from_inside = [false; KINDS];
        for resolved in &tree.constraints[owner] {
            let constraint = resolved.constraint;
            let mut operator = constraint.operator;
            if again && resolved.is_limited && operator.is_plain() {
                operator = ConstraintOperator::AtMost;
            }
            let mut value = constraint.value;
            let mut is_inside = false;
            let mut scaled_as = Direction::None;
            if constraint.reference_kind != ConstraintKind::None {
                // Without the node that it depends on, the constraint says nothing.
                let Some(reference) = resolved.reference else {
                    continue;
                };
                let reference = reference as usize;
                let kind = constraint.reference_kind;
                if !is_font_size(kind) && self.own_value(reference, kind).is_none() {
                    missing.push((reference, kind));
                }
                let Some(found) = self.measured_value(reference, kind) else {
                    continue;
                };
                scaled_as = self.direction(kind);
                is_inside = scaled_as != Direction::None
                    && (reference != owner || from_inside[kind as usize]);
                value = if constraint.factor == 0.0 {
                    0.0
                } else {
                    found * constraint.factor
                };
            } else if value == 0.0
                && (constraint.operator == ConstraintOperator::Equal
                    || is_font_size(constraint.kind))
            {
                // It only says that the measures of several nodes are equal.
                continue;
            }
            let font = resolved
                .reference
                .filter(|_| is_font_size(constraint.reference_kind));
            let font = font.map(|reference| self.font_groups[reference as usize]);
            let part = |direction| match direction {
                Direction::X => scale.0,
                Direction::Y => scale.1,
                Direction::Both => scale.0.min(scale.1),
                Direction::None => 1.0,
            };
            let mut scale = part(self.direction(constraint.kind));
            if is_inside {
                // What is measured on something in the node is already as small as it has to be,
                // unless only the other direction was made smaller.
                scale = (scale / part(scaled_as)).min(1.0);
            }
            for &target in &resolved.targets {
                let target = target as usize;
                if target == 0 && value.is_infinite() {
                    // The whole is as big as the frame.
                    continue;
                }
                // What has its place is not changed any more.
                if target > owner && target < done {
                    let is_child = self.node(target).parent == Some(owner);
                    if !is_child || !is_about_contents(constraint.kind) {
                        continue;
                    }
                }
                let is_own = target == owner && !is_about_contents(constraint.kind);
                if target == owner {
                    from_inside[constraint.kind as usize] = is_inside || !is_own;
                }
                let mut scaled = if is_own { value } else { value * scale };
                let is_length = constraint.kind != ConstraintKind::AlignmentOffset;
                if constraint.reference_kind == ConstraintKind::None && is_length {
                    scaled *= match self.direction(constraint.kind) {
                        Direction::X => around.0,
                        Direction::Y => around.1,
                        Direction::Both => around.0.min(around.1),
                        Direction::None => 1.0,
                    };
                }
                let is_set = self.assign(target, constraint.kind, scaled, operator, owner);
                if is_set && is_font_size(constraint.kind) && constraint.operator.is_plain() {
                    let level = usize::from(constraint.kind == ConstraintKind::SecondaryFontSize);
                    let is_other = is_font_size(constraint.reference_kind)
                        && constraint.reference_kind != constraint.kind
                        && resolved.reference == Some(target as u32);
                    self.follows[target][level] = is_other.then_some(constraint.factor);
                }
                if let Some(index) = MARGINS.iter().position(|kind| *kind == constraint.kind) {
                    let is_own = font == Some(self.font_groups[target]);
                    self.relative_margins[target][index] =
                        is_own.then_some((constraint.reference_kind, constraint.factor));
                }
            }
        }
        // What the user scaled is as if the constraints had said it.
        let custom = self.node(owner).custom;
        if custom.scale.is_some() || custom.size != (None, None) {
            let extent = self.extent(owner);
            let (x, y) = custom.scale.unwrap_or((1.0, 1.0));
            let width = custom.size.0.map_or(extent.0 * x, |width| width / 36_000.0);
            let height = custom
                .size
                .1
                .map_or(extent.1 * y, |height| height / 36_000.0);
            self.set(owner, ConstraintKind::Width, width);
            self.set(owner, ConstraintKind::Height, height);
        }
        missing
    }

    fn assign(
        &mut self,
        node: usize,
        kind: ConstraintKind,
        mut value: f64,
        operator: ConstraintOperator,
        owner: usize,
    ) -> bool {
        if let Some((_, _, factor)) = (self.factors.iter())
            .find(|(target, known, _)| *target as usize == node && *known == kind)
        {
            value *= factor;
        }
        let Some(&mut old) = self.slot(node, kind) else {
            return false;
        };
        let mut giver = owner as u32;
        match operator {
            // What a node around says counts more than what the node says itself.
            ConstraintOperator::None | ConstraintOperator::Equal => {
                if old.owner != NONE && old.owner < giver {
                    return false;
                }
            }
            ConstraintOperator::AtLeast if !old.value.is_nan() => {
                value = old.value.max(value);
                giver = old.owner;
            }
            ConstraintOperator::AtMost if !old.value.is_nan() => {
                value = old.value.min(value);
                giver = old.owner;
            }
            _ => {}
        }
        if kind == ConstraintKind::Height {
            value = value.max(self.heights[self.height_groups[node] as usize]);
        }
        if let Some(slot) = self.slot(node, kind) {
            *slot = Value {
                value,
                owner: giver,
            };
        }
        true
    }

    /// Lays out everything in a frame, in millimetres.
    pub fn solve(&mut self, width: f64, height: f64) {
        if self.tree.nodes.is_empty() {
            return;
        }
        let empty = std::mem::take(&mut self.values);
        for _ in 0..4 {
            self.values.clone_from(&empty);
            self.set(0, ConstraintKind::Width, width);
            self.set(0, ConstraintKind::Height, height);
            self.arrange(0);
            if !self.fit_texts() {
                break;
            }
        }
        // The contents of the whole are in the frame as the root says.
        let root = self.node(0);
        self.places[0] = alignment(root, (width, height), self.sizes[0]);
    }

    /// Places what is in a node, and finds its size.
    pub fn arrange(&mut self, node: usize) {
        let range = node * self.width..self.tree.nodes[node].end * self.width;
        self.spent += self.tree.nodes[node].end - node;
        let found = self.node(node);
        if found.children.is_empty() || found.kind() == AlgorithmKind::Connector {
            self.apply(node);
            self.sizes[node] = self.size_of_leaf(node);
            return;
        }
        let saved: Vec<Value> = self.values[range].to_vec();
        self.attempt(node, &saved, (1.0, 1.0));
        if self.overflow(node).is_none() {
            return;
        }
        self.is_changed = true;
        if self.relax(node, &saved) {
            return;
        }
        let mut scale = (1.0, 1.0);
        for _ in 0..4 {
            let Some((x, y)) = self.overflow(node).filter(|_| self.spent <= BUDGET) else {
                break;
            };
            scale = (step_down(scale.0 * x), step_down(scale.1 * y));
            self.attempt(node, &saved, scale);
        }
    }

    /// Places what is in a node when it is made smaller by a factor.
    pub fn attempt(&mut self, node: usize, saved: &[Value], scale: Length2) {
        self.restore(node, saved, scale);
        self.apply(node);
        let content = match self.node(node).kind() {
            AlgorithmKind::Linear => self.linear(node),
            AlgorithmKind::Snake => self.snake(node, saved),
            AlgorithmKind::Cycle => self.cycle(node),
            AlgorithmKind::HierarchyRoot => self.hierarchy_root(node),
            AlgorithmKind::HierarchyChild => self.hierarchy_child(node),
            AlgorithmKind::Pyramid => self.pyramid(node),
            _ => self.composite(node),
        };
        self.sizes[node] = content;
        // A node with a shape is as big as it is said to be, with the contents inside.
        if self.node(node).has_visible_shape() {
            let extent = self.extent(node);
            let size = (finite(extent.0, content.0), finite(extent.1, content.1));
            let (x, y) = alignment(self.node(node), size, content);
            for &child in &self.node(node).children {
                self.places[child].0 += x;
                self.places[child].1 += y;
            }
            self.anchors[node].0 += x;
            self.anchors[node].1 += y;
            self.sizes[node] = size;
        }
    }

    /// Brings the measures in a node back to what they were before it was placed, made smaller.
    pub fn restore(&mut self, node: usize, saved: &[Value], scale: Length2) {
        let start = node * self.width;
        self.values[start..start + saved.len()].copy_from_slice(saved);
        self.scales[node] = scale;
        if scale == (1.0, 1.0) {
            return;
        }
        for &(kind, _) in ConstraintKind::NAMES {
            let column = self.columns[kind as usize];
            let factor = match self.direction(kind) {
                Direction::X => scale.0,
                Direction::Y => scale.1,
                Direction::Both => scale.0.min(scale.1),
                Direction::None => 1.0,
            };
            if column == u8::MAX || factor == 1.0 {
                continue;
            }
            for child in node + 1..self.tree.nodes[node].end {
                self.values[child * self.width + usize::from(column)].value *= factor;
            }
        }
    }

    /// The factors that bring the contents of a node into it, when they are too big.
    fn overflow(&self, node: usize) -> Option<Length2> {
        let found = self.node(node);
        let (width, height) = self.extent(node);
        let content = self.sizes[node];
        let part = |room: f64, size: f64| {
            if size > room * (1.0 + 1e-9) && size > 0.0 && room.is_finite() {
                room / size
            } else {
                1.0
            }
        };
        let (x, y) = (part(width, content.0), part(height, content.1));
        let both = (x.min(y), x.min(y));
        let factors = match found.kind() {
            AlgorithmKind::Linear => {
                if self.is_line_in_line(node) {
                    return None;
                }
                let is_plane = found.parameter(ParameterKind::Fallback) == Some("2D");
                match (is_plane, is_vertical(found)) {
                    (true, _) => both,
                    (_, true) => (1.0, y),
                    (_, false) => (x, 1.0),
                }
            }
            AlgorithmKind::Cycle => both,
            AlgorithmKind::HierarchyRoot | AlgorithmKind::HierarchyChild => {
                // A hierarchy is made smaller as a whole.
                let outer = found.parent.map(|parent| self.node(parent).kind());
                match outer {
                    Some(AlgorithmKind::HierarchyRoot | AlgorithmKind::HierarchyChild) => {
                        (1.0, 1.0)
                    }
                    _ => both,
                }
            }
            _ => (1.0, 1.0),
        };
        (factors != (1.0, 1.0)).then_some(factors)
    }

    /// Whether the room of a line is that of another line around it with the same direction, which
    /// is made smaller as a whole then.
    fn is_line_in_line(&self, node: usize) -> bool {
        let down = is_vertical(self.node(node));
        let kind = if down {
            ConstraintKind::Height
        } else {
            ConstraintKind::Width
        };
        let mut at = node;
        while self.value(at, kind).is_none() && self.between_edges(at, kind).is_none() {
            let Some(parent) = self.node(at).parent else {
                return false;
            };
            let around = self.node(parent);
            match around.kind() {
                AlgorithmKind::Linear if is_vertical(around) == down => return true,
                AlgorithmKind::Linear | AlgorithmKind::Composite => at = parent,
                _ => return false,
            }
        }
        false
    }

    /// The size of a node without anything in it.
    fn size_of_leaf(&mut self, node: usize) -> Length2 {
        let found = self.node(node);
        let (width, height) = self.extent(node);
        let explicit = |kind, value: f64| match self.value(node, kind) {
            Some(_) => finite(value, 0.0),
            None => 0.0,
        };
        match found.kind() {
            // Room between others is only as big as it is said to be.
            AlgorithmKind::Space if found.shape.is_none_or(|shape| shape.kind.is_none()) => {
                let sign = |kind, value| {
                    let own = self.value(node, kind);
                    own.filter(|own| *own < 0.0).unwrap_or(value)
                };
                let width = sign(
                    ConstraintKind::Width,
                    explicit(ConstraintKind::Width, width),
                );
                let height = sign(
                    ConstraintKind::Height,
                    explicit(ConstraintKind::Height, height),
                );
                (width, height)
            }
            AlgorithmKind::Text => {
                let width = finite(width, 0.0);
                let grows = found
                    .rules
                    .first()
                    .is_some_and(|rule| is_growth(rule) && !found.custom.keeps_text);
                let height = finite(height, 0.0);
                if !grows {
                    return (width, height);
                }
                let grown = self.grown_height(node, width, height, self.font_sizes(node));
                self.is_changed |= grown != height;
                let height = grown;
                self.set(node, ConstraintKind::Height, height);
                (width, height)
            }
            AlgorithmKind::Space | AlgorithmKind::Connector => {
                (finite(width, 0.0), finite(height, 0.0))
            }
            // What is made for others is as big as they are.
            _ if !found.has_visible_shape() => (0.0, 0.0),
            _ => (finite(width, 0.0), finite(height, 0.0)),
        }
    }

    /// The first height from `height` on, in steps, that the text of a node fits into.
    fn grown_height(&self, node: usize, width: f64, height: f64, sizes: FontSizes) -> f64 {
        let Some(text) = self.texts[node].as_ref() else {
            return height;
        };
        let insets = self.insets(node, sizes);
        let (area, has_simple_room) = self.text_area(node, width, height.max(0.1));
        let (across, down) = (
            (insets[0] + insets[2]) * POINT,
            (insets[1] + insets[3]) * POINT,
        );
        let room = text.measure(self.context, sizes, area.width * PIXELS - across);
        let needed = (room.height + down) / PIXELS;
        let step = if height > 0.0 {
            height / GROWTH_STEPS
        } else {
            0.0
        };
        let round = |needed: f64| match step > 0.0 {
            true => height + ((needed - height) / step - 1e-6).ceil().max(0.0) * step,
            false => needed.max(height),
        };
        if has_simple_room {
            return round(needed);
        }
        // The room in a shape does not grow as the shape does.
        let mut height = round(needed).max(height);
        for _ in 0..24 {
            let area = self.text_area(node, width, height).0;
            if self.fits_in(node, sizes, area) {
                break;
            }
            height += if step > 0.0 {
                step
            } else {
                height.max(1.0) * 0.1
            };
        }
        height
    }

    /// Whether the text of a node is turned with its shape, and does not stand upright in it.
    pub fn is_text_turned(&self, node: usize) -> bool {
        let rotation = self.node(node).parameter(ParameterKind::AutoTextRotation);
        matches!(rotation, Some("grav" | "none"))
    }

    /// The part of a node where its text can be, before the insets, and whether that is all of it.
    /// The place is relative to the node, or to its shape before that is turned when the text is
    /// turned with it.
    pub fn text_area(&self, node: usize, width: f64, height: f64) -> (Rect, bool) {
        let (width, height) = match self.is_text_turned(node) && self.quarter_turns(node) % 2 == 1 {
            true => (height, width),
            false => (width, height),
        };
        let whole = Rect::new(0.0, 0.0, width, height);
        let Some(geometry) = self.geometry(node) else {
            return (whole, true);
        };
        let quarter = if self.is_text_turned(node) {
            0
        } else {
            self.quarter_turns(node)
        };
        let size = if quarter % 2 == 1 {
            Size::new(height, width)
        } else {
            Size::new(width, height)
        };
        // Lines and shapes smaller than a pixel have no room.
        if let Geometry::Preset(preset) = &geometry {
            if preset.shape.name() == "rect" {
                return (whole, true);
            }
        }
        let area = geometry.evaluate(size).text_rectangle;
        let area = match quarter {
            0 => area,
            1 => Rect::new(
                width - area.y - area.height,
                area.x,
                area.height,
                area.width,
            ),
            2 => Rect::new(
                width - area.x - area.width,
                height - area.y - area.height,
                area.width,
                area.height,
            ),
            _ => Rect::new(
                area.y,
                height - area.x - area.width,
                area.height,
                area.width,
            ),
        };
        if area.width.is_finite() && area.height.is_finite() {
            (area, false)
        } else {
            (whole, true)
        }
    }

    /// How many quarter turns the shape of a node is turned by, when it is turned by nothing else.
    pub fn quarter_turns(&self, node: usize) -> u32 {
        let rotation = self.node(node).shape.map_or(0.0, |shape| shape.rotation);
        let quarter = (rotation / 90.0).rem_euclid(4.0);
        if (quarter - quarter.round()).abs() < 1e-3 {
            quarter.round() as u32 % 4
        } else {
            0
        }
    }

    /// The outline of the shape of a node, when it is a preset shape.
    pub fn geometry(&self, node: usize) -> Option<Geometry> {
        let template = self.node(node).shape?;
        let shape = PresetShape::from_name(template.kind.as_deref()?)?;
        let names: Vec<&str> = shape
            .definition()
            .adjusts()
            .map(|guide| &*guide.name)
            .collect();
        let mut adjusts: Vec<_> = template
            .adjusts
            .iter()
            .filter_map(|(index, value)| {
                let name = names.get((*index as usize).checked_sub(1)?)?;
                let unit = if is_angle(shape.name(), *index) {
                    60_000.0
                } else {
                    100_000.0
                };
                Some((ferroui_openxml::SmallStr::from(*name), value * unit))
            })
            .collect();
        if let (Some(value), Some(name)) = (self.adjusts[node], names.first()) {
            adjusts = vec![(ferroui_openxml::SmallStr::from(*name), value)];
        }
        Some(Geometry::Preset(PresetGeometry { shape, adjusts }))
    }

    /// Whether the text of a node fits into a part of it, in millimetres, without its insets.
    fn fits_in(&self, node: usize, sizes: FontSizes, area: Rect) -> bool {
        let Some(text) = self.texts[node].as_ref() else {
            return true;
        };
        let insets = self.insets(node, sizes);
        let width = area.width * PIXELS - (insets[0] + insets[2]) * POINT;
        let height = area.height * PIXELS - (insets[1] + insets[3]) * POINT;
        text.is_empty() || text.fits(self.context, sizes, width, height)
    }

    fn fits_at(&self, node: usize, sizes: FontSizes, size: Length2) -> bool {
        self.texts[node]
            .as_ref()
            .is_none_or(|text| text.is_empty() || text.keeps_sizes)
            || self.fits_in(node, sizes, self.text_area(node, size.0, size.1).0)
    }

    /// Changes what the rules of a node allow until its contents fit. `false` when that is not
    /// enough; then everything is changed as far as it goes.
    fn relax(&mut self, node: usize, saved: &[Value]) -> bool {
        let tree = self.tree;
        for rule in &tree.nodes[node].rules {
            if self.spent > BUDGET {
                break;
            }
            let targets = tree.rule_targets(self.graph, node, &rule.target);
            let Some(&first) = targets.first() else {
                continue;
            };
            let fits = match rule.kind {
                ConstraintKind::PrimaryFontSize => self.relax_font(node, saved, rule, &targets),
                ConstraintKind::Width | ConstraintKind::Height | ConstraintKind::Spacing => {
                    self.relax_size(node, saved, rule, &targets, first)
                }
                _ => false,
            };
            if fits {
                return true;
            }
        }
        false
    }

    fn relax_font(&mut self, node: usize, saved: &[Value], rule: &Rule, targets: &[usize]) -> bool {
        let sizes = targets
            .iter()
            .map(|&target| self.font_sizes(target).primary);
        let most = sizes.fold(1.0, f64::max);
        let least = rule
            .value
            .filter(|size| size.is_finite())
            .unwrap_or(5.0)
            .max(1.0);
        let mut groups: Vec<u32> = targets
            .iter()
            .map(|&target| self.font_groups[target])
            .collect();
        groups.sort_unstable();
        groups.dedup();
        // The largest whole size where everything is in the node, and the texts in their shapes.
        let (mut low, mut high) = (least as i64, most as i64 - 1);
        let mut best = None;
        let mut tried = most as i64;
        let (before, limits) = (self.overflow(node), self.font_limits.clone());
        while low <= high && self.spent <= BUDGET {
            let middle = (low + high + 1) / 2;
            self.limit_fonts(&groups, middle as f64);
            self.attempt(node, saved, (1.0, 1.0));
            tried = middle;
            let fits = self.overflow(node).is_none()
                && targets.iter().all(|&target| {
                    // Texts with rules of their own are fitted when the sizes are known.
                    !self.node(target).rules.is_empty()
                        || self.fits_at(target, self.font_sizes(target), self.sizes[target])
                });
            if fits {
                best = Some(middle);
                low = middle + 1;
            } else {
                high = middle - 1;
            }
        }
        let size = best.unwrap_or(least as i64);
        if tried != size {
            self.limit_fonts(&groups, size as f64);
            self.attempt(node, saved, (1.0, 1.0));
        }
        if best.is_none() {
            // Smaller characters are of no use when the texts are not what is too big.
            let room = |found: Option<Length2>| found.map_or(1.0, |(x, y)| x.min(y));
            if room(self.overflow(node)) <= room(before) + 1e-6 {
                self.font_limits = limits;
                self.attempt(node, saved, (1.0, 1.0));
            }
        }
        best.is_some()
    }

    fn limit_fonts(&mut self, groups: &[u32], size: f64) {
        for &group in groups {
            self.font_limits[group as usize][0] = size;
        }
    }

    /// Makes a size smaller or bigger, as far as the rule goes and only as far as it has to.
    fn relax_size(
        &mut self,
        node: usize,
        saved: &[Value],
        rule: &Rule,
        targets: &[usize],
        first: usize,
    ) -> bool {
        let Some(last) = self.last_factor(node, rule, first) else {
            return false;
        };
        if (last - 1.0).abs() < 1e-9 {
            return false;
        }
        self.factors.retain(|(target, kind, _)| {
            *kind != rule.kind || !targets.contains(&(*target as usize))
        });
        let start = self.factors.len();
        self.factors.extend(
            targets
                .iter()
                .map(|&target| (target as u32, rule.kind, last)),
        );
        let change = |solver: &mut Self, part: f64| {
            let factor = 1.0 + (last - 1.0) * part;
            solver.factors[start..]
                .iter_mut()
                .for_each(|one| one.2 = factor);
            solver.attempt(node, saved, (1.0, 1.0));
            solver.overflow(node).is_none()
        };
        if !change(self, 1.0) {
            return false;
        }
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..10 {
            if self.spent > BUDGET {
                break;
            }
            let middle = (low + high) / 2.0;
            if change(self, middle) {
                high = middle;
            } else {
                low = middle;
            }
        }
        change(self, high)
    }

    /// The factor that a rule lets a measure of a node go to.
    fn last_factor(&self, owner: usize, rule: &Rule, target: usize) -> Option<f64> {
        let current = self.measured_value(target, rule.kind)?;
        if let Some(factor) = rule.factor {
            let constraints = self.tree.constraints[owner].iter().rev();
            let given = constraints
                .filter(|one| one.constraint.kind == rule.kind)
                .find(|one| one.targets.contains(&(target as u32)))
                .map(|one| one.constraint.factor)
                .filter(|factor| *factor != 0.0);
            return Some(factor / given.unwrap_or(1.0));
        }
        let value = rule.maximum.or(rule.value)?;
        (value.is_finite() && current > 0.0).then_some(value / current)
    }

    /// Finds the font sizes for the sizes of the shapes, by the rules of the texts. `true` when a
    /// shape has to be placed again.
    fn fit_texts(&mut self) -> bool {
        let count = self.tree.nodes.len();
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); count];
        for node in 0..count {
            if self.texts[node].is_some() && !self.is_in_connector(node) {
                members[self.font_groups[node] as usize].push(node);
            }
        }
        let mut changed = false;
        for group in members.into_iter().filter(|group| !group.is_empty()) {
            changed |= self.fit_group(&group);
        }
        changed
    }

    fn is_in_connector(&self, node: usize) -> bool {
        self.node(node)
            .parent
            .is_some_and(|parent| self.node(parent).kind() == AlgorithmKind::Connector)
    }

    /// Fits the texts of nodes whose font sizes are equal. What their rules allow is done in the
    /// order of the rules, until the texts fit.
    pub fn fit_group(&mut self, group: &[usize]) -> bool {
        let tree = self.tree;
        let Some(&first) = group.first() else {
            return false;
        };
        let index = self.font_groups[first] as usize;
        let before = self.font_limits[index];
        let mut is_moved = false;
        let longest = group
            .iter()
            .map(|&node| tree.rules_for(node).len())
            .max()
            .unwrap_or(0);
        for step in 0..longest {
            // The shapes of one kind have the same rule, and are changed together.
            let mut kinds: Vec<(&Rule, Vec<usize>)> = Vec::new();
            for &node in group {
                let Some(&rule) = tree.rules_for(node).get(step) else {
                    continue;
                };
                if let Some((_, nodes)) = kinds.iter_mut().find(|(known, _)| *known == rule) {
                    nodes.push(node);
                } else if kinds.len() < 16 {
                    kinds.push((rule, vec![node]));
                }
            }
            for (rule, nodes) in kinds {
                if self.all_fit(&nodes) {
                    continue;
                }
                match rule.kind {
                    ConstraintKind::PrimaryFontSize => self.shrink_fonts(index, 0, rule, &nodes),
                    ConstraintKind::SecondaryFontSize => self.shrink_fonts(index, 1, rule, &nodes),
                    ConstraintKind::Height => is_moved |= self.grow_group(&nodes, rule),
                    ConstraintKind::Width if self.widen_group(&nodes, rule) => {
                        // Everything is placed again before the sizes of the fonts are looked for.
                        if !self.is_in_connector(first) {
                            return true;
                        }
                    }
                    _ => {}
                }
            }
        }
        // Another font size changes something only where a size or another text depends on it.
        let is_smaller = self.font_limits[index] != before;
        let is_used = || {
            tree.constraints.iter().flatten().any(|one| {
                let constraint = one.constraint;
                is_font_size(constraint.reference_kind)
                    && (direction(constraint.kind) != Direction::None
                        || is_font_size(constraint.kind))
                    && one.reference.is_some_and(|reference| {
                        self.font_groups[reference as usize] as usize == index
                    })
            })
        };
        is_moved || is_smaller && is_used()
    }

    fn all_fit(&self, nodes: &[usize]) -> bool {
        nodes
            .iter()
            .all(|&node| self.fits_at(node, self.font_sizes(node), self.sizes[node]))
    }

    /// Finds the largest whole size of the first (0) or the other levels (1) that the texts of nodes
    /// fit with.
    fn shrink_fonts(&mut self, group: usize, level: usize, rule: &Rule, nodes: &[usize]) {
        let value = rule.value.filter(|value| value.is_finite());
        let size = nodes.iter().map(|&node| {
            let sizes = self.font_sizes(node);
            if level == 0 {
                sizes.primary
            } else {
                sizes.secondary
            }
        });
        let (least, most) = (
            value.unwrap_or(5.0).clamp(1.0, MAXIMUM_FONT_SIZE) as i64,
            size.fold(1.0, f64::max) as i64,
        );
        let (mut low, mut high) = (least, most - 1);
        let mut best = None;
        while low <= high {
            let middle = (low + high + 1) / 2;
            self.font_limits[group][level] = middle as f64;
            if self.all_fit(nodes) {
                best = Some(middle);
                low = middle + 1;
            } else {
                high = middle - 1;
            }
        }
        if let Some(size) = best.or((least < most).then_some(least)) {
            self.font_limits[group][level] = size as f64;
        }
    }

    /// Makes the shapes of a group higher, as far as a rule goes.
    fn grow_group(&mut self, group: &[usize], rule: &Rule) -> bool {
        let Some(&ruled) = group.first() else {
            return false;
        };
        let limit = match (rule.factor, rule.value.or(rule.maximum)) {
            (None, Some(value)) if value.is_infinite() => f64::INFINITY,
            _ => self.last_factor(ruled, rule, ruled).unwrap_or(1.0),
        };
        let mut is_moved = false;
        for &node in group {
            let (sizes, size) = (self.font_sizes(node), self.sizes[node]);
            if self.fits_at(node, sizes, size) {
                continue;
            }
            let needed = self
                .grown_height(node, size.0, size.1, sizes)
                .min(size.1 * limit);
            if needed > size.1 + 1e-6 {
                let index = self.height_groups[node] as usize;
                self.heights[index] = self.heights[index].max(needed);
                is_moved = true;
            }
        }
        if is_moved {
            for &node in group {
                let index = self.height_groups[node] as usize;
                self.sizes[node].1 = self.sizes[node].1.max(self.heights[index]);
            }
        }
        is_moved
    }

    /// Makes the shapes of a group wider, as far as a rule goes. The line that they are in makes them
    /// smaller again when they do not fit into it.
    fn widen_group(&mut self, group: &[usize], rule: &Rule) -> bool {
        let Some(&ruled) = group.first() else {
            return false;
        };
        let is_done = |&(target, kind, _): &(u32, ConstraintKind, f64)| {
            kind == ConstraintKind::Width && target as usize == ruled
        };
        if rule.factor.is_none() || self.factors.iter().any(is_done) {
            return false;
        }
        let Some(limit) = self
            .last_factor(ruled, rule, ruled)
            .filter(|limit| *limit > 1.0)
        else {
            return false;
        };
        let factor = |step: u32| 1.0 + (limit - 1.0) * f64::from(step) / f64::from(WIDENING_STEPS);
        let step = (1..WIDENING_STEPS).find(|&step| {
            group.iter().all(|&node| {
                let size = self.sizes[node];
                self.fits_at(node, self.font_sizes(node), (size.0 * factor(step), size.1))
            })
        });
        let factor = factor(step.unwrap_or(WIDENING_STEPS));
        for &node in group {
            self.factors
                .push((node as u32, ConstraintKind::Width, factor));
            self.sizes[node].0 *= factor;
        }
        true
    }
}

/// The first node of the group of each node that equal constraints make for some measures.
fn groups(tree: &Tree<'_>, is_kind: fn(ConstraintKind) -> bool) -> Vec<u32> {
    let mut first: Vec<u32> = (0..tree.nodes.len() as u32).collect();
    fn find(first: &mut [u32], mut node: u32) -> u32 {
        while first[node as usize] != node {
            first[node as usize] = first[first[node as usize] as usize];
            node = first[node as usize];
        }
        node
    }
    for one in tree.constraints.iter().flatten() {
        let is_equal = one.constraint.operator == ConstraintOperator::Equal;
        if !is_equal || !is_kind(one.constraint.kind) {
            continue;
        }
        let Some(&head) = one.targets.first() else {
            continue;
        };
        let head = find(&mut first, head);
        // The sizes of characters are also equal to that of another node.
        let constraint = one.constraint;
        let is_same = is_font_size(constraint.kind)
            && constraint.reference_kind == constraint.kind
            && constraint.factor == 1.0;
        let other = one.reference.filter(|_| is_same);
        for &target in one.targets.iter().chain(&other) {
            let other = find(&mut first, target);
            let head = find(&mut first, head);
            first[other.max(head) as usize] = other.min(head);
        }
    }
    (0..first.len() as u32)
        .map(|node| find(&mut first, node))
        .collect()
}

/// The edges and the middle that a width or a height is between.
fn edges(kind: ConstraintKind) -> [ConstraintKind; 3] {
    use ConstraintKind as K;
    match kind {
        K::Width => [K::Left, K::CenterX, K::Right],
        _ => [K::Top, K::CenterY, K::Bottom],
    }
}

/// Whether a measure of a node is not one of its box, but how what is in it is placed.
fn is_about_contents(kind: ConstraintKind) -> bool {
    use ConstraintKind as K;
    matches!(
        kind,
        K::Spacing | K::SiblingSpacing | K::SecondarySiblingSpacing | K::Diameter
    )
}

fn is_font_size(kind: ConstraintKind) -> bool {
    matches!(
        kind,
        ConstraintKind::PrimaryFontSize | ConstraintKind::SecondaryFontSize
    )
}

fn is_growth(rule: &Rule) -> bool {
    rule.kind == ConstraintKind::Height
        && rule.value.or(rule.maximum).is_some_and(f64::is_infinite)
        && rule.factor.is_none()
}

/// The next smaller scale that Office tries.
pub(super) fn step_down(scale: f64) -> f64 {
    let steps = (scale * SCALE_STEPS + 1e-6).floor();
    if steps < 8.0 || scale >= 1.0 {
        scale
    } else {
        steps / SCALE_STEPS
    }
}

pub(super) fn finite(value: f64, other: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        other
    }
}

/// Whether a line of nodes goes down or up.
pub(super) fn is_vertical(node: &PresentationNode<'_>) -> bool {
    matches!(
        node.parameter(ParameterKind::LinearDirection),
        Some("fromT" | "fromB")
    )
}

/// Where contents start in a room, by the alignment of the node.
pub(super) fn alignment(node: &PresentationNode<'_>, room: Length2, content: Length2) -> Length2 {
    let part = |kind, near: &str, far: &str| match node.parameter(kind) {
        Some(value) if value == near => 0.0,
        Some(value) if value == far => 1.0,
        _ => 0.5,
    };
    (
        (finite(room.0, content.0) - content.0)
            * part(ParameterKind::HorizontalAlignment, "l", "r"),
        (finite(room.1, content.1) - content.1) * part(ParameterKind::VerticalAlignment, "t", "b"),
    )
}

/// Whether an adjust value of a preset shape is an angle, which definitions give in degrees.
fn is_angle(shape: &str, index: u32) -> bool {
    match shape {
        "arc" | "pie" | "chord" | "blockArc" => index <= 2,
        "circularArrow" | "leftCircularArrow" | "leftRightCircularArrow" => {
            (2..=4).contains(&index)
        }
        _ => false,
    }
}
