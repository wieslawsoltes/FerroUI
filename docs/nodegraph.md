# FerroUI NodeGraph (`ferroui-nodegraph`)

`ferroui-nodegraph` is a standalone parametric graph and data-tree evaluation engine with an optional
FerroUI visual editor and physics component library. Its Grasshopper-style editing model combines
typed ports, branched data, lacing, reusable clusters, and native inline controls. Applications can
register their own components, consume evaluated outputs through the editor's callback, or use
`GraphRuntime` for named input/output bindings and synchronous execution without a UI.

## Native editor controls

The visual editor uses the application's default control themes. Motion Studio supplies the built-in
WinUI 3 theme; no local Button, ToggleButton, Slider, NumberBox, TextBox, ComboBox, ListBox, menu, or
command-bar styles replace it. Native controls retain their default fonts, padding, borders, focus
indicators, pressed states, selection appearance, and accessibility behavior.
The library exports the native controls it constructs as theme roots, so applications using
trimmed themes retain their templates automatically. Toolbar icons are stock PathIcon controls
with vector content and do not require Windows-only symbol fonts.

Graph-specific geometry—capsules, sockets, groups, wires, selection rectangles, grid, minimap, and
mapper plots—resolves semantic theme resources. Selection follows the application accent; errors
and warnings use the theme's critical/caution colors. Color parameters and user-authored group
colors remain document data.

The default `node_graph_editor` retains native **Definition / Edit / View / Solution** menus, an
icon command bar with automatic overflow, and a component strip. The component strip collapses into
a **Components** menu when a split pane becomes narrow. Applications can replace this top command
area through `node_graph_editor_with_chrome`; the canvas, context menus, search, dialogs, and
optional selection inspector keep their shared behavior and command model.
New definitions hide per-component timings until **View → Component timings** is enabled in the
default editor, or **View → Display → Profiler** in Motion Studio.

### Motion Studio ribbon

Motion Studio's graph workspaces use the native [FerroRibbon](../components/FerroRibbon/README.md)
control from the repository. Its built-in resource dictionary is merged after the application's
WinUI theme, with no local control styles, templates, or brush overrides. The integration lives in
the [sample ribbon adapter](../samples/PhysicsSandbox/graph_ribbon.rs); the published NodeGraph
package remains independent of FerroRibbon.

| Tab | Commands |
| --- | --- |
| **Home** | Undo/redo, clipboard, find/select all, definition export/insertion, live solve, recompute, and diagnostics |
| **Components** | Component search and registry-driven category menus |
| **View** | Fit/actual size, automatic layout, snapping, data wires, profiler, and properties visibility |
| **Selection** | Properties, enable/preview, group/ungroup, alignment/distribution menus, and delete |

The contextual **Selection** tab appears for selected components or connections and preserves the
current tab. Commands use the same availability and checked state as the editor; alignment requires
at least two selected components, and distribution requires three. The Quick Access Toolbar starts
with **Undo**, **Redo**, **Recompute**, and **Find**. Its linked controls share the original command
state, including changes made through context menus or keyboard shortcuts.

**Alt+Q** focuses native ribbon search, which indexes graph commands and component names, categories,
nicknames, type identifiers, and descriptions. Component results insert at the editor's current
canvas insertion point. **Alt** or **F10** displays KeyTips; **Ctrl+F1** collapses or expands the
ribbon. Display options remain available through the ribbon's native controls. The initial layout
uses **Simplified** mode with **Compact** density, adaptive group/tab overflow, and a search field
that narrows with the editor pane.

The ribbon is created once per editor instance. Selection, evaluation, and resize updates change
its command state and layout while retaining control identity, keyboard focus, and Quick Access
customizations for that instance. Ribbon search and flyouts close when the editor is disposed.
Graph accelerators remain routed by NodeGraph, preserving native TextBox undo and clipboard
behavior alongside ribbon KeyTips and search.

### Application-provided command chrome

With the `ferroui` feature enabled, `node_graph_editor_with_chrome` accepts the same graph, registry,
and evaluation callback as `node_graph_editor`, followed by an
`Rc<dyn Fn(GraphEditorContext) -> Element>` factory. For example, this complete factory mounts a
small toolbar made from default controls:

```rust
use ferroui_nodegraph::{
    node_graph_editor_with_chrome, GraphEditorCommand, GraphEditorContext, NodeGraph, NodeRegistry,
};
use ferroui_view::prelude::*;
use std::{cell::RefCell, rc::Rc};

pub fn editor_with_toolbar(
    graph: Rc<RefCell<NodeGraph>>,
    registry: Rc<NodeRegistry>,
    on_evaluated: Rc<dyn Fn(&NodeGraph)>,
) -> Element {
    node_graph_editor_with_chrome(
        graph,
        registry,
        on_evaluated,
        Rc::new(|editor: GraphEditorContext| {
            let undo_state = editor.clone();
            let undo_action = editor.clone();
            let add_action = editor.clone();
            let properties_action = editor.clone();
            wrap_panel()
                .margin(8.0)
                .item_spacing(8.0)
                .line_spacing(8.0)
                .child(
                    button()
                        .content("Undo")
                        .is_enabled(move || undo_state.can_execute(GraphEditorCommand::Undo))
                        .on_click(move |_| {
                            undo_action.execute(GraphEditorCommand::Undo);
                        }),
                )
                .child(button().content("Add component…").on_click(move |_| {
                    add_action.open_component_search();
                }))
                .child(button().content("Properties").on_click(move |_| {
                    properties_action.toggle_properties();
                }))
                .into_element()
        }),
    )
}
```

Call this helper from a normal FerroUI view factory with an active reactive owner. The chrome
factory runs once with dependency tracking suspended. Read context state inside view bindings or
`effect` to update existing controls reactively. Direct reads during initial construction do not
subscribe an enclosing document view to later graph changes.

`GraphEditorCommand` exposes the editor's history, clipboard, selection, layout, viewport, solution,
and dialog actions, including `Align(AlignMode)`. `execute(command)` uses the same command and undo
path as default menus, context menus, and canvas shortcuts. It checks availability before acting
and restores canvas focus after canvas commands; search and dialogs keep their own focus. Its
`bool` result reports whether the action was accepted. Clipboard and dialog results are reported
through the editor UI when those operations finish.
Actions batch reactive updates so a document replacement observes the completed operation. A host
evaluation callback can also dispose the editor synchronously: a committed edit still returns
`true`, and its continuation skips updates to the retired UI. If capture cancellation disposes the
editor before the requested action starts, the action returns `false`.

| Context API | Host use |
| --- | --- |
| `can_execute(command)`, `is_checked(command)` | Reactive enabled state and optional toggle state |
| `selection_count()`, `selection_has_nodes()`, `selected_wire_count()` | Contextual command and tab availability |
| `selection_title()`, `selection_summary()` | Selection labels and descriptions |
| `node_count()`, `wire_count()`, `status_text()` | Document and operation status |
| `registry()` | Immutable `Rc<NodeRegistry>` for component metadata, categories, and descriptions |
| `add_component(type_id)`, `open_component_search()` | Shared insertion and component search |
| `show_properties()`, `toggle_properties()`, `properties_open()` | The shared selection inspector and its reactive visibility |
| `available_size()` | Reactive editor width/height in device-independent units; zero before layout |
| `focus_canvas()`, `is_alive()` | Focus restoration and lifetime checks for host callbacks |

`add_component` uses the last valid canvas pointer position, or the viewport center before a
pointer position is recorded. It cancels transient gestures before recording history. An active
wire connects through the first compatible port in the same undo transaction. An unknown component
identifier leaves the document and history intact. `open_component_search` opens the same search
as **F4**. **F2** and host properties commands operate the same inspector.

Each context has an immutable editor/document identity. Clones retain that identity and expose no
mutable canvas internals. After the reactive owner is disposed, actions return `false` and reactive
accessors return neutral values; the immutable registry remains available. A retained callback
cannot target a subsequently opened document. Use `on_cleanup` for host-owned popups and other
resources, and check `is_alive()` before unrelated deferred host work.

### Search and navigation

Double-click blank canvas or press **F4** to search the component registry. Name, nickname, category,
type identifier, and description contribute to matching. The search TextBox remains mounted as
results update, preserving caret and focus. Arrow keys select results, Page Up/Down advances eight
results, and Enter places a component;
Escape cancels. The native popup can extend beyond a small graph pane and constrains itself to the
window. A scrollable body keeps its actions reachable at small heights.

**F3** or **Ctrl/Cmd+F** finds existing components by custom name, nickname, identifier, text, or
error message. Choosing a match selects and frames that component. Search opened with Space during
a wire gesture preserves the source grip and filters the list to compatible components. The new
component connects through its first compatible parameter in the same undo transaction.

| Interaction | Behavior |
| --- | --- |
| Right or middle drag | Pan after a movement threshold |
| Mouse wheel / trackpad | Proportional zoom anchored at the pointer |
| Right click; Space | Native canvas or selected-component context menu |
| Left drag on blank canvas | Directional marquee: left-to-right containment, right-to-left crossing |
| Shift / Ctrl / Ctrl+Shift selection | Add / remove / toggle, relative to the gesture's original selection |
| Shift-wire | Append another source to an input |
| Ctrl-wire | Remove only the traced connection |
| Right-click a socket | Open its component context menu without changing connections |
| Alt+left-click an input | Disconnect its sources as one undo transaction |
| Double-click wire | Insert a relay |
| F / Shift+F / Ctrl+0 | Fit definition / fit selection / actual size |
| Ctrl/Cmd+C, V, D | Copy selection, paste, duplicate |
| Ctrl/Cmd+Shift+V | Open the native JSON definition insertion dialog |
| Ctrl/Cmd+Z, Y; Ctrl/Cmd+Shift+Z | Undo / redo |
| Ctrl/Cmd+G, E, Q | Group / enable selection / toggle preview flags |
| Ctrl/Cmd+Shift+G | Ungroup selection |
| F2 | Open selection properties and focus the component's custom name |
| F5 | Recompute once, including when live evaluation is paused |
| F8 | Open definition diagnostics and navigate to an affected component |
| Escape | Cancel active canvas, wire, marquee, or custom-widget gesture and release capture |

Canvas editing shortcuts run when the canvas owns focus. Search, Find, Recompute, Diagnostics,
definition insertion, and F2 properties also work when a native editor control leaves the key
unhandled. TextBox editing retains its native undo, selection, and clipboard shortcuts. Menu
accelerator labels use Command on macOS.
The interaction conventions follow [Grasshopper's documented canvas gestures](https://www.grasshopper3d.com/forum/topics/what-hotkeys-and-shortcuts-are-available-in-grasshopper),
with native FerroUI menus replacing its wheel-menu presentation.

### Selection, parameters, and editing

The native context menu exposes enable/preview flags, explicit data-matching choices, incoming-wire
display modes, and **every input/output parameter's** Flatten, Graft, Reverse, and Simplify modifiers.
Input menus can disconnect their sources. Alignment/distribution commands enable only when the
selection contains enough components. Selection properties support custom names, data matching,
output selection, and bounded data-tree inspection. Enter commits a custom name; Escape restores its
draft. Both return keyboard focus to the graph.

Numeric selection properties expose **Minimum**, **Maximum**, **Step**, and **Integer values** through
stock NumberBox and CheckBox controls. **Apply range** validates the entire draft before making one
undoable edit. A zero step selects automatic increments. Integer ranges must contain an integer;
their values clamp to the integer bounds. Changing a step preserves an in-range decimal value.
Undo restores both the prior range and the prior value. At a graph workspace width of at least
**980 device-independent units**, the inspector docks on the **right at 340 units wide**. In
narrower panes it docks below the canvas, capped at 300 units high and 60% of workspace height,
reserving at least **128 units for the canvas** whenever the workspace height permits. Its native
vertical ScrollViewer keeps the property form reachable. Changing the dock preserves mounted
controls and draft values; opening it keeps the selected component in view. A collapsed inspector
does no live output formatting.

The **Input defaults** section edits each component input independently. Numbers use NumberBox;
booleans use CheckBox; text, signed 64-bit integers, points, domains, and hexadecimal colors use
typed TextBox drafts. An `Any` input also exposes a native type selector. Point/domain coordinates
are comma-separated; colors accept `#RRGGBB` or `#AARRGGBB`. **Apply** validates before recording one
undoable edit, and **Reset** restores the component's built-in default. Invalid or unchanged drafts
do not consume history. A connected input retains its saved default for use after disconnection;
collection geometry and custom payloads are supplied through compatible components or host bindings.

Numeric parameters combine a stock Slider with NumberBox precision entry. Boolean and list inputs
use stock ToggleButton and ComboBox controls. Graph mapper and XY controls accept arrow keys, Shift
for fine steps, and Home/End; Space changes the active mapper handle. Escape restores a custom
widget's gesture-start values and releases its capture. Node moves and mapper/XY edits record history
only on successful completion; canceled, unchanged, and round-trip gestures preserve redo. Commands
cancel active pointer edits before changing history. Text/numeric editing coalesces undo transactions
instead of adding a checkpoint for every keystroke.
Panels use a native multiline TextBox: enter literal text while unconnected, or select/copy the
incoming data when connected. Connecting a panel preserves its saved literal for later reuse.
Panels and parameter viewers constrain their output and scroll inside the node. Display summaries
show up to 256 Unicode characters or 16 path segments, followed by an ellipsis when truncated,
without altering stored values. Empty branch headers and the truncation marker count toward a
panel's line budget.

Wire picking follows the complete cubic curve, selects the nearest visible connection at crossings,
and ignores hidden connections. Retained geometry is reused until measured endpoints change.
The minimap is a separate overlay above node visuals, with its own navigation capture; Escape
restores its starting pan. Group captions reserve measured text height at low zoom. Fit selection
uses adaptive margins to keep selected components readable in shallow viewports.
The visible 20-unit grid matches snapping; moving a snapped selection preserves its relative layout.
Distribution creates equal clear gaps between differently sized components. Repeating an already
satisfied alignment or layout command does not add an undo entry.

Copy/paste uses the actual platform clipboard. A selection fragment contains definitions, internal
connections, wire display, and selected group membership, excluding evaluation caches and external
connections. Paste validates before mutation, remaps all IDs, preserves destination settings, and
creates one undo transaction. Failed clipboard or definition operations report their error without
partially modifying the document.

Preview flags are host-facing metadata. The editor notifies its evaluation callback when they
change; Motion Studio honors the Scene Output flag to show or hide its compiled simulation preview.
Changing preview visibility does not change the definition's evaluated data.

### Definition insertion and diagnostics

**Definition → Insert definition from JSON…** in the default editor, **Home → Definition → Insert
definition** in Motion Studio, or **Ctrl/Cmd+Shift+V** opens a native ContentDialog.
Paste a complete saved definition or selection fragment. Parsing and structural validation finish
before the graph is changed; successful insertion remaps identifiers, selects the inserted
components, and creates one undo transaction. An invalid or empty definition leaves the existing
graph and history intact and displays the error in the dialog.

**Solution → Definition diagnostics…** in the default editor, **Home → Solution → Diagnostics** in
Motion Studio, or **F8** combines structural errors with current component errors and warnings.
**Go to component** selects and frames a diagnostic's existing node;
**Recompute** refreshes evaluation while keeping the dialog open. Structural validation is separate
from execution, so a paused definition can be checked before running its components.

## Engine capabilities

- Hierarchical `DataTree` / `DataPath` branches, per-port modifiers, PathMapper, and automatic
  LongestList / ShortestList / CrossReference data matching.
- Incremental topological evaluation, reusable clusters, clock-dependent components, expressions,
  error propagation, and per-component timings.
- Extensible component registry covering parameters, math, logic, sets, vectors, geometry, text,
  numeric analysis, and optional physics components; complete checked JSON definition serialization.
- Named host bindings, atomic typed input batches, freshness-checked outputs, and structural
  diagnostics through a UI-independent runtime.
- Real FerroUI node trees keyed inside a MatrixTransform canvas. Wires resolve mounted socket
  positions, while pan/zoom transform the graph without relaying out each component.
- Optional physics integration with five complete templates: Attractor field, Pyramid & pendulum,
  Orbital system, Suspension bridge, and Wind tunnel.

## Evaluation and integration

`evaluate_graph(&mut graph, &registry, time_secs)` evaluates changed components and all their
consumers in deterministic topological order. `configure_slider`, `configure_toggle`,
`configure_text`, `configure_color`, and the input configuration methods invalidate downstream
results. When changing public node fields directly, call `graph.mark_dirty(node_id)` afterwards.

`try_configure_slider(id, title, value, min, max, step, integer) -> Result<bool, String>` reports
configuration errors and whether the normalized widget/title changed. It validates the complete
configuration before mutation. Integer values round and clamp to `ceil(min)..=floor(max)`; ranges
containing no integer are rejected. Decimal values retain their precision. Setup creates no undo
checkpoint, and an unchanged configuration does not mark the graph dirty. The existing
`configure_slider` method delegates to it and leaves invalid requests unchanged.

`params.time` and expressions containing the variable `t` are reevaluated on each solution using
the caller-supplied time. Custom components can override `NodeComponent::is_time_dependent` for the same
behavior. Time dependence propagates through reusable clusters. The interactive editor uses a
monotonic clock and updates active clock-driven definitions at approximately 30 Hz; static graphs
only evaluate after edits. Locking the solution pauses evaluation. Momentary buttons produce a
true result for one solution and release on the following solution.

A solution builds incoming and outgoing edge indices once, making graph traversal and input lookup
linear in the number of nodes and wires. Clean nodes do not clone their widget state or port
metadata. Empty, disabled, failed, or cyclic upstream results clear downstream cached outputs.
An independent subgraph can still evaluate when a separate subgraph contains a cycle.

Cluster inputs preserve their entire data tree, including branch paths and all list items. Bind
inputs to actual input ports with `ClusterInputBinding`; invalid bindings return a component error.
`CrossReference` lacing streams its Cartesian product using temporary storage proportional to the
input count. The output itself still grows with the number of combinations, so large products
should be filtered or reduced in the component consuming them.

Item lacing takes output paths from the input with the most branches; the first such input wins
ties. A later scalar/default input therefore does not replace the first input's branch addresses.

### Headless host integration

Use `default-features = false` when embedding the engine without the visual editor. `GraphRuntime`
requires no GUI initialization. It owns a `NodeGraph` and an `Arc<NodeRegistry>`:

```rust
use ferroui_nodegraph::prelude::*;
use std::sync::Arc;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let registry = Arc::new(NodeRegistry::with_standard_library());
    let mut graph = NodeGraph::new("Measurement service");
    let stats = graph.add_node(&registry, "analysis.statistics", 0.0, 0.0).unwrap();
    let mut runtime = GraphRuntime::new(graph, registry)?;
    runtime.bind_input("measurements", stats, 0)?;
    runtime.bind_output("mean", stats, 2)?;

    let mut values = DataTree::new();
    values.insert_branch(
        DataPath::from_slice(&[0, 11]),
        vec![Value::Int(20), Value::Int(22), Value::Int(24)],
    );
    assert!(runtime.set_input("measurements", values.clone())?);
    assert_eq!(runtime.evaluate(0.0)?.errors, 0);
    assert_eq!(runtime.output("mean")?.first_item().and_then(Value::as_float), Some(22.0));
    assert!(!runtime.set_input("measurements", values)?);
    assert_eq!(runtime.evaluate(0.0)?.evaluated_nodes, 0);
    Ok(())
}
```

Input bindings target existing **unwired** input ports; two names cannot target the same input.
Output names can expose the same output port. Binding alone keeps the document's normal fallback
until an override is supplied. `set_inputs` accepts an iterable of `(name, DataTree)` pairs and
returns the number of changed bindings. It validates the entire batch before committing anything;
unknown or duplicate names, incompatible values, and non-finite numbers reject the whole batch.
Paths, insertion order, empty branches, and item order survive host normalization.

Changed inputs invalidate only their dependent subgraphs. Equal normalized values are no-ops;
custom payloads compare their tag, summary, and shared `Arc` identity. Supply a new payload object
when its application data changes. `clear_input`, `clear_inputs`, and `unbind_input` remove
overrides so the next solution uses document defaults again. Host data does not enter editor undo
history or overwrite those defaults.

`output(name)` rejects unevaluated, invalidated, or failed source results. Unaffected outputs remain
readable after another input changes. `evaluate(time_secs)` executes once at a finite time even
when the document's live-solution lock is set, and restores that flag afterward. Time-dependent
components still run on each explicit solution. Component failures remain in `EvalReport` and
node states; a failed component's named output returns `GraphRuntimeError::FailedOutput`.

Use `replace_graph` or `edit_graph` for validated definition changes. Existing bindings and host
values must also remain valid before replacement commits. A failed edit preserves the previous
definition and outputs; a successful replacement requires reevaluation. `edit_graph` starts from
a cache-free definition copy, excluding editor selection and undo/redo history. Bindings and host
overrides are session data: recreate bindings against the restored graph when loading a definition.

The complete [hosted pipeline example](../src/FerroUI.NodeGraph/examples/hosted_pipeline.rs)
adds two sensor branches, statistics, Celsius-to-Fahrenheit conversion, atomic rejection, and
fallback restoration:

```sh
cargo run -p ferroui-nodegraph --no-default-features --example hosted_pipeline
```

### Structural validation and typed conversion

`validate_graph(&graph, &registry) -> GraphValidationReport` does not execute components. Its
deterministically ordered diagnostics cover unknown components, inconsistent node/wire identifiers,
port storage, defaults, numeric widget configuration, invalid layout, missing endpoints, invalid
port indices, incompatible connections, duplicate connections, and cyclic dependencies. Each
`GraphDiagnostic` has a machine-readable `code`, a `message`, and optional `node`/`wire` targets.
All structural diagnostics are errors; `report.is_valid()` tests for an empty report. Disconnected
inputs are valid structure. Required-input and component-specific failures belong to evaluation.

`coerce_port_value(&value, &port_type)` provides explicit finite conversion for hosts and editors.
`value_as_text` is shared with text components and preserves complete strings and numeric precision;
it does not use truncated display summaries. Custom ports require an exact payload tag, with the
consumer responsible for downcasting its application object. `values_equal` and `data_trees_equal`
support no-op detection without callbacks into opaque payloads.

## Text and analysis components

`NodeRegistry::with_standard_library()` includes these **14 text/analysis components**.
Applications can also call `register_text_nodes` and `register_analysis_nodes` separately.

| Type identifier | Operation |
| --- | --- |
| `text.split` | Split literal delimiters; retain empty fields. An empty delimiter splits Unicode scalar values. |
| `text.lines` | Split LF, CRLF, or CR line endings without inventing a final empty line after a trailing newline. |
| `text.trim` | Trim leading/trailing Unicode whitespace. |
| `text.uppercase` | Convert Unicode text to uppercase. |
| `text.lowercase` | Convert Unicode text to lowercase. |
| `text.replace` | Replace literal occurrences using normal item lacing. |
| `text.join` | Join each branch independently with a scalar or branch-matched separator. |
| `text.to_number` | Parse finite decimal/scientific notation; invalid input produces an error. |
| `text.format_number` | Format finite numbers with 0–32 fixed decimal places. |
| `text.length` | Count Unicode scalar values; combining marks count separately. |
| `text.contains` | Test case-sensitive literal containment. |
| `analysis.statistics` | Per-branch count, compensated sum, mean, minimum, maximum, and population standard deviation. |
| `analysis.moving_average` | Trailing average with partial windows at the start; a positive integer window per branch or broadcast. |
| `analysis.normalize` | Map each branch to `[0,1]` and expose its original domain; constant branches map to zero. |

Ordinary text operations use the selected item-lacing mode. Split and Lines create a child branch
for each matched source item; Join reduces each branch without flattening it. Analysis operations
preserve branch paths. Empty statistical branches produce zero count/sum and empty remaining
statistics; normalization and moving averages preserve empty branches. Nonnumeric/non-finite
analysis input and unrepresentable aggregate results produce errors rather than fabricated zeros.

## Reusable general-purpose examples

`GraphExampleKind::ALL` contains five complete definitions, independent of physics and the UI:

| Kind / startup key | Workflow |
| --- | --- |
| `DataAnalysis` / `analysis` | Parse measurements, compute statistics, smooth noise, and normalize values. |
| `TextLabels` / `text` | Split labels, trim whitespace, replace a prefix, and compose a report. |
| `GeometryPattern` / `geometry` | Sample an editable radial expression into a closed pattern with aligned angles and radii. |
| `SignalStudy` / `signal` | Sample an expression, compare a moving average, and inspect signal statistics. |
| `DecisionRules` / `rules` | Compare measurements with a threshold and route classified streams. |

`kind.build(&registry) -> Result<GraphExample, String>` returns a fresh `graph` plus named `outputs`.
Each `GraphExampleOutput` identifies a node/output port and a `GraphPreviewKind` presentation hint
(`Values`, `Line`, or `ClosedCurve`); the hint does not change evaluation. Missing registry
components are reported explicitly. Build the graph for `node_graph_editor`, bind its named outputs
in `GraphRuntime`, or present the evaluated trees in an application's own UI.

Motion Studio's **Data & geometry** workspace hosts this catalog with native example/output
selectors, editable graphs, selectable data, and plotted numeric/point results. The existing
physics workspace retains its five simulation definitions. See the
[sample README](../samples/PhysicsSandbox/README.md) for startup and capture commands.

## Saving and restoring definitions

The editor's **Definition → Copy definition as JSON** command places the serialized definition on the platform clipboard and
reports success only after the clipboard operation completes. Applications can use the same
checked serializer directly:

```rust,ignore
use ferroui_nodegraph::prelude::*;

let registry = NodeRegistry::with_standard_library();
let mut graph = NodeGraph::new("Motion settings");
let input = graph.add_node(&registry, "params.slider", 20.0, 20.0).unwrap();
graph.configure_slider(input, "Stiffness", 180.0, 10.0, 600.0, 1.0, false);

let json = try_graph_to_json(&graph)?;
let restored = graph_from_json(&json, &registry)?;
# Ok::<(), String>(())
```

The version-one format retains input defaults, input/output modifiers, lacing, preview and disabled
state, node dimensions, wire display, groups, view settings, and full floating-point precision.
UTF-8 text and JSON Unicode escapes (including surrogate pairs) are supported. The loader rejects
unknown component types, duplicate IDs, invalid ports, cyclic connections, malformed JSON, and
unsupported format versions instead of silently dropping those parts of a definition.

`try_graph_to_json` rejects non-finite numeric values and opaque `Value::Custom` input defaults.
Custom runtime payloads require an application-specific codec; their type-erased contents cannot
be reconstructed from a display summary. The original `graph_to_json` convenience function remains
available for callers whose input has already been validated. Evaluation caches and undo/redo
history are transient and are not serialized. Undo/redo restores inline widgets as well as the
document model, without rebuilding unrelated controls during normal slider interaction.

## Evaluation benchmark

The `evaluation` bench uses only this crate's existing dependencies:

```sh
cargo bench -p ferroui-nodegraph --no-default-features --bench evaluation
```

It constructs two documents with **2,001 nodes and 2,000 wires**: a slider followed by 2,000
addition components, and a slider feeding 1,000 independent two-stage addition/multiplication
branches. After an untimed warm-up solution, each run changes the source value 32 times and
explicitly marks it dirty. Invalidation and evaluation are timed separately; graph construction,
output assertions, and checksum calculation are outside those regions. Each workload runs five
times. Every edit must evaluate all 2,001 nodes and produce the exact expected numeric outputs.
The chain checksum is 64,528 and the fanout checksum is 1,120,000 per run.

A review measurement on 2026-11-28 compared the original PR head
`a31daffcb452a67c1325722954e698c92e8438f2` with the updated evaluator using identical harness code
and dependencies. Both were built as standalone CPU-only crates with Rust 1.100.1 on x86-64 Linux,
`opt-level = 3`, one code-generation unit, and no LTO. Execution order alternated between original
and updated across five runs. Results below are medians of milliseconds per edit; the combined
column is the median of combined measurements, rather than a sum of independently selected medians.

| Workload | Stage | Original | Updated | Speedup |
| --- | --- | ---: | ---: | ---: |
| 2,001-node chain | Invalidation | 1.4123 ms | 0.1973 ms | 7.16× |
| 2,001-node chain | Evaluation | 7.9942 ms | 1.8437 ms | 4.34× |
| 2,001-node chain | Combined | 9.4065 ms | 2.0409 ms | 4.61× |
| 1,000 two-stage branches | Invalidation | 1.3772 ms | 0.1315 ms | 10.47× |
| 1,000 two-stage branches | Evaluation | 7.6348 ms | 1.8470 ms | 4.13× |
| 1,000 two-stage branches | Combined | 9.1828 ms | 1.9859 ms | 4.62× |

All original and updated output assertions and checksums matched. These are measurements on a
shared execution host, not guarantees for another machine; rendering, layout, GPU compute, and
physics simulation are excluded. The repository's default bench profile may use different LTO
settings. Set `CARGO_PROFILE_BENCH_LTO=false` and `CARGO_PROFILE_BENCH_CODEGEN_UNITS=1` when comparing
with the standalone configuration. The main changes behind the improvement are indexed incoming
wire lookup, one outgoing adjacency build for invalidation, avoiding metadata clones for clean
nodes, and skipping no-op data-tree modifiers.
