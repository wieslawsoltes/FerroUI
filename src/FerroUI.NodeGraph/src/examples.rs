//! Complete, reusable definitions for text processing, analysis, geometry, and decision rules.
//!
//! The catalog depends only on the standard graph engine. Applications can build the same
//! definitions for a visual editor, a headless runtime, or their own output presentation.

use crate::graph::NodeGraph;
use crate::node::NodeRegistry;
use crate::types::NodeId;
use crate::Value;

/// Presentation hint for an example's named output; it has no effect on evaluation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GraphPreviewKind {
    #[default]
    Values,
    /// Numeric items use their item index as x; vector items provide both coordinates.
    Line,
    /// Draw each point branch as a closed curve with equal x/y scale.
    ClosedCurve,
}

/// A useful output to inspect after evaluating an example definition.
#[derive(Clone, Debug)]
pub struct GraphExampleOutput {
    pub name: &'static str,
    pub node: NodeId,
    pub port: usize,
    pub preview: GraphPreviewKind,
}

/// An ordinary editable graph and a small set of named result ports.
#[derive(Clone, Debug)]
pub struct GraphExample {
    pub kind: GraphExampleKind,
    pub graph: NodeGraph,
    pub outputs: Vec<GraphExampleOutput>,
}

/// Domain-independent examples built entirely from registered standard components.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GraphExampleKind {
    DataAnalysis,
    TextLabels,
    GeometryPattern,
    SignalStudy,
    DecisionRules,
}

impl GraphExampleKind {
    pub const ALL: [Self; 5] = [
        Self::DataAnalysis,
        Self::TextLabels,
        Self::GeometryPattern,
        Self::SignalStudy,
        Self::DecisionRules,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::DataAnalysis => "analysis",
            Self::TextLabels => "text",
            Self::GeometryPattern => "geometry",
            Self::SignalStudy => "signal",
            Self::DecisionRules => "rules",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|example| example.key() == key)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::DataAnalysis => "Measurement analysis",
            Self::TextLabels => "Text & label processing",
            Self::GeometryPattern => "Radial pattern",
            Self::SignalStudy => "Signal sampling",
            Self::DecisionRules => "Threshold classification",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::DataAnalysis => "Parse a measurement series, inspect statistics, smooth noise, and normalize the data.",
            Self::TextLabels => "Split incoming labels, remove whitespace, replace a prefix, and compose a clean report.",
            Self::GeometryPattern => "Sample a radial expression and turn its values into a closed parametric pattern.",
            Self::SignalStudy => "Sample an editable expression, compare smoothing, and inspect signal statistics.",
            Self::DecisionRules => "Classify measurements with an editable threshold and route the resulting streams.",
        }
    }

    pub fn instructions(self) -> &'static str {
        match self {
            Self::DataAnalysis => "Edit the Measurements panel or Window parameter. Results expose the source, moving average, normalized values, and statistics.",
            Self::TextLabels => "Edit Source labels. Select Replace and press F2 to edit its Input defaults, then inspect the composed text and individual labels.",
            Self::GeometryPattern => "Change Amplitude, Lobes, or Rotation. Show results to inspect the closed curve; every point comes from the evaluated graph.",
            Self::SignalStudy => "Edit the formula or Frequency, Amplitude, and Window parameters. Compare Signal and Smoothed signal in results.",
            Self::DecisionRules => "Change Review threshold or the measurement list. Values at or above the threshold are routed to Review; all others Pass.",
        }
    }

    /// Builds a fresh definition without undo history. Missing registry components are explicit errors.
    pub fn build(self, registry: &NodeRegistry) -> Result<GraphExample, String> {
        let mut builder = ExampleBuilder::new(self, registry);
        match self {
            Self::DataAnalysis => build_analysis(&mut builder)?,
            Self::TextLabels => build_text(&mut builder)?,
            Self::GeometryPattern => build_geometry(&mut builder)?,
            Self::SignalStudy => build_signal(&mut builder)?,
            Self::DecisionRules => build_rules(&mut builder)?,
        }
        Ok(GraphExample {
            kind: self,
            graph: builder.graph.clone_definition(),
            outputs: builder.outputs,
        })
    }
}

struct ExampleBuilder<'a> {
    registry: &'a NodeRegistry,
    graph: NodeGraph,
    outputs: Vec<GraphExampleOutput>,
}

impl<'a> ExampleBuilder<'a> {
    fn new(kind: GraphExampleKind, registry: &'a NodeRegistry) -> Self {
        Self {
            registry,
            graph: NodeGraph::new(kind.title()),
            outputs: Vec::new(),
        }
    }

    fn node(&mut self, component: &str, x: f64, y: f64) -> Result<NodeId, String> {
        self.graph
            .add_node(self.registry, component, x, y)
            .ok_or_else(|| format!("Example requires registered component `{component}`"))
    }

    fn wire(
        &mut self,
        source: NodeId,
        port: usize,
        target: NodeId,
        input: usize,
    ) -> Result<(), String> {
        self.graph
            .connect(source, port, target, input, false)
            .map(|_| ())
            .map_err(str::to_owned)
    }

    fn slider(
        &mut self,
        title: &str,
        x: f64,
        y: f64,
        value: f64,
        min: f64,
        max: f64,
        integer: bool,
    ) -> Result<NodeId, String> {
        let node = self.node(
            if integer {
                "params.int_slider"
            } else {
                "params.slider"
            },
            x,
            y,
        )?;
        self.graph.configure_slider(
            node,
            title,
            value,
            min,
            max,
            if integer { 1.0 } else { 0.05 },
            integer,
        );
        Ok(node)
    }

    fn source(&mut self, title: &str, text: &str, x: f64, y: f64) -> Result<NodeId, String> {
        let node = self.node("params.panel", x, y)?;
        self.graph.configure_text(node, title, text);
        self.graph.nodes.get_mut(&node).unwrap().size = [236.0, 200.0];
        Ok(node)
    }

    fn output(&mut self, name: &'static str, node: NodeId, port: usize, preview: GraphPreviewKind) {
        self.outputs.push(GraphExampleOutput {
            name,
            node,
            port,
            preview,
        });
    }

    fn group(&mut self, title: &str, color: u32, nodes: &[NodeId]) {
        self.graph.create_group(title, color, nodes.to_vec());
    }
}

fn build_analysis(b: &mut ExampleBuilder<'_>) -> Result<(), String> {
    let source = b.source(
        "Measurements",
        "18.2\n18.7\n19.1\n20.4\n20.1\n21.6\n20.9\n22.2\n21.8\n23.1\n22.6\n24.0",
        20.0,
        80.0,
    )?;
    let lines = b.node("text.lines", 320.0, 80.0)?;
    let trim = b.node("text.trim", 320.0, 220.0)?;
    let numbers = b.node("text.to_number", 560.0, 100.0)?;
    let window = b.slider("Window", 500.0, 300.0, 3.0, 1.0, 12.0, true)?;
    let statistics = b.node("analysis.statistics", 820.0, 60.0)?;
    let average = b.node("analysis.moving_average", 820.0, 300.0)?;
    let normalized = b.node("analysis.normalize", 820.0, 440.0)?;
    for (a, ap, z, zp) in [
        (source, 0, lines, 0),
        (lines, 0, trim, 0),
        (trim, 0, numbers, 0),
        (numbers, 0, statistics, 0),
        (numbers, 0, average, 0),
        (window, 0, average, 1),
        (numbers, 0, normalized, 0),
    ] {
        b.wire(a, ap, z, zp)?;
    }
    b.group("Parse measurements", 0x1838_bdf8, &[source, lines, trim]);
    b.group(
        "Analyze each branch",
        0x1810_b981,
        &[numbers, statistics, average, normalized, window],
    );
    b.output("Measurements", numbers, 0, GraphPreviewKind::Line);
    b.output("Moving average", average, 0, GraphPreviewKind::Line);
    b.output("Normalized values", normalized, 0, GraphPreviewKind::Line);
    for (name, port) in [
        ("Count", 0),
        ("Sum", 1),
        ("Mean", 2),
        ("Minimum", 3),
        ("Maximum", 4),
        ("Population deviation", 5),
    ] {
        b.output(name, statistics, port, GraphPreviewKind::Values);
    }
    Ok(())
}

fn build_text(b: &mut ExampleBuilder<'_>) -> Result<(), String> {
    let source = b.source(
        "Source labels",
        "  project-alpha ;  project-beta ;project-gamma ; project-delta  ",
        20.0,
        100.0,
    )?;
    let split = b.node("text.split", 320.0, 100.0)?;
    b.graph
        .set_input_default(split, 1, Value::String(";".into()));
    let trim = b.node("text.trim", 560.0, 80.0)?;
    let replace = b.node("text.replace", 560.0, 240.0)?;
    b.graph
        .set_input_default(replace, 1, Value::String("project-".into()));
    b.graph
        .set_input_default(replace, 2, Value::String("Module ".into()));
    let join = b.node("text.join", 820.0, 100.0)?;
    b.graph
        .set_input_default(join, 1, Value::String("\n".into()));
    let length = b.node("text.length", 820.0, 280.0)?;
    for (a, z) in [
        (source, split),
        (split, trim),
        (trim, replace),
        (replace, join),
        (replace, length),
    ] {
        b.wire(a, 0, z, 0)?;
    }
    b.group("Incoming labels", 0x1838_bdf8, &[source, split]);
    b.group(
        "Clean and compose",
        0x1810_b981,
        &[trim, replace, join, length],
    );
    b.output("Composed report", join, 0, GraphPreviewKind::Values);
    b.output("Clean labels", replace, 0, GraphPreviewKind::Values);
    b.output("Label lengths", length, 0, GraphPreviewKind::Line);
    Ok(())
}

fn build_geometry(b: &mut ExampleBuilder<'_>) -> Result<(), String> {
    let samples = b.slider("Samples", 20.0, 40.0, 96.0, 24.0, 256.0, true)?;
    let amplitude = b.slider("Amplitude", 20.0, 180.0, 1.4, 0.0, 3.5, false)?;
    let lobes = b.slider("Lobes", 20.0, 320.0, 5.0, 2.0, 12.0, true)?;
    let rotation = b.slider("Rotation", 20.0, 460.0, 0.0, -180.0, 180.0, false)?;
    let angles = b.node("sets.series", 340.0, 60.0)?;
    let angle_step = b.node("math.div", 340.0, 240.0)?;
    b.graph
        .set_input_default(angle_step, 0, Value::Float(std::f64::consts::TAU));
    let radius = b.node("math.expression", 620.0, 120.0)?;
    b.graph
        .configure_text(radius, "Radial profile", "4 + y * sin(x * z)");
    let radians = b.node("math.radians", 340.0, 460.0)?;
    let points = b.node("geom.circle_points", 940.0, 180.0)?;
    b.graph
        .set_input_default(points, 0, Value::Vec2([0.0, 0.0]));
    for (a, ap, z, zp) in [
        (samples, 0, angles, 2),
        (samples, 0, angle_step, 1),
        (angle_step, 0, angles, 1),
        (angles, 0, radius, 0),
        (amplitude, 0, radius, 1),
        (lobes, 0, radius, 2),
        (radius, 0, points, 1),
        (rotation, 0, radians, 0),
        (radians, 0, points, 3),
    ] {
        b.wire(a, ap, z, zp)?;
    }
    b.group(
        "Pattern controls",
        0x1838_bdf8,
        &[samples, amplitude, lobes, rotation],
    );
    b.group(
        "Sample the radial profile",
        0x1810_b981,
        &[angles, angle_step, radius, radians],
    );
    b.output("Closed pattern", points, 0, GraphPreviewKind::ClosedCurve);
    b.output("Radii", radius, 0, GraphPreviewKind::Line);
    b.output("Tangent vectors", points, 1, GraphPreviewKind::Values);
    Ok(())
}

fn build_signal(b: &mut ExampleBuilder<'_>) -> Result<(), String> {
    let samples = b.slider("Intervals", 20.0, 40.0, 128.0, 16.0, 512.0, true)?;
    let frequency = b.slider("Frequency", 20.0, 180.0, 2.0, 0.25, 8.0, false)?;
    let amplitude = b.slider("Amplitude", 20.0, 320.0, 1.0, 0.0, 3.0, false)?;
    let window = b.slider("Window", 20.0, 460.0, 7.0, 1.0, 32.0, true)?;
    let domain = b.node("sets.range", 340.0, 40.0)?;
    b.graph
        .set_input_default(domain, 0, Value::Domain(0.0, std::f64::consts::TAU));
    let signal = b.node("math.expression", 600.0, 100.0)?;
    b.graph.configure_text(
        signal,
        "Signal formula",
        "sin(x * y) * z + 0.25 * cos(x * 9)",
    );
    let smooth = b.node("analysis.moving_average", 600.0, 320.0)?;
    let raw_points = b.node("vector.point2d", 940.0, 80.0)?;
    let smooth_points = b.node("vector.point2d", 940.0, 280.0)?;
    let statistics = b.node("analysis.statistics", 940.0, 460.0)?;
    for (a, ap, z, zp) in [
        (samples, 0, domain, 1),
        (domain, 0, signal, 0),
        (frequency, 0, signal, 1),
        (amplitude, 0, signal, 2),
        (signal, 0, smooth, 0),
        (window, 0, smooth, 1),
        (domain, 0, raw_points, 0),
        (signal, 0, raw_points, 1),
        (domain, 0, smooth_points, 0),
        (smooth, 0, smooth_points, 1),
        (signal, 0, statistics, 0),
    ] {
        b.wire(a, ap, z, zp)?;
    }
    b.group(
        "Signal controls",
        0x1838_bdf8,
        &[samples, frequency, amplitude, window],
    );
    b.group(
        "Evaluate and smooth",
        0x1810_b981,
        &[domain, signal, smooth],
    );
    b.output("Signal", raw_points, 0, GraphPreviewKind::Line);
    b.output("Smoothed signal", smooth_points, 0, GraphPreviewKind::Line);
    b.output("Mean", statistics, 2, GraphPreviewKind::Values);
    b.output(
        "Population deviation",
        statistics,
        5,
        GraphPreviewKind::Values,
    );
    Ok(())
}

fn build_rules(b: &mut ExampleBuilder<'_>) -> Result<(), String> {
    let source = b.source("Measurements", "42\n68\n75\n51\n64\n39\n82\n60", 20.0, 80.0)?;
    let lines = b.node("text.lines", 320.0, 80.0)?;
    let numbers = b.node("text.to_number", 560.0, 80.0)?;
    let threshold = b.slider("Review threshold", 500.0, 300.0, 65.0, 0.0, 100.0, false)?;
    let compare = b.node("logic.larger", 820.0, 80.0)?;
    let labels = b.node("logic.switch", 1080.0, 80.0)?;
    b.graph
        .set_input_default(labels, 1, Value::String("Review".into()));
    b.graph
        .set_input_default(labels, 2, Value::String("Pass".into()));
    let dispatch = b.node("sets.dispatch", 1080.0, 300.0)?;
    for (a, ap, z, zp) in [
        (source, 0, lines, 0),
        (lines, 0, numbers, 0),
        (numbers, 0, compare, 0),
        (threshold, 0, compare, 1),
        (compare, 1, labels, 0),
        (numbers, 0, dispatch, 0),
        (compare, 1, dispatch, 1),
    ] {
        b.wire(a, ap, z, zp)?;
    }
    b.group(
        "Measurements and rule",
        0x1838_bdf8,
        &[source, lines, numbers, threshold],
    );
    b.group(
        "Classify and route",
        0x1810_b981,
        &[compare, labels, dispatch],
    );
    b.output("Classification", labels, 0, GraphPreviewKind::Values);
    b.output("Review measurements", dispatch, 0, GraphPreviewKind::Line);
    b.output("Passed measurements", dispatch, 1, GraphPreviewKind::Line);
    b.output(
        "At or above threshold",
        compare,
        1,
        GraphPreviewKind::Values,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{evaluate_graph, graph_from_json, try_graph_to_json, NodeState};

    #[test]
    fn all_general_examples_evaluate_and_survive_document_roundtrip() {
        let registry = NodeRegistry::with_standard_library();
        for kind in GraphExampleKind::ALL {
            let mut example = kind.build(&registry).unwrap();
            assert!(!example.graph.can_undo());
            let report = evaluate_graph(&mut example.graph, &registry, 0.0);
            assert_eq!(
                report.errors,
                0,
                "{}: {:?}",
                kind.key(),
                example
                    .graph
                    .nodes
                    .values()
                    .filter(|n| matches!(n.state, NodeState::Error(_)))
                    .collect::<Vec<_>>()
            );
            assert_eq!(report.warnings, 0, "{}", kind.key());
            let original: Vec<_> = example
                .outputs
                .iter()
                .map(|output| {
                    let tree = example.graph.nodes[&output.node]
                        .output_tree(output.port)
                        .unwrap();
                    assert!(!tree.is_empty(), "{} / {}", kind.key(), output.name);
                    (
                        tree.branch_count(),
                        tree.item_count(),
                        tree.format_panel(80),
                    )
                })
                .collect();
            let json = try_graph_to_json(&example.graph).unwrap();
            let mut restored = graph_from_json(&json, &registry).unwrap();
            assert_eq!(evaluate_graph(&mut restored, &registry, 0.0).errors, 0);
            for (output, expected) in example.outputs.iter().zip(original) {
                let tree = restored.nodes[&output.node]
                    .output_tree(output.port)
                    .unwrap();
                assert_eq!(
                    (
                        tree.branch_count(),
                        tree.item_count(),
                        tree.format_panel(80)
                    ),
                    expected
                );
            }
        }
    }

    #[test]
    fn general_examples_produce_useful_expected_results() {
        let registry = NodeRegistry::with_standard_library();
        let mut analysis = GraphExampleKind::DataAnalysis.build(&registry).unwrap();
        evaluate_graph(&mut analysis.graph, &registry, 0.0);
        let get = |example: &GraphExample, name: &str| {
            let output = example
                .outputs
                .iter()
                .find(|output| output.name == name)
                .unwrap();
            example.graph.nodes[&output.node]
                .output_tree(output.port)
                .unwrap()
                .clone()
        };
        assert_eq!(get(&analysis, "Measurements").item_count(), 12);
        assert_eq!(
            get(&analysis, "Count").first_item().and_then(Value::as_int),
            Some(12)
        );
        let mean = get(&analysis, "Mean")
            .first_item()
            .and_then(Value::as_float)
            .unwrap();
        assert!((mean - 252.7 / 12.0).abs() < 1e-10);

        let mut text = GraphExampleKind::TextLabels.build(&registry).unwrap();
        evaluate_graph(&mut text.graph, &registry, 0.0);
        assert!(
            matches!(get(&text, "Composed report").first_item(), Some(Value::String(value)) if value == "Module alpha\nModule beta\nModule gamma\nModule delta")
        );

        let mut geometry = GraphExampleKind::GeometryPattern.build(&registry).unwrap();
        evaluate_graph(&mut geometry.graph, &registry, 0.0);
        let pattern = get(&geometry, "Closed pattern").all_items();
        assert_eq!(pattern.len(), 96);
        for (index, point) in pattern.iter().enumerate() {
            let [x, y] = point.as_vec2().unwrap();
            let angle = std::f64::consts::TAU * index as f64 / pattern.len() as f64;
            let radius = 4.0 + 1.4 * (5.0 * angle).sin();
            assert!((x - angle.cos() * radius).abs() < 1e-10);
            assert!((y - angle.sin() * radius).abs() < 1e-10);
        }
        let rotation = geometry
            .graph
            .nodes
            .values()
            .find(|node| node.custom_title.as_deref() == Some("Rotation"))
            .unwrap()
            .id;
        geometry
            .graph
            .configure_slider(rotation, "Rotation", 90.0, -180.0, 180.0, 0.05, false);
        evaluate_graph(&mut geometry.graph, &registry, 0.0);
        for (original, rotated) in pattern
            .iter()
            .zip(get(&geometry, "Closed pattern").all_items())
        {
            let [x, y] = original.as_vec2().unwrap();
            let [rx, ry] = rotated.as_vec2().unwrap();
            assert!((rx + y).abs() < 1e-10 && (ry - x).abs() < 1e-10);
        }

        let mut signal = GraphExampleKind::SignalStudy.build(&registry).unwrap();
        evaluate_graph(&mut signal.graph, &registry, 0.0);
        assert_eq!(get(&signal, "Signal").item_count(), 129);
        assert_eq!(get(&signal, "Smoothed signal").item_count(), 129);

        let mut rules = GraphExampleKind::DecisionRules.build(&registry).unwrap();
        evaluate_graph(&mut rules.graph, &registry, 0.0);
        assert_eq!(get(&rules, "Review measurements").item_count(), 3);
        assert_eq!(get(&rules, "Passed measurements").item_count(), 5);
    }

    #[test]
    fn incomplete_registry_is_a_recoverable_example_error() {
        assert!(GraphExampleKind::DataAnalysis
            .build(&NodeRegistry::new())
            .unwrap_err()
            .contains("params.panel"));
    }
}
