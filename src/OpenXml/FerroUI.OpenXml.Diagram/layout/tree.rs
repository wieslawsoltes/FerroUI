//! The presentation tree: the layout nodes that a definition makes for the points of the data, and
//! which of them each constraint and rule is about.

use super::graph::{matches, Graph};
use crate::model::{
    Algorithm, AlgorithmKind, AxisKind, AxisStep, ConnectionKind, Constraint, ConstraintKind,
    ConstraintOperator, DataModel, ElementKind, ForEach, LayoutDefinition, LayoutItem, LayoutNode,
    ParameterKind, Point, PointKind, Relationship, Rule, ShapeTemplate, Target, Variables,
};
use ferroui_openxml::{units, Ns};
use std::borrow::Cow;
use std::collections::HashMap;

/// How many layout nodes a diagram can have, how deep they can be, and how many items of the
/// definition are looked at. Loops of a broken definition end there.
const MAXIMUM_NODES: usize = 20_000;
const MAXIMUM_DEPTH: usize = 250;
const MAXIMUM_ITEMS: usize = 400_000;
/// How many pairs of a constraint and a layout node are kept.
const MAXIMUM_TARGETS: usize = 2_000_000;

/// What a user changed of a shape, from the properties of its presentation point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Custom {
    /// Factors of the size, or 1.
    pub scale: Option<(f64, f64)>,
    /// A size in EMU.
    pub size: (Option<f64>, Option<f64>),
    /// Moved by parts of the own size.
    pub offset: (f64, f64),
    /// Moved by parts of the room to the shape beside it, or of the own size where there is none.
    pub neighbor_offset: (f64, f64),
    /// Turned, in degrees.
    pub angle: f64,
    pub flips: (bool, bool),
    /// The sizes of the characters are those of the text.
    pub keeps_text: bool,
    /// For a shape on a circle: a factor of the radius, and the way along the circle as a part of
    /// the one to the next shape.
    pub radius: Option<f64>,
    pub along: f64,
}

/// A layout node for a point of the data.
#[derive(Clone, Debug)]
pub(crate) struct PresentationNode<'d> {
    pub definition: &'d LayoutNode,
    /// The point it was made for, in the [`Graph`].
    pub context: usize,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// The first node behind this one and everything in it.
    pub end: usize,
    pub algorithm: Option<&'d Algorithm>,
    pub shape: Option<&'d ShapeTemplate>,
    /// The points whose texts it shows.
    pub shown: Vec<usize>,
    pub constraints: Vec<&'d Constraint>,
    pub rules: Vec<&'d Rule>,
    /// The variables with those of the nodes around it.
    pub variables: Variables,
    /// The presentation point of the file that stood for this node, in the list of points.
    pub saved: Option<usize>,
    pub custom: Custom,
}

impl PresentationNode<'_> {
    pub fn kind(&self) -> AlgorithmKind {
        self.algorithm
            .map_or(AlgorithmKind::Composite, |algorithm| algorithm.kind)
    }

    pub fn parameter(&self, kind: ParameterKind) -> Option<&str> {
        self.algorithm?.parameter(kind)
    }

    /// Whether the outline and the fill of a shape can be seen.
    pub fn has_visible_shape(&self) -> bool {
        self.shape.is_some_and(|shape| {
            (shape.kind.is_some() || shape.picture.is_some()) && !shape.hides_geometry
        })
    }
}

/// A constraint with the nodes it is about.
#[derive(Clone, Debug)]
pub(crate) struct Resolved<'d> {
    pub constraint: Cow<'d, Constraint>,
    pub targets: Vec<u32>,
    /// The node with the measure it depends on.
    pub reference: Option<u32>,
    /// Another constraint says how big the measure can be at most, as a part of another one.
    pub is_limited: bool,
}

pub(crate) struct Tree<'d> {
    /// The root is the first one; everything in a node follows it.
    pub nodes: Vec<PresentationNode<'d>>,
    /// The constraints of each node.
    pub constraints: Vec<Vec<Resolved<'d>>>,
    /// For each node without rules of its own, those of the nodes around it about its font size.
    outer_rules: Vec<Vec<&'d Rule>>,
}

/// Finds the presentation points of a file again.
struct Saved {
    /// By the point they stand for and the name of the layout node.
    points: HashMap<(String, String), Vec<usize>>,
    used: HashMap<(usize, usize), usize>,
    /// For the name of a layout node, whether its shapes show the text of their own point, and
    /// those of others.
    shows: HashMap<String, (bool, bool)>,
}

impl Saved {
    fn new(data: &DataModel) -> Self {
        let mut points: HashMap<(String, String), Vec<usize>> = HashMap::new();
        let mut names = HashMap::new();
        for (index, point) in data.points.iter().enumerate() {
            if point.kind != PointKind::Presentation {
                continue;
            }
            if let (Some(shown), Some(name)) =
                (point.property("presAssocID"), point.property("presName"))
            {
                names.insert(&*point.id, (shown, name));
                points
                    .entry((shown.to_owned(), name.to_owned()))
                    .or_default()
                    .push(index);
            }
        }
        let mut shows: HashMap<String, (bool, bool)> = HashMap::new();
        for connection in &data.connections {
            if connection.kind != ConnectionKind::PresentationOf {
                continue;
            }
            if let Some(&(own, name)) = names.get(&*connection.destination) {
                let shows = shows.entry(name.to_owned()).or_default();
                let is_own = *connection.source == *own;
                shows.0 |= is_own;
                shows.1 |= !is_own;
            }
        }
        Self {
            points,
            used: HashMap::new(),
            shows,
        }
    }
}

struct Builder<'d, 'g> {
    data: &'g DataModel,
    graph: &'g Graph,
    saved: Saved,
    loops: HashMap<&'d str, &'d ForEach>,
    nodes: Vec<PresentationNode<'d>>,
    /// For each node, whether its definition says which texts it shows.
    is_told: Vec<bool>,
    items: usize,
}

impl<'d> Tree<'d> {
    pub fn new(data: &DataModel, graph: &Graph, definition: &'d LayoutDefinition) -> Self {
        let mut loops = HashMap::new();
        collect_loops(&definition.root.items, &mut loops);
        let mut builder = Builder {
            data,
            graph,
            saved: Saved::new(data),
            loops,
            nodes: Vec::new(),
            is_told: Vec::new(),
            items: 0,
        };
        if !graph.nodes.is_empty() {
            builder.node(&definition.root, 0, None, 0);
        }
        let mut tree = Self {
            nodes: builder.nodes,
            constraints: Vec::new(),
            outer_rules: Vec::new(),
        };
        tree.resolve(graph);
        tree.outer_rules = vec![Vec::new(); tree.nodes.len()];
        for owner in 0..tree.nodes.len() {
            for rule in tree.nodes[owner].rules.clone() {
                let is_size = matches!(
                    rule.kind,
                    ConstraintKind::PrimaryFontSize | ConstraintKind::SecondaryFontSize
                );
                if !is_size {
                    continue;
                }
                for target in tree.rule_targets(graph, owner, &rule.target) {
                    if tree.nodes[target].rules.is_empty() {
                        tree.outer_rules[target].push(rule);
                    }
                }
            }
        }
        tree
    }

    /// The nodes in a node, and not the node itself.
    fn inside(&self, node: usize, relationship: Relationship) -> Vec<usize> {
        match relationship {
            Relationship::Itself => vec![node],
            Relationship::Child => self.nodes[node].children.clone(),
            Relationship::Descendant => (node + 1..self.nodes[node].end).collect(),
        }
    }

    fn targets(&self, graph: &Graph, owner: usize, target: &Target, limit: usize) -> Vec<u32> {
        let is_target = |&node: &usize| {
            let found = &self.nodes[node];
            let kind = graph.nodes[found.context].kind;
            // What is made once for the whole diagram is of the kind of what it shows.
            let kind = match found.shown.first() {
                Some(&shown) if kind == PointKind::Document => graph.nodes[shown].kind,
                _ => kind,
            };
            target
                .name
                .as_ref()
                .is_none_or(|name| found.definition.name == *name)
                && matches(kind, target.kind)
        };
        // A constraint for the node itself does not have to name it.
        if target.relationship == Relationship::Itself {
            return vec![owner as u32];
        }
        let found = self.inside(owner, target.relationship);
        found
            .into_iter()
            .filter(is_target)
            .take(limit)
            .map(|node| node as u32)
            .collect()
    }

    fn resolve(&mut self, graph: &Graph) {
        let mut left = MAXIMUM_TARGETS;
        for owner in 0..self.nodes.len() {
            let mut resolved = Vec::with_capacity(self.nodes[owner].constraints.len());
            // The constraints for the same nodes follow each other.
            let mut last: Option<(&Target, Vec<u32>)> = None;
            let all = &self.nodes[owner].constraints;
            for &constraint in all {
                let targets = match &last {
                    Some((target, found)) if **target == constraint.target => found.clone(),
                    _ => self.targets(graph, owner, &constraint.target, left),
                };
                last = Some((&constraint.target, targets.clone()));
                let mut constraint = Cow::Borrowed(constraint);
                let mut reference = None;
                // Names that no node has here are only variables: what depends on them depends on
                // what they are measured on.
                for _ in 0..8 {
                    if constraint.reference_kind == ConstraintKind::None {
                        break;
                    }
                    let found = self.targets(graph, owner, &constraint.reference, 1);
                    reference = found.first().copied();
                    if reference.is_some() || constraint.reference.name.is_none() {
                        break;
                    }
                    let is_given = |one: &&Constraint| {
                        one.kind == constraint.reference_kind
                            && one.target == constraint.reference
                            && one.operator.is_plain()
                            && (one.reference_kind != ConstraintKind::None || one.value != 0.0)
                    };
                    let Some(given) = all.iter().copied().find(is_given) else {
                        break;
                    };
                    let next = constraint.to_mut();
                    next.reference_kind = given.reference_kind;
                    next.reference = given.reference.clone();
                    next.value = given.value * next.factor;
                    next.factor *= given.factor;
                }
                left = left.saturating_sub(targets.len());
                resolved.push(Resolved {
                    constraint,
                    targets,
                    reference,
                    is_limited: false,
                });
            }
            // Two limits that say the opposite of each other for one measure have no effect.
            let limits = |one: &Constraint, operator| {
                one.operator == operator && one.reference_kind != ConstraintKind::None
            };
            let opposed: Vec<bool> = resolved
                .iter()
                .map(|one| {
                    let one = &*one.constraint;
                    let opposite = match one.operator {
                        ConstraintOperator::AtLeast => ConstraintOperator::AtMost,
                        ConstraintOperator::AtMost => ConstraintOperator::AtLeast,
                        _ => return false,
                    };
                    resolved.iter().any(|other| {
                        let other = &*other.constraint;
                        limits(other, opposite)
                            && other.kind == one.kind
                            && other.target == one.target
                            && other.reference_kind == one.reference_kind
                            && other.reference == one.reference
                            && other.factor == one.factor
                    })
                })
                .collect();
            let mut opposed = opposed.into_iter();
            resolved.retain(|_| !opposed.next().unwrap_or(false));
            let limits = resolved.iter().map(|one| &*one.constraint);
            let limits = limits.filter(|one| limits_a_part(one)).take(64);
            let mut limited: Vec<(ConstraintKind, Target)> =
                limits.map(|one| (one.kind, one.target.clone())).collect();
            for one in resolved.iter().filter(|one| is_form(&one.constraint)) {
                // What limits one side of a form limits the other one.
                let other = (one.constraint.kind, one.constraint.target.clone());
                let this = (one.constraint.reference_kind, other.1.clone());
                let is_inside = one.constraint.target.relationship != Relationship::Itself;
                match (limited.contains(&this), limited.contains(&other)) {
                    (true, false) => limited.push(other),
                    (false, true) => limited.push(this),
                    // The node around it limits it, too.
                    (false, false) if is_inside => limited.extend([this, other]),
                    _ => {}
                }
            }
            for one in &mut resolved {
                let constraint = &one.constraint;
                one.is_limited = limited
                    .iter()
                    .any(|(kind, target)| *kind == constraint.kind && *target == constraint.target);
            }
            self.constraints.push(resolved);
        }
    }

    /// The rules that fit the text of a node: its own ones, or those around it.
    pub fn rules_for(&self, node: usize) -> &[&'d Rule] {
        match self.nodes[node].rules.as_slice() {
            [] => &self.outer_rules[node],
            rules => rules,
        }
    }

    /// The nodes that a rule of a node is about.
    pub fn rule_targets(&self, graph: &Graph, owner: usize, target: &Target) -> Vec<usize> {
        let found = self.targets(graph, owner, target, usize::MAX);
        found.into_iter().map(|node| node as usize).collect()
    }

    /// The other children of the parent of a node.
    pub fn siblings(&self, node: usize) -> &[usize] {
        self.nodes[node]
            .parent
            .map_or(&[], |parent| &self.nodes[parent].children)
    }
}

/// Whether a constraint says how big a measure can be at most, as a part of another one.
fn limits_a_part(constraint: &Constraint) -> bool {
    constraint.operator == ConstraintOperator::AtMost
        && constraint.reference_kind != ConstraintKind::None
}

/// Whether a constraint says what part of its width the height of a node is, or the other way round.
pub(crate) fn is_form(constraint: &Constraint) -> bool {
    constraint.operator == ConstraintOperator::Equal
        && constraint.factor > 0.0
        && constraint.target == constraint.reference
        && matches!(
            (constraint.kind, constraint.reference_kind),
            (ConstraintKind::Width, ConstraintKind::Height)
                | (ConstraintKind::Height, ConstraintKind::Width)
        )
}

fn collect_loops<'d>(items: &'d [LayoutItem], loops: &mut HashMap<&'d str, &'d ForEach>) {
    for item in items {
        match item {
            LayoutItem::ForEach(one) => {
                if !one.name.is_empty() && one.reference.is_none() {
                    loops.entry(&one.name).or_insert(one);
                }
                collect_loops(&one.items, loops);
            }
            LayoutItem::Node(node) => collect_loops(&node.items, loops),
            LayoutItem::Choose(choose) => {
                for branch in &choose.branches {
                    collect_loops(&branch.items, loops);
                }
            }
            _ => {}
        }
    }
}

impl<'d> Builder<'d, '_> {
    fn node(
        &mut self,
        definition: &'d LayoutNode,
        context: usize,
        parent: Option<usize>,
        depth: usize,
    ) {
        if self.nodes.len() >= MAXIMUM_NODES {
            return;
        }
        let saved = self.find_saved(definition, context);
        let point = saved.map(|point| &self.data.points[point]);
        let mut variables = Variables::default();
        // What the user chose is in the presentation point; the rest is that of the definition.
        let chosen = point.and_then(|point| {
            point
                .properties
                .as_ref()?
                .child(Ns::DGM, "presLayoutVars")
                .map(Variables::read)
        });
        if let Some(chosen) = &chosen {
            variables.inherit(chosen);
        }
        for item in &definition.items {
            if let LayoutItem::Variables(own) = item {
                variables.inherit(own);
            }
        }
        if let Some(parent) = parent {
            variables.inherit(&self.nodes[parent].variables);
        }
        let index = self.nodes.len();
        self.nodes.push(PresentationNode {
            definition,
            context,
            parent,
            children: Vec::new(),
            end: index + 1,
            algorithm: None,
            shape: None,
            shown: Vec::new(),
            constraints: Vec::new(),
            rules: Vec::new(),
            variables,
            saved,
            custom: point.map(read_custom).unwrap_or_default(),
        });
        self.is_told.push(false);
        if let Some(parent) = parent {
            self.nodes[parent].children.push(index);
        }
        self.items(&definition.items, index, context, depth + 1);
        if parent.is_some() && !self.is_told[index] {
            self.show_as_saved(index);
        }
        let points = self.nodes[index]
            .shown
            .iter()
            .filter_map(|&shown| self.graph.nodes[shown].point);
        let mut texts = points
            .map(|point| &self.data.points[point])
            .filter(|point| point.text.is_some())
            .peekable();
        let keeps_text = texts.peek().is_some() && texts.all(Point::keeps_text_size);
        self.nodes[index].custom.keeps_text |= keeps_text;
        self.nodes[index].end = self.nodes.len();
    }

    /// Some files have definitions that do not say which texts the shapes show. Then it is what
    /// those with the same name have shown.
    fn show_as_saved(&mut self, node: usize) {
        let name = &*self.nodes[node].definition.name;
        let Some(&(itself, others)) = self.saved.shows.get(name) else {
            return;
        };
        let axis = match (itself, others) {
            (true, true) => AxisKind::DescendantOrSelf,
            (true, false) => AxisKind::Itself,
            _ => AxisKind::Descendant,
        };
        let context = self.nodes[node].context;
        let kind = if itself && !others {
            ElementKind::All
        } else {
            ElementKind::Node
        };
        self.nodes[node].shown = self.graph.select(context, &[AxisStep::new(axis, kind)]);
    }

    /// The presentation point of the file for a layout node. Several nodes with one name for one
    /// point are found in their order.
    fn find_saved(&mut self, definition: &LayoutNode, context: usize) -> Option<usize> {
        let point = self.graph.nodes[context].point?;
        let key = (
            self.data.points[point].id.to_string(),
            definition.name.to_string(),
        );
        let found = self.saved.points.get(&key)?;
        let used = self.saved.used.entry((found[0], context)).or_default();
        *used += 1;
        found.get(*used - 1).copied()
    }

    fn items(&mut self, items: &'d [LayoutItem], node: usize, context: usize, depth: usize) {
        if depth > MAXIMUM_DEPTH {
            return;
        }
        for item in items {
            self.items += 1;
            if self.items > MAXIMUM_ITEMS {
                return;
            }
            match item {
                LayoutItem::Algorithm(algorithm) => {
                    self.nodes[node].algorithm.get_or_insert(algorithm);
                }
                LayoutItem::Shape(shape) => {
                    self.nodes[node].shape.get_or_insert(shape);
                }
                LayoutItem::PresentationOf(path) => {
                    self.is_told[node] = true;
                    let mut shown = self.graph.select(context, path);
                    self.nodes[node].shown.append(&mut shown);
                }
                LayoutItem::Constraints(list) => self.nodes[node].constraints.extend(list),
                LayoutItem::Rules(list) => self.nodes[node].rules.extend(list),
                LayoutItem::Variables(_) => {}
                LayoutItem::ForEach(own) => {
                    // A loop that refers to another one is that loop, done from here.
                    let all = match &own.reference {
                        Some(name) => self.loops.get(&**name).copied(),
                        None => Some(own),
                    };
                    let Some(all) = all else { continue };
                    for next in self.graph.select(context, &all.path) {
                        self.items(&all.items, node, next, depth + 1);
                    }
                }
                LayoutItem::Node(definition) => self.node(definition, context, Some(node), depth),
                LayoutItem::Choose(choose) => {
                    let variables = self.nodes[node].variables;
                    let chosen = choose.branches.iter().find(|branch| {
                        branch.condition.as_ref().is_none_or(|condition| {
                            self.graph.holds(context, condition, &variables)
                        })
                    });
                    if let Some(chosen) = chosen {
                        self.items(&chosen.items, node, context, depth + 1);
                    }
                }
            }
        }
    }
}

fn read_custom(point: &crate::model::Point) -> Custom {
    let Some(properties) = &point.properties else {
        return Custom::default();
    };
    let percent = |name| {
        let value = f64::from(units::percent(properties.attr(name)?)?) / 100_000.0;
        Some(value.clamp(-1_000.0, 1_000.0))
    };
    let flag = |name| {
        properties
            .attr(name)
            .is_some_and(|value| units::on_off(Some(value)))
    };
    let length = |name| {
        let value = units::emu(properties.attr(name)?)? as f64;
        (value > 0.0).then_some(value)
    };
    let scale = (percent("custScaleX"), percent("custScaleY"));
    let offset = |x, y| (percent(x).unwrap_or(0.0), percent(y).unwrap_or(0.0));
    let angle = properties
        .attr("custAng")
        .and_then(|angle| angle.trim().parse::<f64>().ok());
    Custom {
        scale: (scale != (None, None)).then(|| {
            (
                scale.0.unwrap_or(1.0).max(0.0),
                scale.1.unwrap_or(1.0).max(0.0),
            )
        }),
        size: (length("custSzX"), length("custSzY")),
        offset: offset("custLinFactX", "custLinFactY"),
        neighbor_offset: offset("custLinFactNeighborX", "custLinFactNeighborY"),
        angle: angle.filter(|angle| angle.is_finite()).unwrap_or(0.0) / 60_000.0,
        flips: (flag("custFlipHor"), flag("custFlipVert")),
        keeps_text: flag("custT"),
        radius: percent("custRadScaleRad").filter(|radius| *radius > 0.0),
        along: percent("custRadScaleInc").unwrap_or(0.0),
    }
}
