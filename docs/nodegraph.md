# FerroUI NodeGraph (`ferroui-nodegraph`)

`ferroui-nodegraph` is a standalone parametric graph and data-tree evaluation engine with an optional
FerroUI visual editor and physics component library. Its Grasshopper-style editing model combines
typed ports, branched data, lacing, reusable clusters, and native inline controls. Applications can
register their own components and consume evaluated outputs through the editor's callback.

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

The editor is organized into native **Definition / Edit / View / Solution** menus, an icon command
bar with automatic overflow, and a component ribbon. The ribbon collapses into a **Components**
menu when a split pane becomes narrow. The selection inspector is optional, keeping the canvas
available for editing. The command model is shared by menus, toolbar, and canvas shortcuts.
New definitions hide per-component timings until **View → Component timings** is enabled.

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
| Ctrl/Cmd+Z, Y; Ctrl/Cmd+Shift+Z | Undo / redo |
| Ctrl/Cmd+G, E, Q | Group / enable selection / toggle preview flags |
| Ctrl/Cmd+Shift+G | Ungroup selection |
| F2 | Open selection properties and focus the component's custom name |
| F5 | Recompute once, including when live evaluation is paused |
| Escape | Cancel active canvas, wire, marquee, or custom-widget gesture and release capture |

Canvas editing shortcuts run when the canvas owns focus. Search, Find, Recompute, and F2 properties
also work when a native editor control leaves the key unhandled. TextBox editing retains its native
undo, selection, and clipboard shortcuts. Menu accelerator labels use Command on macOS.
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
Undo restores both the prior range and the prior value. The property form scrolls within a bounded
dock so a short window retains editing space; opening it keeps the selected component in view.
A collapsed inspector does no live output formatting.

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

## Engine capabilities

- Hierarchical `DataTree` / `DataPath` branches, per-port modifiers, PathMapper, and automatic
  LongestList / ShortestList / CrossReference data matching.
- Incremental topological evaluation, reusable clusters, clock-dependent components, expressions,
  error propagation, and per-component timings.
- Extensible component registry covering parameters, math, logic, sets, vectors, geometry, and
  optional physics components; complete checked JSON definition serialization.
- Real FerroUI node trees keyed inside a MatrixTransform canvas. Wires resolve mounted socket
  positions, while pan/zoom transform the graph without relaying out each component.
- Optional physics integration with five complete templates: Attractor field, Pyramid & pendulum,
  Orbital system, Suspension bridge, and Wind tunnel.

## Evaluation and integration

`evaluate_graph(&mut graph, &registry, time_secs)` evaluates changed components and all their
consumers in deterministic topological order. `configure_slider`, `configure_toggle`,
`configure_text`, `configure_color`, and the input configuration methods invalidate downstream
results. When changing public node fields directly, call `graph.mark_dirty(node_id)` afterwards.

`params.time` and expressions containing the variable `t` update whenever the caller supplies a
new solution time. Custom components can override `NodeComponent::is_time_dependent` for the same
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
