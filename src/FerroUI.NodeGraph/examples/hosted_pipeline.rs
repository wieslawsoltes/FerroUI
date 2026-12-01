//! A headless measurement pipeline with typed, named application bindings.
//!
//! Run with:
//! `cargo run -p ferroui-nodegraph --no-default-features --example hosted_pipeline`

use ferroui_nodegraph::{DataPath, DataTree, GraphRuntime, NodeGraph, NodeRegistry, Value};
use std::error::Error;
use std::sync::Arc;

fn number_at(tree: &DataTree, path: &DataPath) -> f64 {
    tree.branches()
        .get(path)
        .and_then(|values| values.first())
        .and_then(Value::as_float)
        .expect("the pipeline produces one number for each measurement branch")
}

fn measurements() -> DataTree {
    let mut tree = DataTree::new();
    // Branch addresses identify two sensors; the graph keeps that association.
    tree.insert_branch(
        DataPath::from_slice(&[0, 11]),
        vec![Value::Int(20), Value::Int(22), Value::Int(24)],
    );
    tree.insert_branch(
        DataPath::from_slice(&[0, 25]),
        vec![Value::Int(10), Value::Int(14)],
    );
    tree
}

fn main() -> Result<(), Box<dyn Error>> {
    let registry = Arc::new(NodeRegistry::with_standard_library());
    let mut graph = NodeGraph::new("Sensor summaries and unit conversion");
    let statistics = graph
        .add_node(&registry, "analysis.statistics", 0.0, 0.0)
        .expect("the standard registry contains Statistics");
    let multiply = graph
        .add_node(&registry, "math.mul", 240.0, 0.0)
        .expect("the standard registry contains Multiplication");
    let offset = graph
        .add_node(&registry, "math.add", 440.0, 0.0)
        .expect("the standard registry contains Addition");
    graph.set_input_default(multiply, 1, Value::Float(1.8));
    graph.set_input_default(offset, 1, Value::Float(32.0));
    graph.connect(statistics, 2, multiply, 0, false)?;
    graph.connect(multiply, 0, offset, 0, false)?;

    let mut runtime = GraphRuntime::new(graph, registry)?;
    runtime.bind_input("measurements", statistics, 0)?;
    runtime.bind_input("scale", multiply, 1)?;
    runtime.bind_output("count", statistics, 0)?;
    runtime.bind_output("mean_celsius", statistics, 2)?;
    runtime.bind_output("mean_fahrenheit", offset, 0)?;

    assert_eq!(
        runtime.set_inputs([
            ("measurements", measurements()),
            ("scale", DataTree::single(Value::Float(1.8))),
        ])?,
        2
    );
    let solution = runtime.evaluate(0.0)?;
    assert_eq!(solution.errors, 0);
    assert_eq!(solution.evaluated_nodes, 3);
    for (path, count, celsius, fahrenheit) in [
        (DataPath::from_slice(&[0, 11]), 3.0, 22.0, 71.6),
        (DataPath::from_slice(&[0, 25]), 2.0, 12.0, 53.6),
    ] {
        assert_eq!(number_at(runtime.output("count")?, &path), count);
        assert_eq!(number_at(runtime.output("mean_celsius")?, &path), celsius);
        let converted = number_at(runtime.output("mean_fahrenheit")?, &path);
        assert!((converted - fahrenheit).abs() < 1e-12);
        println!("Sensor {path}: {count:.0} samples, mean {celsius:.1} °C / {converted:.1} °F");
    }

    // Integer measurements normalize to the declared Float input once. An equal
    // normalized batch does not invalidate the graph or run any components again.
    assert_eq!(
        runtime.set_inputs([
            ("measurements", measurements()),
            ("scale", DataTree::single(Value::Float(1.8))),
        ])?,
        0
    );
    assert_eq!(runtime.evaluate(0.0)?.evaluated_nodes, 0);

    // A later invalid item rejects the entire batch, including its earlier valid
    // measurement update. The previous outputs remain current and readable.
    let rejected = runtime.set_inputs([
        ("measurements", DataTree::single(Value::Float(100.0))),
        (
            "scale",
            DataTree::single(Value::String("not a number".into())),
        ),
    ]);
    let error = rejected.expect_err("a nonnumeric scale must reject the complete batch");
    println!("Rejected batch atomically: {error}");
    assert_eq!(runtime.evaluate(0.0)?.evaluated_nodes, 0);
    assert_eq!(
        number_at(
            runtime.output("mean_celsius")?,
            &DataPath::from_slice(&[0, 11])
        ),
        22.0
    );

    // Clearing an override restores the graph's document default. Definitions can
    // be saved independently; transient sensor data never becomes a saved default.
    runtime.set_input("scale", DataTree::single(Value::Float(2.0)))?;
    assert_eq!(runtime.evaluate(0.0)?.evaluated_nodes, 2);
    runtime.clear_input("scale")?;
    assert_eq!(runtime.evaluate(0.0)?.evaluated_nodes, 2);
    let final_value = number_at(
        runtime.output("mean_fahrenheit")?,
        &DataPath::from_slice(&[0, 11]),
    );
    assert!((final_value - 71.6).abs() < 1e-12);
    println!("Verified incremental updates, atomic input validation, and document fallback.");
    Ok(())
}
