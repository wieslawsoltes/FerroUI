//! The points of the data as a tree, and the axes that a layout definition walks through it.

use crate::model::{
    AxisKind, AxisStep, Condition, ConditionOperator, ConnectionKind, DataModel, ElementKind,
    Function, HierarchyBranch, PointKind, VariableKind, Variables,
};
use ferroui_drawingml::xml::Named;
use std::collections::HashMap;

/// Deeper nodes of the data are left out: nobody can read them, and each level costs stack.
const MAXIMUM_DEPTH: usize = 40;
/// How many points are laid out.
const MAXIMUM_POINTS: usize = 12_000;

/// A point in the tree of the data. Transitions are siblings of the nodes they belong to: one to the
/// parent before the node, and one to the next sibling behind it.
#[derive(Clone, Debug)]
pub(crate) struct DataNode {
    /// The place in the list of points, or none for a transition that the file leaves out.
    pub point: Option<usize>,
    pub kind: PointKind,
    pub parent: Option<usize>,
    /// 0 for the document; a transition is as deep as the node it belongs to.
    pub depth: usize,
    pub children: Vec<usize>,
    /// The place among the children of the parent.
    pub place: usize,
    /// The first node behind this one and everything in it.
    pub end: usize,
}

/// The data as a tree, in the order of the document: the root is the first one.
#[derive(Clone, Debug, Default)]
pub(crate) struct Graph {
    pub nodes: Vec<DataNode>,
}

impl Graph {
    pub fn new(data: &DataModel) -> Self {
        let index = data.index();
        let mut children: HashMap<usize, Vec<&crate::model::Connection>> = HashMap::new();
        for connection in &data.connections {
            if connection.kind != ConnectionKind::ParentOf {
                continue;
            }
            if let Some(&source) = index.get(&*connection.source) {
                children.entry(source).or_default().push(connection);
            }
        }
        for list in children.values_mut() {
            list.sort_by_key(|connection| connection.source_order);
        }
        let mut graph = Self::default();
        let Some(root) = data
            .points
            .iter()
            .position(|point| point.kind == PointKind::Document)
        else {
            return graph;
        };
        let mut visited = vec![false; data.points.len()];
        visited[root] = true;
        graph.push(Some(root), PointKind::Document, None, 0);
        // A node is open while the nodes in it are added. The transition to its next sibling is
        // behind all of them.
        struct Open<'c> {
            node: usize,
            transition: Option<usize>,
            inner: std::slice::Iter<'c, &'c crate::model::Connection>,
        }
        let none = Vec::new();
        let inner = children.get(&root).unwrap_or(&none).iter();
        let mut open = vec![Open {
            node: 0,
            transition: None,
            inner,
        }];
        let transition = |id: &Option<_>| {
            let id: &ferroui_openxml::SmallStr = id.as_ref()?;
            index.get(&**id).copied()
        };
        while let Some(last) = open.last_mut() {
            let parent = last.node;
            let Some(connection) = last.inner.next() else {
                let sibling = last.transition;
                open.pop();
                graph.nodes[parent].end = graph.nodes.len();
                let depth = graph.nodes[parent].depth;
                if let Some(outer) = open.last() {
                    graph.push(
                        sibling,
                        PointKind::SiblingTransition,
                        Some(outer.node),
                        depth,
                    );
                }
                continue;
            };
            let Some(&point) = index.get(&*connection.destination) else {
                continue;
            };
            if visited[point] || !data.points[point].is_node() || graph.nodes.len() > MAXIMUM_POINTS
            {
                continue;
            }
            visited[point] = true;
            let depth = graph.nodes[parent].depth + 1;
            let before = transition(&connection.parent_transition);
            graph.push(before, PointKind::ParentTransition, Some(parent), depth);
            let node = graph.push(Some(point), data.points[point].kind, Some(parent), depth);
            let inner = children
                .get(&point)
                .filter(|_| depth < MAXIMUM_DEPTH)
                .unwrap_or(&none);
            let behind = transition(&connection.sibling_transition);
            open.push(Open {
                node,
                transition: behind,
                inner: inner.iter(),
            });
        }
        graph
    }

    fn push(
        &mut self,
        point: Option<usize>,
        kind: PointKind,
        parent: Option<usize>,
        depth: usize,
    ) -> usize {
        let index = self.nodes.len();
        let mut place = 0;
        if let Some(parent) = parent {
            place = self.nodes[parent].children.len();
            self.nodes[parent].children.push(index);
        }
        let end = index + 1;
        self.nodes.push(DataNode {
            point,
            kind,
            parent,
            depth,
            children: Vec::new(),
            place,
            end,
        });
        index
    }

    fn matches(&self, node: usize, kind: ElementKind) -> bool {
        matches(self.nodes[node].kind, kind)
    }

    /// The siblings of a node with itself.
    fn siblings(&self, node: usize) -> &[usize] {
        match self.nodes[node].parent {
            Some(parent) => &self.nodes[parent].children,
            None => &[],
        }
    }

    /// Whether this is the transition behind the last sibling.
    fn is_last_transition(&self, node: usize) -> bool {
        self.nodes[node].kind == PointKind::SiblingTransition
            && self.nodes[node].place + 1 == self.siblings(node).len()
    }

    /// The nodes on an axis, in the order of the document; ancestors from the inside out.
    fn axis(&self, node: usize, axis: AxisKind) -> Vec<usize> {
        let this = &self.nodes[node];
        let ancestors = || std::iter::successors(this.parent, |&parent| self.nodes[parent].parent);
        match axis {
            AxisKind::Itself => vec![node],
            AxisKind::Child => this.children.clone(),
            AxisKind::Descendant => (node + 1..this.end).collect(),
            AxisKind::DescendantOrSelf => (node..this.end).collect(),
            AxisKind::Parent => this.parent.into_iter().collect(),
            AxisKind::Ancestor => ancestors().collect(),
            AxisKind::AncestorOrSelf => std::iter::once(node).chain(ancestors()).collect(),
            AxisKind::FollowingSibling => self
                .siblings(node)
                .get(this.place + 1..)
                .unwrap_or_default()
                .to_vec(),
            AxisKind::PrecedingSibling => self
                .siblings(node)
                .get(..this.place)
                .unwrap_or_default()
                .to_vec(),
            AxisKind::Following => (this.end..self.nodes.len()).collect(),
            AxisKind::Preceding => (0..node)
                .filter(|&one| self.nodes[one].end <= node)
                .collect(),
            AxisKind::Root => vec![0],
            AxisKind::None => Vec::new(),
        }
    }

    /// The nodes at the end of a path, each once.
    pub fn select(&self, context: usize, path: &[AxisStep]) -> Vec<usize> {
        self.select_with_origins(context, path)
            .into_iter()
            .map(|(node, _)| node)
            .collect()
    }

    /// The nodes at the end of a path, with the nodes that the last step started from.
    fn select_with_origins(&self, context: usize, path: &[AxisStep]) -> Vec<(usize, usize)> {
        if path.is_empty() || context >= self.nodes.len() {
            return Vec::new();
        }
        let mut current = vec![(context, context)];
        for step in path {
            let mut next: Vec<(usize, usize)> = Vec::new();
            let mut seen = vec![
                false;
                if current.len() > 1 {
                    self.nodes.len()
                } else {
                    0
                }
            ];
            for (origin, _) in current {
                let mut found = self.axis(origin, step.axis);
                found.retain(|&node| {
                    self.matches(node, step.kind)
                        && !(step.hides_last_transition && self.is_last_transition(node))
                });
                for node in step_through(&found, step) {
                    if let Some(seen) = seen.get_mut(node) {
                        if std::mem::replace(seen, true) {
                            continue;
                        }
                    }
                    next.push((node, origin));
                }
            }
            current = next;
        }
        current
    }

    /// The place of the first node of a path among its siblings that the path counts, from 1, and
    /// how many there are.
    fn position(&self, context: usize, path: &[AxisStep]) -> Option<(usize, usize)> {
        let node = *self.select(context, path).first()?;
        let kind = path.last().map_or(ElementKind::All, |step| step.kind);
        // Nodes and transitions are counted each for themselves.
        let counts = |&&one: &&usize| match kind {
            ElementKind::All => {
                self.nodes[one].kind == self.nodes[node].kind
                    || self.matches(one, ElementKind::Node) && self.matches(node, ElementKind::Node)
            }
            kind => self.matches(one, kind),
        };
        let siblings: Vec<usize> = self.siblings(node).iter().filter(counts).copied().collect();
        let place = siblings.iter().position(|&one| one == node).unwrap_or(0);
        Some((place + 1, siblings.len().max(1)))
    }

    /// Whether a condition is true for a node.
    pub fn holds(&self, context: usize, condition: &Condition, variables: &Variables) -> bool {
        let path = &condition.path[..];
        let number = match condition.function {
            Function::Variable => return compare_variable(condition, variables),
            Function::Count => self.select(context, path).len(),
            Function::Position => self.position(context, path).map_or(0, |(place, _)| place),
            Function::ReversePosition => self
                .position(context, path)
                .map_or(0, |(place, count)| count + 1 - place),
            Function::PositionEven => self
                .position(context, path)
                .map_or(0, |(place, _)| usize::from(place % 2 == 0)),
            Function::PositionOdd => self
                .position(context, path)
                .map_or(0, |(place, _)| usize::from(place % 2 == 1)),
            Function::Depth => {
                let first = self
                    .select(context, path)
                    .first()
                    .copied()
                    .unwrap_or(context);
                self.nodes[first].depth
            }
            Function::MaximumDepth => {
                let found = self.select_with_origins(context, path);
                let depth = |&(node, origin): &(usize, usize)| {
                    self.nodes[node]
                        .depth
                        .saturating_sub(self.nodes[origin].depth)
                };
                found.iter().map(depth).max().unwrap_or(0)
            }
        };
        let value = match &*condition.value {
            "true" => 1.0,
            "false" => 0.0,
            text => text.parse::<f64>().unwrap_or(0.0),
        };
        compare(number as f64, condition.operator, value)
    }
}

/// Whether a point is of a kind that a definition asks for. Transitions are only what is asked for
/// by their own names.
pub(super) fn matches(point: PointKind, kind: ElementKind) -> bool {
    match kind {
        ElementKind::All => true,
        ElementKind::Document => point == PointKind::Document,
        ElementKind::Node => matches!(point, PointKind::Node | PointKind::Assistant),
        ElementKind::Normal => point == PointKind::Node,
        ElementKind::NotNormal => matches!(point, PointKind::Document | PointKind::Assistant),
        ElementKind::Assistant => point == PointKind::Assistant,
        ElementKind::NotAssistant => matches!(point, PointKind::Document | PointKind::Node),
        ElementKind::ParentTransition => point == PointKind::ParentTransition,
        ElementKind::SiblingTransition => point == PointKind::SiblingTransition,
        ElementKind::Presentation => false,
    }
}

/// Every `step`th of the nodes from the start on, as many as are asked for.
fn step_through(found: &[usize], step: &AxisStep) -> Vec<usize> {
    let count = found.len() as i64;
    let start = match i64::from(step.start) {
        0 => 1,
        from_end if from_end < 0 => count + 1 + from_end,
        start => start,
    };
    let limit = if step.count == 0 {
        usize::MAX
    } else {
        step.count as usize
    };
    let stride = if step.step == 0 {
        1
    } else {
        i64::from(step.step)
    };
    std::iter::successors(Some(start), |at| at.checked_add(stride))
        .take_while(|at| (1..=count).contains(at))
        .take(limit)
        .map(|at| found[at as usize - 1])
        .collect()
}

fn compare(number: f64, operator: ConditionOperator, value: f64) -> bool {
    match operator {
        ConditionOperator::Equal => number == value,
        ConditionOperator::NotEqual => number != value,
        ConditionOperator::Greater => number > value,
        ConditionOperator::Less => number < value,
        ConditionOperator::AtLeast => number >= value,
        ConditionOperator::AtMost => number <= value,
    }
}

fn compare_variable(condition: &Condition, variables: &Variables) -> bool {
    let is = |known: &str| match condition.operator {
        ConditionOperator::NotEqual => *condition.value != *known,
        _ => *condition.value == *known,
    };
    let flag = |known: Option<bool>| {
        let wanted = matches!(&*condition.value, "1" | "true" | "on");
        let equal = known.unwrap_or(false) == wanted;
        equal == (condition.operator != ConditionOperator::NotEqual)
    };
    let number = |known: Option<i32>| {
        let value = condition.value.parse().unwrap_or(0.0);
        compare(f64::from(known.unwrap_or(-1)), condition.operator, value)
    };
    match condition.argument {
        VariableKind::Direction => is(if variables.is_reversed == Some(true) {
            "rev"
        } else {
            "norm"
        }),
        VariableKind::HierarchyBranch => {
            is(variables.branch.unwrap_or(HierarchyBranch::Standard).name())
        }
        VariableKind::OrganizationChart => flag(variables.is_organization_chart),
        VariableKind::BulletEnabled => flag(variables.bullets_enabled),
        VariableKind::ChildMaximum => number(variables.child_maximum),
        VariableKind::ChildPreference => number(variables.child_preference),
        // These only say how a program animates and edits the diagram; the defaults are known.
        VariableKind::AnimateOne => is("none"),
        VariableKind::AnimationLevel => is("none"),
        VariableKind::ResizeHandles => is("rel"),
        VariableKind::None => false,
    }
}
