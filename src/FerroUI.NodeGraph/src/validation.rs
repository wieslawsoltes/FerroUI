//! Structural validation and explicit value conversion for graph hosts and editors.
//!
//! Validation does not execute components. Disconnected inputs are valid document
//! structure; required-input and component-specific failures belong to evaluation.

use crate::data_tree::Value;
use crate::eval::topological_order;
use crate::graph::NodeGraph;
use crate::node::NodeRegistry;
use crate::types::{NodeId, ParamWidget, PortType, WireId};
use indexmap::IndexMap;
use rustc_hash::FxHashSet;
use std::borrow::Cow;
use std::fmt;

/// Stable machine-readable classification of a structural graph error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphDiagnosticCode {
    UnknownComponent,
    NodeIdentity,
    InputLayout,
    OutputLayout,
    InvalidNodeLayout,
    InvalidWidget,
    InvalidDefault,
    WireIdentity,
    MissingSourceNode,
    MissingTargetNode,
    InvalidSourcePort,
    InvalidTargetPort,
    IncompatiblePorts,
    DuplicateConnection,
    CyclicDependency,
}

/// One structural error, with an optional editor navigation target.
/// All diagnostics returned by [`validate_graph`] have error severity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphDiagnostic {
    pub code: GraphDiagnosticCode,
    pub node: Option<NodeId>,
    pub wire: Option<WireId>,
    pub message: String,
}

/// Errors in deterministic node/wire insertion order, followed by cyclic nodes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphValidationReport {
    pub diagnostics: Vec<GraphDiagnostic>,
}

impl GraphValidationReport {
    pub fn is_valid(&self) -> bool {
        self.diagnostics.is_empty()
    }

    pub fn len(&self) -> usize {
        self.diagnostics.len()
    }

    pub fn is_empty(&self) -> bool {
        self.diagnostics.is_empty()
    }

    fn push(
        &mut self,
        code: GraphDiagnosticCode,
        node: Option<NodeId>,
        wire: Option<WireId>,
        message: String,
    ) {
        self.diagnostics.push(GraphDiagnostic {
            code,
            node,
            wire,
            message,
        });
    }
}

impl fmt::Display for GraphValidationReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_valid() {
            return f.write_str("The definition is structurally valid");
        }
        for (index, diagnostic) in self.diagnostics.iter().enumerate() {
            if index != 0 {
                f.write_str("\n")?;
            }
            f.write_str(&diagnostic.message)?;
        }
        Ok(())
    }
}

impl std::error::Error for GraphValidationReport {}

/// Checks document identity, registered components, port storage, defaults,
/// endpoint existence, declared wire compatibility, duplicates, and cycles.
///
/// Port metadata is captured once per node. Runtime output caches and selection
/// are deliberately excluded: neither is part of the executable definition.
pub fn validate_graph(graph: &NodeGraph, registry: &NodeRegistry) -> GraphValidationReport {
    let mut report = GraphValidationReport::default();
    let mut ports = IndexMap::new();
    for (&id, node) in &graph.nodes {
        if node.id != id {
            report.push(
                GraphDiagnosticCode::NodeIdentity,
                Some(id),
                None,
                format!("Node {id} stores a different identifier ({})", node.id),
            );
        }
        if node.position.iter().any(|v| !v.is_finite())
            || node.size.iter().any(|v| !v.is_finite() || *v <= 0.0)
        {
            report.push(
                GraphDiagnosticCode::InvalidNodeLayout,
                Some(id),
                None,
                format!("Node {id} needs finite coordinates and positive finite dimensions"),
            );
        }
        if !widget_is_valid(&node.widget) {
            report.push(
                GraphDiagnosticCode::InvalidWidget,
                Some(id),
                None,
                format!("Node {id} has an invalid numeric widget value or range"),
            );
        }
        let Some(component) = registry.get(&node.type_id) else {
            report.push(
                GraphDiagnosticCode::UnknownComponent,
                Some(id),
                None,
                format!("Node {id} uses unknown component `{}`", node.type_id),
            );
            continue;
        };
        let inputs = component.inputs();
        let outputs = component.outputs();
        if node.input_modifiers.len() != inputs.len() || node.input_defaults.len() != inputs.len() {
            report.push(
                GraphDiagnosticCode::InputLayout,
                Some(id),
                None,
                format!(
                    "Node {id} declares {} inputs but stores {} modifiers and {} defaults",
                    inputs.len(),
                    node.input_modifiers.len(),
                    node.input_defaults.len()
                ),
            );
        }
        if node.output_modifiers.len() != outputs.len() {
            report.push(
                GraphDiagnosticCode::OutputLayout,
                Some(id),
                None,
                format!(
                    "Node {id} declares {} outputs but stores {} modifiers",
                    outputs.len(),
                    node.output_modifiers.len()
                ),
            );
        }
        for (index, spec) in inputs.iter().enumerate() {
            let value = node
                .input_defaults
                .get(index)
                .and_then(Option::as_ref)
                .unwrap_or(&spec.default_value);
            if let Err(message) = coerce_port_value(value, &spec.port_type) {
                report.push(
                    GraphDiagnosticCode::InvalidDefault,
                    Some(id),
                    None,
                    format!("Node {id}, input `{}`: {message}", spec.name),
                );
            }
        }
        ports.insert(id, (inputs, outputs));
    }

    let mut connections = FxHashSet::default();
    for (&id, wire) in &graph.wires {
        if wire.id != id {
            report.push(
                GraphDiagnosticCode::WireIdentity,
                Some(wire.to_node),
                Some(id),
                format!(
                    "Wire W{} stores a different identifier (W{})",
                    id.0, wire.id.0
                ),
            );
        }
        if !graph.nodes.contains_key(&wire.from_node) {
            report.push(
                GraphDiagnosticCode::MissingSourceNode,
                Some(wire.to_node),
                Some(id),
                format!(
                    "Wire W{} references missing source {}",
                    id.0, wire.from_node
                ),
            );
        }
        if !graph.nodes.contains_key(&wire.to_node) {
            report.push(
                GraphDiagnosticCode::MissingTargetNode,
                Some(wire.from_node),
                Some(id),
                format!("Wire W{} references missing target {}", id.0, wire.to_node),
            );
        }
        let source = ports.get(&wire.from_node).and_then(|(_, outputs)| {
            let port = outputs.get(wire.from_port);
            if port.is_none() {
                report.push(
                    GraphDiagnosticCode::InvalidSourcePort,
                    Some(wire.from_node),
                    Some(id),
                    format!(
                        "Wire W{} references missing output {} on {}",
                        id.0, wire.from_port, wire.from_node
                    ),
                );
            }
            port
        });
        let target = ports.get(&wire.to_node).and_then(|(inputs, _)| {
            let port = inputs.get(wire.to_port);
            if port.is_none() {
                report.push(
                    GraphDiagnosticCode::InvalidTargetPort,
                    Some(wire.to_node),
                    Some(id),
                    format!(
                        "Wire W{} references missing input {} on {}",
                        id.0, wire.to_port, wire.to_node
                    ),
                );
            }
            port
        });
        if let (Some(source), Some(target)) = (source, target) {
            if !source.port_type.is_compatible_with(&target.port_type) {
                report.push(
                    GraphDiagnosticCode::IncompatiblePorts,
                    Some(wire.to_node),
                    Some(id),
                    format!(
                        "Wire W{} cannot connect {} output `{}` to {} input `{}`",
                        id.0,
                        source.port_type.label(),
                        source.name,
                        target.port_type.label(),
                        target.name
                    ),
                );
            }
        }
        if !connections.insert((wire.from_node, wire.from_port, wire.to_node, wire.to_port)) {
            report.push(
                GraphDiagnosticCode::DuplicateConnection,
                Some(wire.to_node),
                Some(id),
                format!("Wire W{} duplicates an existing connection", id.0),
            );
        }
    }
    if let Err(blocked) = topological_order(graph) {
        for id in blocked {
            report.push(
                GraphDiagnosticCode::CyclicDependency,
                Some(id),
                None,
                format!("Node {id} is in or downstream of a cyclic dependency"),
            );
        }
    }
    report
}

fn widget_is_valid(widget: &ParamWidget) -> bool {
    match widget {
        ParamWidget::Slider {
            value,
            min,
            max,
            step,
            integer,
        } => {
            [*value, *min, *max, *step].iter().all(|v| v.is_finite())
                && min <= max
                && *step >= 0.0
                && value >= min
                && value <= max
                && (!integer || (min.ceil() <= max.floor() && value.fract() == 0.0))
        }
        ParamWidget::GraphMapper { p1, p2, .. } => p1.iter().chain(p2).all(|v| v.is_finite()),
        ParamWidget::MdSlider { x, y } => x.is_finite() && y.is_finite(),
        ParamWidget::ValueList { options, selected } => {
            options.iter().all(|(_, value)| value.is_finite())
                && (options.is_empty() || *selected < options.len())
        }
        _ => true,
    }
}

/// Converts a value into the concrete representation expected by a port.
///
/// Numeric, boolean, vector, and domain conversions follow the corresponding
/// `Value::as_*` operations, rejecting non-finite results and integer overflow.
/// Text uses [`value_as_text`] and never uses truncated UI summaries. Color
/// accepts ARGB colors or integers in `0..=u32::MAX`. Geometry
/// must already have its declared type; custom payloads must match the exact tag.
/// `Any` retains the original type. `Null` represents missing data and is retained.
pub fn coerce_port_value(value: &Value, target: &PortType) -> Result<Value, String> {
    coerce_port_value_owned(value.clone(), target)
}

pub(crate) fn coerce_port_value_owned(value: Value, target: &PortType) -> Result<Value, String> {
    validate_finite_value(&value)?;
    if value.is_null() || matches!(target, PortType::Any) {
        return Ok(value);
    }
    let converted = match target {
        PortType::Any => unreachable!(),
        PortType::Bool => value.as_bool().map(Value::Bool),
        PortType::Int => match &value {
            Value::Float(number) => {
                let rounded = number.round();
                // i64::MAX rounds upward to 2^63 as f64; use an exclusive bound.
                (rounded >= i64::MIN as f64 && rounded < -(i64::MIN as f64))
                    .then_some(Value::Int(rounded as i64))
            }
            _ => value.as_int().map(Value::Int),
        },
        PortType::Float => value.as_float().map(Value::Float),
        PortType::Vec2 => value.as_vec2().map(Value::Vec2),
        PortType::Vec3 => value.as_vec3().map(Value::Vec3),
        PortType::Domain => value.as_domain().map(|(a, b)| Value::Domain(a, b)),
        PortType::Color => match &value {
            Value::Color(_) => return Ok(value),
            Value::Int(argb) => u32::try_from(*argb).ok().map(Value::Color),
            _ => None,
        },
        PortType::String => {
            if matches!(&value, Value::String(_)) {
                return Ok(value);
            }
            Some(Value::String(value_as_text(&value)?.into_owned()))
        }
        PortType::Curve if matches!(&value, Value::Curve(_)) => return Ok(value),
        PortType::Mesh if matches!(&value, Value::Mesh { .. }) => return Ok(value),
        PortType::Custom(tag) => match &value {
            Value::Custom(payload) if &payload.type_tag == tag => return Ok(value),
            _ => None,
        },
        _ => None,
    }
    .ok_or_else(|| format!("Expected a value convertible to {}", target.label()))?;
    validate_finite_value(&converted)?;
    Ok(converted)
}

/// Full-precision text representation shared by host conversion and text nodes.
///
/// Strings and application-provided custom summaries are borrowed unchanged.
/// Numbers, vectors, domains, and colors use a culture-independent representation;
/// no display truncation or rounding is applied. Null, collection geometry, and
/// non-finite numeric values have no scalar text representation.
pub fn value_as_text(value: &Value) -> Result<Cow<'_, str>, String> {
    Ok(match value {
        Value::String(value) => Cow::Borrowed(value),
        Value::Bool(value) => Cow::Borrowed(if *value { "true" } else { "false" }),
        Value::Int(value) => Cow::Owned(value.to_string()),
        Value::Float(value) if value.is_finite() => Cow::Owned(value.to_string()),
        Value::Vec2(value) if value.iter().all(|part| part.is_finite()) => {
            Cow::Owned(format!("{}, {}", value[0], value[1]))
        }
        Value::Vec3(value) if value.iter().all(|part| part.is_finite()) => {
            Cow::Owned(format!("{}, {}, {}", value[0], value[1], value[2]))
        }
        Value::Domain(start, end) if start.is_finite() && end.is_finite() => {
            Cow::Owned(format!("{start}..{end}"))
        }
        Value::Color(value) => Cow::Owned(format!("#{value:08X}")),
        Value::Custom(value) => Cow::Borrowed(&value.summary),
        _ => return Err("Value does not have a finite scalar text representation".into()),
    })
}

fn validate_finite_value(value: &Value) -> Result<(), String> {
    let finite = match value {
        Value::Float(value) => value.is_finite(),
        Value::Vec2(values) => values.iter().all(|value| value.is_finite()),
        Value::Vec3(values) => values.iter().all(|value| value.is_finite()),
        Value::Domain(a, b) => a.is_finite() && b.is_finite(),
        Value::Curve(points) => points.iter().flatten().all(|value| value.is_finite()),
        Value::Mesh { vertices, indices } => {
            if indices
                .iter()
                .flatten()
                .any(|index| *index as usize >= vertices.len())
            {
                return Err("A mesh index references a missing vertex".into());
            }
            vertices.iter().flatten().all(|value| value.is_finite())
        }
        _ => true,
    };
    if finite {
        Ok(())
    } else {
        Err("Numeric values and geometry coordinates must be finite".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Wire;
    use crate::types::WireDisplay;

    #[test]
    fn registered_components_and_complete_examples_have_valid_definitions() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Registered components");
        for (index, component) in registry.all_meta().iter().enumerate() {
            graph
                .add_node(&registry, &component.type_id, index as f64 * 200.0, 0.0)
                .unwrap();
        }
        let report = validate_graph(&graph, &registry);
        assert!(report.is_valid(), "{report}");
        for kind in crate::examples::GraphExampleKind::ALL {
            let example = kind.build(&registry).unwrap();
            let report = validate_graph(&example.graph, &registry);
            assert!(report.is_valid(), "{}: {report}", kind.title());
        }
        #[cfg(feature = "physics")]
        for template in crate::physics_nodes::PhysicsGraphTemplate::ALL {
            let graph = template.build(&registry);
            let report = validate_graph(&graph, &registry);
            assert!(report.is_valid(), "{}: {report}", graph.name);
        }
    }

    #[test]
    fn structural_diagnostics_are_deterministic_and_locate_invalid_ports_and_cycles() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Broken definition");
        let a = graph.add_node(&registry, "math.add", 0.0, 0.0).unwrap();
        let b = graph.add_node(&registry, "math.mul", 200.0, 0.0).unwrap();
        graph.connect(a, 0, b, 0, false).unwrap();
        graph.nodes.get_mut(&a).unwrap().input_defaults.pop();
        for (id, from, output, to, input) in [
            (70, b, 0, a, 0),
            (71, a, 100, b, 100),
            (72, NodeId(99), 0, b, 1),
        ] {
            graph.wires.insert(
                WireId(id),
                Wire {
                    id: WireId(id),
                    from_node: from,
                    from_port: output,
                    to_node: to,
                    to_port: input,
                    display: WireDisplay::Default,
                },
            );
        }
        let report = validate_graph(&graph, &registry);
        assert_eq!(report, validate_graph(&graph, &registry));
        assert!(!report.is_valid());
        for code in [
            GraphDiagnosticCode::InputLayout,
            GraphDiagnosticCode::InvalidSourcePort,
            GraphDiagnosticCode::InvalidTargetPort,
            GraphDiagnosticCode::MissingSourceNode,
            GraphDiagnosticCode::CyclicDependency,
        ] {
            assert!(report.diagnostics.iter().any(|d| d.code == code));
        }
        assert!(report.diagnostics.iter().any(|d| {
            d.code == GraphDiagnosticCode::InvalidTargetPort
                && d.node == Some(b)
                && d.wire == Some(WireId(71))
        }));
    }

    #[test]
    fn disconnected_nodes_are_valid_but_unknown_components_and_wrong_wire_types_are_not() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Types");
        let text = graph.add_node(&registry, "params.panel", 0.0, 0.0).unwrap();
        let add = graph.add_node(&registry, "math.add", 200.0, 0.0).unwrap();
        assert!(validate_graph(&graph, &registry).is_valid());
        // Panel intentionally declares Any; use an actual known typed source.
        let color = graph
            .add_node(&registry, "params.color", 0.0, 100.0)
            .unwrap();
        graph.connect(color, 0, add, 0, false).unwrap();
        graph.nodes.get_mut(&text).unwrap().type_id = "application.missing".into();
        let report = validate_graph(&graph, &registry);
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == GraphDiagnosticCode::UnknownComponent));
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == GraphDiagnosticCode::IncompatiblePorts));
    }

    #[test]
    fn conversion_preserves_precision_and_rejects_nonfinite_overflow_and_wrong_custom_tags() {
        let number = 1.234_567_890_123_456_7;
        let text = coerce_port_value(&Value::Float(number), &PortType::String).unwrap();
        assert!(matches!(text, Value::String(text) if text.parse::<f64>().unwrap() == number));
        for value in [
            Value::Vec2([1.25, -2.5]),
            Value::Vec3([1.25, -2.5, 10.0]),
            Value::Domain(-3.0, 7.0),
            Value::Color(0xFF80_40C0),
            Value::custom("Document", "untruncated".repeat(100), 0u8),
        ] {
            assert!(matches!(
                coerce_port_value(&value, &PortType::String).unwrap(),
                Value::String(text) if text == value_as_text(&value).unwrap()
            ));
        }
        for value in [Value::Float(f64::NAN), Value::String("inf".into())] {
            assert!(coerce_port_value(&value, &PortType::Float).is_err());
        }
        assert!(coerce_port_value(&Value::Float(2_f64.powi(63)), &PortType::Int).is_err());
        assert!(coerce_port_value(&Value::Int(-1), &PortType::Color).is_err());
        assert!(coerce_port_value(
            &Value::custom("Document", "document", 1u64),
            &PortType::Custom("Image".into())
        )
        .is_err());
        assert!(coerce_port_value(
            &Value::Mesh {
                vertices: vec![[0.0, 0.0]],
                indices: vec![[0, 1, 2]]
            },
            &PortType::Any
        )
        .is_err());
    }
}
