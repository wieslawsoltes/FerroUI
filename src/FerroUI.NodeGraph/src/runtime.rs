//! Named, typed host inputs and outputs for embedding a graph without a UI.
//!
//! A runtime owns its definition and registry, validates edits before committing
//! them, and keeps host data separate from serializable document defaults. Input
//! batches are atomic; changed inputs invalidate only their downstream consumers.

use crate::data_tree::{DataPath, DataTree, Value};
use crate::eval::{evaluate_graph_with_inputs, EvalReport};
use crate::graph::NodeGraph;
use crate::node::NodeRegistry;
use crate::types::{NodeId, NodeState, PortSpec};
use crate::validation::{coerce_port_value_owned, validate_graph, GraphValidationReport};
use indexmap::IndexMap;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;

/// Address of one component input or output. Its direction is defined by the binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GraphPort {
    pub node: NodeId,
    pub port: usize,
}

impl GraphPort {
    pub const fn new(node: NodeId, port: usize) -> Self {
        Self { node, port }
    }
}

/// A rejected host operation. Failed batches and definition edits leave the
/// runtime's previously committed data, bindings, and solution intact.
#[derive(Clone, Debug)]
pub enum GraphRuntimeError {
    InvalidGraph(GraphValidationReport),
    InvalidBinding(String),
    UnknownInput(String),
    UnknownOutput(String),
    InvalidInput {
        name: String,
        path: DataPath,
        item: usize,
        message: String,
    },
    InvalidTime,
    PendingOutput {
        name: String,
        node: NodeId,
    },
    FailedOutput {
        name: String,
        node: NodeId,
        message: String,
    },
}

impl fmt::Display for GraphRuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidGraph(report) => write!(f, "Invalid definition: {report}"),
            Self::InvalidBinding(message) => f.write_str(message),
            Self::UnknownInput(name) => write!(f, "Unknown host input `{name}`"),
            Self::UnknownOutput(name) => write!(f, "Unknown host output `{name}`"),
            Self::InvalidInput {
                name,
                path,
                item,
                message,
            } => write!(
                f,
                "Host input `{name}`, branch {path}, item {item}: {message}"
            ),
            Self::InvalidTime => f.write_str("Evaluation time must be finite"),
            Self::PendingOutput { name, node } => {
                write!(f, "Host output `{name}` on {node} requires evaluation")
            }
            Self::FailedOutput {
                name,
                node,
                message,
            } => write!(f, "Host output `{name}` on {node} failed: {message}"),
        }
    }
}

impl std::error::Error for GraphRuntimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidGraph(report) => Some(report),
            _ => None,
        }
    }
}

/// Headless execution session over a validated definition.
///
/// Named inputs target unwired component inputs. Until a value is supplied, the
/// document's normal input default is used. Binding and setting host data do not
/// modify document defaults or its undo history. Multiple output names may expose
/// the same source; input aliases cannot compete for the same target.
///
/// Components remain responsible for their own evaluation errors and custom
/// payload contents. Custom type tags are checked at the host boundary; consumers
/// still downcast the payload to their application type.
pub struct GraphRuntime {
    graph: NodeGraph,
    registry: Arc<NodeRegistry>,
    inputs: IndexMap<String, GraphPort>,
    outputs: IndexMap<String, GraphPort>,
    input_values: IndexMap<String, DataTree>,
    // A momentary button remains dirty after producing a valid current result.
    // Track freshness separately from that scheduler flag.
    fresh_nodes: FxHashSet<NodeId>,
    last_report: Option<EvalReport>,
}

impl GraphRuntime {
    pub fn new(
        mut graph: NodeGraph,
        registry: Arc<NodeRegistry>,
    ) -> Result<Self, GraphRuntimeError> {
        require_valid_graph(&graph, &registry)?;
        graph.mark_all_dirty();
        Ok(Self {
            graph,
            registry,
            inputs: IndexMap::new(),
            outputs: IndexMap::new(),
            input_values: IndexMap::new(),
            fresh_nodes: FxHashSet::default(),
            last_report: None,
        })
    }

    /// Read-only definition and evaluation diagnostics. Use [`Self::output`] for
    /// host results: direct cached tree access does not perform freshness checks.
    pub fn graph(&self) -> &NodeGraph {
        &self.graph
    }

    pub fn registry(&self) -> &Arc<NodeRegistry> {
        &self.registry
    }

    /// Consumes the session, returning its definition with the latest caches.
    /// Host overrides are not written into the returned document's defaults.
    pub fn into_graph(self) -> NodeGraph {
        self.graph
    }

    pub fn input_bindings(&self) -> impl ExactSizeIterator<Item = (&str, GraphPort)> + '_ {
        self.inputs
            .iter()
            .map(|(name, port)| (name.as_str(), *port))
    }

    pub fn output_bindings(&self) -> impl ExactSizeIterator<Item = (&str, GraphPort)> + '_ {
        self.outputs
            .iter()
            .map(|(name, port)| (name.as_str(), *port))
    }

    pub fn bind_input(
        &mut self,
        name: impl Into<String>,
        node: NodeId,
        port: usize,
    ) -> Result<(), GraphRuntimeError> {
        let name = name.into();
        require_name(&name)?;
        if self.inputs.contains_key(&name) {
            return Err(GraphRuntimeError::InvalidBinding(format!(
                "Host input `{name}` is already bound"
            )));
        }
        let address = GraphPort::new(node, port);
        if let Some((other, _)) = self.inputs.iter().find(|(_, target)| **target == address) {
            return Err(GraphRuntimeError::InvalidBinding(format!(
                "Input {port} on {node} is already bound as `{other}`"
            )));
        }
        input_spec(&self.graph, &self.registry, &name, address)?;
        self.inputs.insert(name, address);
        Ok(())
    }

    pub fn bind_output(
        &mut self,
        name: impl Into<String>,
        node: NodeId,
        port: usize,
    ) -> Result<(), GraphRuntimeError> {
        let name = name.into();
        require_name(&name)?;
        if self.outputs.contains_key(&name) {
            return Err(GraphRuntimeError::InvalidBinding(format!(
                "Host output `{name}` is already bound"
            )));
        }
        let address = GraphPort::new(node, port);
        require_output(&self.graph, &self.registry, &name, address)?;
        self.outputs.insert(name, address);
        Ok(())
    }

    /// Current normalized host value, or `None` when this input uses its document
    /// fallback (or the name is not bound). This never exposes a mutable tree.
    pub fn input_value(&self, name: &str) -> Option<&DataTree> {
        self.input_values.get(name)
    }

    /// Sets one host tree, returning whether its normalized value changed.
    pub fn set_input(&mut self, name: &str, value: DataTree) -> Result<bool, GraphRuntimeError> {
        self.set_inputs([(name, value)]).map(|changed| changed != 0)
    }

    /// Validates and normalizes a complete input batch before committing anything.
    ///
    /// Duplicate names in a batch are rejected. Branch paths, order, empty branches,
    /// and item order are preserved. A value equal to the current normalized value
    /// creates no invalidation. Returns the number of changed input bindings.
    pub fn set_inputs<I, N>(&mut self, values: I) -> Result<usize, GraphRuntimeError>
    where
        I: IntoIterator<Item = (N, DataTree)>,
        N: AsRef<str>,
    {
        let mut names = FxHashSet::default();
        let mut changes = Vec::new();
        for (name, value) in values {
            let name = name.as_ref();
            if !names.insert(name.to_owned()) {
                return Err(GraphRuntimeError::InvalidBinding(format!(
                    "Host input `{name}` occurs more than once in the batch"
                )));
            }
            let address = *self
                .inputs
                .get(name)
                .ok_or_else(|| GraphRuntimeError::UnknownInput(name.into()))?;
            let spec = input_spec(&self.graph, &self.registry, name, address)?;
            let value = coerce_tree(name, value, &spec)?;
            if self
                .input_values
                .get(name)
                .is_some_and(|current| data_trees_equal(current, &value))
            {
                continue;
            }
            changes.push((name.to_owned(), address.node, value));
        }
        let changed = changes.len();
        let roots: Vec<_> = changes.iter().map(|(_, node, _)| *node).collect();
        for (name, _, value) in changes {
            self.input_values.insert(name, value);
        }
        self.invalidate(roots);
        Ok(changed)
    }

    /// Removes an override and restores document fallback on the next solution.
    pub fn clear_input(&mut self, name: &str) -> Result<bool, GraphRuntimeError> {
        let address = *self
            .inputs
            .get(name)
            .ok_or_else(|| GraphRuntimeError::UnknownInput(name.into()))?;
        if self.input_values.shift_remove(name).is_some() {
            self.invalidate([address.node]);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Clears all overrides in one invalidation pass, retaining named bindings.
    pub fn clear_inputs(&mut self) -> usize {
        let changed = self.input_values.len();
        let roots: Vec<_> = self
            .input_values
            .keys()
            .filter_map(|name| self.inputs.get(name).map(|port| port.node))
            .collect();
        self.input_values.clear();
        self.invalidate(roots);
        changed
    }

    /// Removes a binding and its value, restoring document fallback if necessary.
    pub fn unbind_input(&mut self, name: &str) -> bool {
        let Some(address) = self.inputs.shift_remove(name) else {
            return false;
        };
        if self.input_values.shift_remove(name).is_some() {
            self.invalidate([address.node]);
        }
        true
    }

    pub fn unbind_output(&mut self, name: &str) -> bool {
        self.outputs.shift_remove(name).is_some()
    }

    /// Evaluates once at a finite caller-supplied time. Explicit host evaluation
    /// runs even when the document's live-solution lock is set, restoring that flag
    /// afterward. Component failures are recorded in the returned report and nodes.
    pub fn evaluate(&mut self, time_secs: f64) -> Result<EvalReport, GraphRuntimeError> {
        if !time_secs.is_finite() {
            return Err(GraphRuntimeError::InvalidTime);
        }
        let bound: FxHashMap<_, _> = self
            .input_values
            .iter()
            .map(|(name, tree)| {
                let address = self.inputs[name];
                ((address.node, address.port), tree)
            })
            .collect();
        let locked = self.graph.solution_locked;
        self.graph.solution_locked = false;
        let report = evaluate_graph_with_inputs(&mut self.graph, &self.registry, time_secs, &bound);
        self.graph.solution_locked = locked;
        self.fresh_nodes.extend(self.graph.nodes.keys().copied());
        self.last_report = Some(report.clone());
        Ok(report)
    }

    pub fn last_report(&self) -> Option<&EvalReport> {
        self.last_report.as_ref()
    }

    /// Returns a current output, rejecting unevaluated, invalidated, and failed
    /// sources. Unaffected output branches remain readable after another input
    /// changes. Warning and disabled sources expose their actual evaluated trees.
    pub fn output(&self, name: &str) -> Result<&DataTree, GraphRuntimeError> {
        let address = self
            .outputs
            .get(name)
            .ok_or_else(|| GraphRuntimeError::UnknownOutput(name.into()))?;
        if !self.fresh_nodes.contains(&address.node) {
            return Err(GraphRuntimeError::PendingOutput {
                name: name.into(),
                node: address.node,
            });
        }
        let node = &self.graph.nodes[&address.node];
        if let NodeState::Error(message) = &node.state {
            return Err(GraphRuntimeError::FailedOutput {
                name: name.into(),
                node: address.node,
                message: message.clone(),
            });
        }
        node.output_tree(address.port)
            .ok_or_else(|| GraphRuntimeError::FailedOutput {
                name: name.into(),
                node: address.node,
                message: "The component did not produce its declared output".into(),
            })
    }

    /// Atomically replaces the definition after validating it and every existing
    /// host binding/value against the replacement. Failed replacement retains the
    /// old definition and readable outputs. Successful replacement needs a solution.
    pub fn replace_graph(&mut self, mut graph: NodeGraph) -> Result<(), GraphRuntimeError> {
        require_valid_graph(&graph, &self.registry)?;
        let mut values = IndexMap::new();
        for (name, address) in &self.inputs {
            let spec = input_spec(&graph, &self.registry, name, *address)?;
            if let Some(value) = self.input_values.get(name) {
                values.insert(name.clone(), coerce_tree(name, value.clone(), &spec)?);
            }
        }
        for (name, address) in &self.outputs {
            require_output(&graph, &self.registry, name, *address)?;
        }
        graph.mark_all_dirty();
        self.graph = graph;
        self.input_values = values;
        self.fresh_nodes.clear();
        self.last_report = None;
        Ok(())
    }

    /// Edits a cache-free definition copy and commits it only if structure and all
    /// existing bindings remain valid. This is a host-definition transaction;
    /// editor selection and undo/redo history are not copied into the candidate.
    pub fn edit_graph<R>(
        &mut self,
        edit: impl FnOnce(&mut NodeGraph) -> R,
    ) -> Result<R, GraphRuntimeError> {
        let mut candidate = self.graph.clone_definition();
        let result = edit(&mut candidate);
        self.replace_graph(candidate)?;
        Ok(result)
    }

    fn invalidate(&mut self, roots: impl IntoIterator<Item = NodeId>) {
        let mut visited: FxHashSet<NodeId> = roots.into_iter().collect();
        if visited.is_empty() {
            return;
        }
        let mut queue: VecDeque<_> = visited.iter().copied().collect();
        let mut consumers: FxHashMap<NodeId, Vec<NodeId>> = FxHashMap::default();
        for wire in self.graph.wires.values() {
            consumers
                .entry(wire.from_node)
                .or_default()
                .push(wire.to_node);
        }
        while let Some(id) = queue.pop_front() {
            if let Some(node) = self.graph.nodes.get_mut(&id) {
                node.dirty = true;
            }
            self.fresh_nodes.remove(&id);
            if let Some(children) = consumers.get(&id) {
                for &child in children {
                    if visited.insert(child) {
                        queue.push_back(child);
                    }
                }
            }
        }
    }
}

fn require_valid_graph(
    graph: &NodeGraph,
    registry: &NodeRegistry,
) -> Result<(), GraphRuntimeError> {
    let report = validate_graph(graph, registry);
    if report.is_valid() {
        Ok(())
    } else {
        Err(GraphRuntimeError::InvalidGraph(report))
    }
}

fn require_name(name: &str) -> Result<(), GraphRuntimeError> {
    if name.is_empty() || name.trim() != name || name.chars().any(char::is_control) {
        Err(GraphRuntimeError::InvalidBinding(
            "Binding names must be nonempty, trimmed, and contain no control characters".into(),
        ))
    } else {
        Ok(())
    }
}

fn input_spec(
    graph: &NodeGraph,
    registry: &NodeRegistry,
    name: &str,
    address: GraphPort,
) -> Result<PortSpec, GraphRuntimeError> {
    let invalid = || {
        GraphRuntimeError::InvalidBinding(format!(
            "Host input `{name}` references missing input {} on {}",
            address.port, address.node
        ))
    };
    let node = graph.nodes.get(&address.node).ok_or_else(invalid)?;
    let component = registry.get(&node.type_id).ok_or_else(invalid)?;
    let spec = component
        .inputs()
        .get(address.port)
        .cloned()
        .ok_or_else(invalid)?;
    if graph
        .wires
        .values()
        .any(|wire| wire.to_node == address.node && wire.to_port == address.port)
    {
        return Err(GraphRuntimeError::InvalidBinding(format!(
            "Host input `{name}` targets wired input {} on {}; disconnect it before binding",
            address.port, address.node
        )));
    }
    Ok(spec)
}

fn require_output(
    graph: &NodeGraph,
    registry: &NodeRegistry,
    name: &str,
    address: GraphPort,
) -> Result<(), GraphRuntimeError> {
    if graph
        .nodes
        .get(&address.node)
        .and_then(|node| registry.get(&node.type_id))
        .is_some_and(|component| address.port < component.outputs().len())
    {
        Ok(())
    } else {
        Err(GraphRuntimeError::InvalidBinding(format!(
            "Host output `{name}` references missing output {} on {}",
            address.port, address.node
        )))
    }
}

fn coerce_tree(
    name: &str,
    mut tree: DataTree,
    spec: &PortSpec,
) -> Result<DataTree, GraphRuntimeError> {
    for (path, values) in tree.branches_mut() {
        for (item, value) in values.iter_mut().enumerate() {
            *value = coerce_port_value_owned(std::mem::take(value), &spec.port_type).map_err(
                |message| GraphRuntimeError::InvalidInput {
                    name: name.into(),
                    path: path.clone(),
                    item,
                    message,
                },
            )?;
        }
    }
    Ok(tree)
}

/// Exact semantic equality for graph values, including concrete variant identity.
/// Floating-point bit patterns preserve signed zero; opaque custom payloads compare
/// tag, summary, and shared object identity without invoking application callbacks.
pub fn values_equal(left: &Value, right: &Value) -> bool {
    fn coordinates_equal<const N: usize>(left: &[f64; N], right: &[f64; N]) -> bool {
        left.iter()
            .zip(right)
            .all(|(left, right)| left.to_bits() == right.to_bits())
    }
    match (left, right) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(left), Value::Bool(right)) => left == right,
        (Value::Int(left), Value::Int(right)) => left == right,
        (Value::Float(left), Value::Float(right)) => left.to_bits() == right.to_bits(),
        (Value::Vec2(left), Value::Vec2(right)) => coordinates_equal(left, right),
        (Value::Vec3(left), Value::Vec3(right)) => coordinates_equal(left, right),
        (Value::Color(left), Value::Color(right)) => left == right,
        (Value::String(left), Value::String(right)) => left == right,
        (Value::Domain(a, b), Value::Domain(c, d)) => {
            a.to_bits() == c.to_bits() && b.to_bits() == d.to_bits()
        }
        (Value::Curve(left), Value::Curve(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| coordinates_equal(left, right))
        }
        (
            Value::Mesh {
                vertices: left,
                indices: left_indices,
            },
            Value::Mesh {
                vertices: right,
                indices: right_indices,
            },
        ) => {
            left_indices == right_indices
                && left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| coordinates_equal(left, right))
        }
        (Value::Custom(left), Value::Custom(right)) => {
            left.type_tag == right.type_tag
                && left.summary == right.summary
                && Arc::ptr_eq(&left.data, &right.data)
        }
        _ => false,
    }
}

/// Compares paths, branch insertion order, empty branches, and each concrete value.
pub fn data_trees_equal(left: &DataTree, right: &DataTree) -> bool {
    left.branch_count() == right.branch_count()
        && left.branches().iter().zip(right.branches()).all(
            |((left_path, left), (right_path, right))| {
                left_path == right_path
                    && left.len() == right.len()
                    && left
                        .iter()
                        .zip(right)
                        .all(|(left, right)| values_equal(left, right))
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::{EvalContext, FnComponent};
    use crate::types::{NodeCategory, NodeKind, ParamAccess, ParamWidget, PortType};

    fn arithmetic_runtime() -> (GraphRuntime, NodeId, NodeId, NodeId) {
        let registry = Arc::new(NodeRegistry::with_standard_library());
        let mut graph = NodeGraph::new("Host arithmetic");
        let add = graph.add_node(&registry, "math.add", 0.0, 0.0).unwrap();
        let multiply = graph.add_node(&registry, "math.mul", 200.0, 0.0).unwrap();
        let independent = graph.add_node(&registry, "math.add", 0.0, 200.0).unwrap();
        graph.set_input_default(add, 0, Value::Float(2.0));
        graph.set_input_default(add, 1, Value::Float(3.0));
        graph.set_input_default(multiply, 1, Value::Float(10.0));
        graph.connect(add, 0, multiply, 0, false).unwrap();
        let mut runtime = GraphRuntime::new(graph, registry).unwrap();
        runtime.bind_input("a", add, 0).unwrap();
        runtime.bind_input("b", add, 1).unwrap();
        runtime.bind_output("sum", add, 0).unwrap();
        runtime.bind_output("result", multiply, 0).unwrap();
        runtime.bind_output("independent", independent, 0).unwrap();
        (runtime, add, multiply, independent)
    }

    #[test]
    fn host_batches_are_atomic_incremental_and_noop_after_normalization() {
        let (mut runtime, _, _, _) = arithmetic_runtime();
        assert!(matches!(
            runtime.output("result"),
            Err(GraphRuntimeError::PendingOutput { .. })
        ));
        assert_eq!(runtime.evaluate(0.0).unwrap().evaluated_nodes, 3);
        let original = runtime.output("result").unwrap().clone();
        assert!(runtime
            .set_inputs([
                ("a", DataTree::single(Value::Int(7))),
                ("b", DataTree::single(Value::String("invalid".into())))
            ])
            .is_err());
        assert!(runtime.input_value("a").is_none());
        assert!(data_trees_equal(
            runtime.output("result").unwrap(),
            &original
        ));
        assert_eq!(runtime.evaluate(0.0).unwrap().evaluated_nodes, 0);

        assert_eq!(
            runtime
                .set_inputs([
                    ("a", DataTree::single(Value::Int(7))),
                    ("b", DataTree::single(Value::Float(4.0)))
                ])
                .unwrap(),
            2
        );
        assert!(runtime.output("result").is_err());
        assert!(runtime.output("independent").is_ok());
        assert_eq!(runtime.evaluate(0.0).unwrap().evaluated_nodes, 2);
        assert_eq!(
            runtime
                .output("result")
                .unwrap()
                .first_item()
                .unwrap()
                .as_float(),
            Some(110.0)
        );
        assert!(!runtime
            .set_input("a", DataTree::single(Value::Float(7.0)))
            .unwrap());
        assert_eq!(runtime.evaluate(0.0).unwrap().evaluated_nodes, 0);
        assert!(!runtime.graph().can_undo());
        assert!(runtime.clear_input("a").unwrap());
        assert_eq!(runtime.evaluate(0.0).unwrap().evaluated_nodes, 2);
        assert_eq!(
            runtime
                .output("sum")
                .unwrap()
                .first_item()
                .unwrap()
                .as_float(),
            Some(6.0)
        );
        assert!(runtime.unbind_input("b"));
        runtime.evaluate(0.0).unwrap();
        assert_eq!(
            runtime
                .output("result")
                .unwrap()
                .first_item()
                .unwrap()
                .as_float(),
            Some(50.0)
        );
    }

    #[test]
    fn trees_keep_paths_empty_branches_order_and_shared_custom_payloads() {
        let mut registry = NodeRegistry::new();
        registry.register(FnComponent {
            type_id: "host.document".into(),
            display_name: "Document input".into(),
            nickname: "Document".into(),
            category: NodeCategory::Params,
            description: "Pass a typed document tree through the host boundary".into(),
            kind: NodeKind::Component,
            default_widget: ParamWidget::None,
            inputs: vec![PortSpec::new(
                "D",
                "Documents",
                PortType::Custom("Document".into()),
                Value::Null,
            )
            .with_access(ParamAccess::Tree)],
            outputs: vec![PortSpec::new(
                "D",
                "Documents",
                PortType::Custom("Document".into()),
                Value::Null,
            )
            .with_access(ParamAccess::Tree)],
            eval_fn: Box::new(|ctx: &mut EvalContext<'_>| {
                ctx.set_output(0, ctx.input(0).clone());
                Ok(())
            }),
        });
        let registry = Arc::new(registry);
        let mut graph = NodeGraph::new("Documents");
        let node = graph
            .add_node(&registry, "host.document", 0.0, 0.0)
            .unwrap();
        let mut runtime = GraphRuntime::new(graph, registry).unwrap();
        runtime.bind_input("documents", node, 0).unwrap();
        runtime.bind_output("documents", node, 0).unwrap();
        let payload = Value::custom("Document", "Page 1", vec![1u8, 2, 3]);
        let mut tree = DataTree::new();
        tree.insert_branch(
            DataPath::from_slice(&[4, 2]),
            vec![payload.clone(), payload],
        );
        tree.insert_branch(DataPath::from_slice(&[9]), vec![]);
        runtime.set_input("documents", tree.clone()).unwrap();
        runtime.evaluate(0.0).unwrap();
        assert!(data_trees_equal(
            runtime.output("documents").unwrap(),
            &tree
        ));
        assert!(!runtime.set_input("documents", tree.clone()).unwrap());
        assert_eq!(runtime.evaluate(0.0).unwrap().evaluated_nodes, 0);
        assert!(runtime
            .set_input(
                "documents",
                DataTree::single(Value::custom("Image", "wrong tag", 0u8))
            )
            .is_err());
        let mut reordered = DataTree::new();
        for (path, items) in tree.branches().iter().rev() {
            reordered.insert_branch(path.clone(), items.clone());
        }
        assert!(!data_trees_equal(&tree, &reordered));
        assert!(runtime.set_input("documents", reordered).unwrap());
        assert_eq!(runtime.clear_inputs(), 1);
        runtime.evaluate(0.0).unwrap();
        assert!(runtime.output("documents").unwrap().is_empty());
    }

    #[test]
    fn bindings_and_transactional_edits_cannot_create_stale_or_ambiguous_outputs() {
        let (mut runtime, add, multiply, _) = arithmetic_runtime();
        assert!(runtime.bind_input("wired", multiply, 0).is_err());
        assert!(runtime.bind_input("alias", add, 0).is_err());
        assert!(runtime.bind_output("bad", add, 99).is_err());
        assert!(runtime.bind_output(" blank ", add, 0).is_err());
        runtime.evaluate(0.0).unwrap();
        assert!(runtime.edit_graph(|graph| graph.remove_node(add)).is_err());
        assert!(runtime.graph().nodes.contains_key(&add));
        assert_eq!(
            runtime
                .output("result")
                .unwrap()
                .first_item()
                .unwrap()
                .as_float(),
            Some(50.0)
        );
        assert!(runtime
            .set_inputs([
                ("a", DataTree::single(Value::Int(7))),
                ("a", DataTree::single(Value::Int(8)))
            ])
            .is_err());
        assert!(runtime.input_value("a").is_none());
        runtime
            .edit_graph(|graph| graph.set_input_default(multiply, 1, Value::Float(2.0)))
            .unwrap();
        assert!(matches!(
            runtime.output("result"),
            Err(GraphRuntimeError::PendingOutput { .. })
        ));
        runtime.evaluate(0.0).unwrap();
        assert_eq!(
            runtime
                .output("result")
                .unwrap()
                .first_item()
                .unwrap()
                .as_float(),
            Some(10.0)
        );
        assert!(runtime.evaluate(f64::NAN).is_err());
        assert!(runtime.output("result").is_ok());
    }

    #[test]
    fn host_evaluation_respects_current_button_results_and_explicitly_runs_locked_documents() {
        let registry = Arc::new(NodeRegistry::with_standard_library());
        let mut graph = NodeGraph::new("Host pulse");
        let button = graph
            .add_node(&registry, "params.button", 0.0, 0.0)
            .unwrap();
        graph.nodes.get_mut(&button).unwrap().widget = ParamWidget::Button { pressed: true };
        graph.solution_locked = true;
        let mut runtime = GraphRuntime::new(graph, registry).unwrap();
        runtime.bind_output("pulse", button, 0).unwrap();
        assert_eq!(runtime.evaluate(0.0).unwrap().evaluated_nodes, 1);
        assert_eq!(
            runtime
                .output("pulse")
                .unwrap()
                .first_item()
                .unwrap()
                .as_bool(),
            Some(true)
        );
        assert!(runtime.graph().solution_locked);
        assert_eq!(runtime.evaluate(0.0).unwrap().evaluated_nodes, 1);
        assert_eq!(
            runtime
                .output("pulse")
                .unwrap()
                .first_item()
                .unwrap()
                .as_bool(),
            Some(false)
        );
    }
}
