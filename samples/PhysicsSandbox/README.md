# FerroUI Motion Studio

A WinUI 3 desktop sample for building useful interfaces with physical motion, compositor effects,
general-purpose data and geometry graphs, and interactive 2D simulation. The navigation shell, inspectors, forms, buttons,
toggles, sliders, and split panes use FerroUI controls and the built-in WinUI theme. Light and dark
variants share semantic resources; the simulation canvas uses its own high-contrast plotting palette.
Native controls use the default WinUI styles and metrics without local paint, font, border, padding,
or corner overrides. Stock GroupBox and ListBoxItem controls provide grouping and list surfaces.
Named typography comes from the built-in WinUI TextBlock themes.

## Run

Use Rust 1.93 or later, matching the native FerroRibbon component's minimum version.

```sh
# Linux, Windows or macOS: Skia rendering.
cargo run --profile fast-release -p physics-sandbox --bin physics-sandbox

# macOS: native Quartz and Metal rendering.
cargo run --profile fast-release -p physics-sandbox --no-default-features --features quartz-metal --bin physics-sandbox

# Windows: native Direct2D rendering.
cargo run --profile fast-release -p physics-sandbox --no-default-features --features direct2d --bin physics-sandbox
```

`FERROUI_START_PAGE` selects a workspace directly. `FERROUI_PHYSICS_CPU_ONLY=1` skips GPU adapter
creation for repeatable CPU runs. `FERROUI_SMOKE_EXIT_MS=1800` closes the desktop sample after launch.

## Workspaces

| Startup key | Workspace | What to try |
| --- | --- | --- |
| `home` | Overview | Open a task-oriented entry point or choose a simulation from the catalog. |
| `ui` | Interactive workspace | Pack and prioritize a live dispatch queue, act on notifications, dock a document inspector, or explore the inbox, drawer and approval patterns. |
| `compositor` | Composition & effects | Edit real workspace cards, compare spring, rigid-body and harmonic motion, resize the board without replacing its controls, and opt into effect tuning. |
| `game` | Flux Relay | Play the magnetic physics puzzle campaign: launch capsules, control fields and gravity, and deliver energy to receiver docks. All game objects are live controls. |
| `data` | Data & geometry | Process text, analyze measurements, sample signals, generate a radial pattern, and classify data with reusable graph components. |
| `nodegraph` | Parametric workspace | Load a complete graph preset, edit its parameters, connect ports, and inspect the live simulation in a resizable split view. |

The interface examples keep motion attached to a task. A floating inspector still edits the document;
a swipe changes the inbox; a drawer exposes usable controls. Stock controls retain their normal focus,
keyboard, pressed, checked, and disabled behavior. Physics transforms move the existing control tree.

## Flux Relay game

**Flux Relay** is also a standalone sample: `cargo run -p flux-relay`. Open it in
this studio with `FERROUI_START_PAGE=game` or choose **Games → Flux Relay**. Both
entry points use the same control tree and game model. See the
[game README](../FluxRelay/README.md) for rules, campaign controls, headless
scenarios and the model-only test command.

## Live UI workflows

The Interactive workspace opens **Dispatch queue** by default. Set `FERROUI_START_PAGE=ui` and
`FERROUI_UI_SAMPLE` to choose one of its pages directly:

| `FERROUI_UI_SAMPLE` | Workflow | What to try |
| --- | --- | --- |
| `dispatch` | Dispatch queue, the default | Enter a packing note, move express orders first, filter the queue, receive an order, ship it, and undo the shipment. Drag a row's heading for a spring-supported pickup while its native controls remain usable. |
| `notifications` | Notification center | Retry the interrupted local export, inspect its report, confirm a packaging note, dismiss notifications, undo a dismissal, or clear only notifications whose actions have been read. Run another report to insert a new notice. |
| `inspector` | Document inspector | Edit a document's title and appearance, drag the header to a dock, use arrow keys on the focused header, cancel a drag with Escape, resize the window, and close/reopen the inspector with its settings intact. |
| `inbox` | Task inbox | Swipe or archive a task, undo it, and restore the complete inbox. |
| `details` | Details drawer | Reveal and edit task details using stock controls. |
| `workspace` | Workspace actions | Enter a review code and inspect approval and validation feedback. |

The first three workflows exercise actual tree changes. Dispatch and notification lists key their
controls by stable record ID, so reordering retains editable controls and their focus. Filtering,
shipping, and dismissal remove the corresponding logical and visual children; undo creates a new
visual while restoring the record's saved content and action state. The notification center uses
native WinUI InfoBars; retry updates the existing notice instead of replacing the control. Reports
and confirmations are local sample operations, with their results available in a selectable TextBox.

Dispatch uses a rooted `VisualPhysicsHost` and `sync_logical_subtree` to reconcile the current order
wrappers after collection changes. It retries items whose first layout has not completed. Each
wrapper's rigid body and its inner reflow spring own separate transforms, avoiding competing writes
to the same visual. Layout changes retain surviving body handles; removal releases the old binding
even if another owner still holds the visual. The compositor workspace similarly updates each
binding's layout home and collider on responsive reflow, preserving the controller and motion state.

The dispatch, notification, and document-inspector clocks start on interaction or layout changes,
run while motion or reconciliation is active, and stop when settled. They stop again on unload and
owner cleanup. Closing the inspector releases pointer capture and its transform binding; cancellation
returns to the prior dock without interpreting capture loss as a throw. **Motion diagnostics** is a
native, initially collapsed Expander exposing binding counts, transform activity, or clock/frame state
without taking space from the main workflow. The task buttons provide keyboard alternatives to dragging.

Actual Skia headless captures: [dispatch queue, light](../../docs/images/physics/dispatch-light.png),
[notifications, dark](../../docs/images/physics/notifications-dark.png), and
[document inspector, light](../../docs/images/physics/inspector-light.png).

![Dispatch queue with native WinUI controls](../../docs/images/physics/dispatch-light.png)

## Data & geometry

This workspace uses the same node editor with five complete definitions that do not require the
physics component library. **Show results** docks the output inspector beside the graph in a wide
window. Compact windows switch between **Edit graph** and **Results**. The output selector exposes
named results; native TextBox controls preserve selectable/copyable data, and plots display the
evaluated numeric or point branches. Closed patterns retain equal x/y scale. Composed text retains
its line breaks.

| Template key | Example | Useful result and interaction |
| --- | --- | --- |
| `analysis` | Measurement analysis | Edit the measurement panel and smoothing window; inspect the original series, moving average, normalized values, count, sum, mean, minimum, maximum, and population deviation. |
| `text` | Text & label processing | Split, trim, replace a prefix, and join labels into a multiline report. Select Replace and press F2 to edit its Input defaults. |
| `geometry` | Radial pattern | Change sample count, amplitude, lobes, and rotation; inspect the closed pattern, radii, and tangent vectors. |
| `signal` | Signal sampling | Edit the mathematical expression and its frequency/amplitude inputs; compare the original and smoothed signals and their statistics. |
| `rules` | Threshold classification | Adjust a threshold, inspect classification labels, and route measurements into separate Review and Pass streams. |

`FERROUI_START_PAGE=data` opens this workspace (`datagraph` is an alias).
`FERROUI_DATA_GRAPH_TEMPLATE=analysis`, `text`, `geometry`, `signal`, or `rules` chooses the initial
definition. `FERROUI_DATA_GRAPH_VIEW=results` opens the result pane immediately. Each example retains
its own graph instance and undo history when switching away and back; selecting the active example
again does nothing. Late callbacks from an old editor remain attached to that old document.

Results do no data formatting or point extraction while hidden. Showing the pane reads the latest
evaluated graph. Display limits bound text and plotted points without modifying graph data, and the
plot uses the active theme's semantic brushes and reuses geometry until values or bounds change.

The public `GraphExampleKind` catalog in `ferroui-nodegraph` supplies these ordinary graphs and their
named output descriptors for reuse in other applications. The separate `hosted_pipeline` example
demonstrates named host inputs and outputs without the UI or physics features:

```sh
cargo run -p ferroui-nodegraph --no-default-features --example hosted_pipeline
```

## Parametric physics workspace

The parametric preview coalesces rapid changes. An unchanged immutable scene output leaves the current
simulation running. Pause, live preview, explicit apply, and restart are separate actions. Invalid graph
solutions retain the last valid scene and report their status.
Selecting the active page or template again preserves its edits. Graph previews do not allocate
playback snapshots for a timeline they do not expose.
The editor opens with a full-width canvas at a readable scale. **Show simulation** docks its live
result into a resizable split view. Compact windows switch between **Edit graph** and **Simulation**,
preserving both views. Template selection uses a stock ComboBox; simulation controls stay with the
simulation pane. `FERROUI_GRAPH_VIEW=preview` opens the simulation immediately.
`FERROUI_GRAPH_TEMPLATE=attractor`, `pendulum`, `orbit`, `bridge`, or `wind` selects its initial
definition for a repeatable capture or focused development session.

## Shared graph editor

Both graph workspaces use the actual **FerroRibbon** component from `components/FerroRibbon`, with
its default theme layered over WinUI. The ribbon starts in **Simplified / Compact** mode and uses
adaptive groups, native overflow, and built-in display options when space is limited.
The graph engine remains independent of this optional application chrome.

| Tab | Commands |
| --- | --- |
| Home | Undo/Redo, clipboard, Find, selection, portable definitions, live evaluation, Recompute, and Diagnostics. |
| Components | Search and registry-driven category menus for the active document's component library. |
| View | Fit, actual size, automatic layout, snap, wire presentation, profiler, and properties visibility. |
| Selection | Properties, enabled/preview state, grouping, alignment, distribution, and deletion; available when components or wires are selected. |

Quick Access starts with linked **Undo, Redo, Recompute, and Find** commands. Their availability follows
the same command state and history as canvas shortcuts and context menus. Selecting a component reveals
the Selection tab without changing the active tab. **Alt/F10** opens native KeyTips; **Ctrl+F1** collapses
or restores the ribbon. **Alt+Q** focuses native ribbon search, which finds editor commands and component
metadata, then executes the selected action through the same editor transaction path. Ribbon controls,
search text, and Quick Access customization retain their identity while the graph evaluates.

Double-click or **F4** opens the graph's connection-aware component search; **F3** or **Ctrl/Cmd+F** finds
an existing node. Search preserves typing focus, supports arrow/Enter/Escape navigation, and can insert
a compatible component while wiring. Copy/paste remaps node/wire/group IDs in one undo transaction.
Fit selection, precise NumberBox input, all-port data modifiers, and the reusable
`node_graph_editor_with_chrome` host API are documented in [the node editor guide](../../docs/nodegraph.md).

F2 opens the selected component's properties and focuses its custom name. Numeric properties expose
validated minimum/maximum/step/integer drafts with one **Apply range** transaction. Search from an
active wire shows compatible components, and canceled node or mapper/XY gestures preserve redo.
Properties dock to the right at a workspace width of at least 980 DIPs; smaller workspaces use a bounded
bottom pane that reserves 128 DIPs for the canvas. Resizing preserves the form, uncommitted values, and
keyboard focus. Native controls wrap and scroll inside the inspector without local style overrides.
The **Input defaults** section edits unconnected values through native controls, including exact
integer text entry. Apply and Reset each form an undoable edit; connected inputs explain that their
saved defaults will be used after disconnection.

**Home → Definition → Insert definition**, or **Ctrl/Cmd+Shift+V**, validates a portable definition
before inserting it as one undo transaction. Invalid JSON leaves the graph intact and keeps the
native dialog open with its validation message. **Home → Solution → Diagnostics**, or **F8**, lists structural
and evaluation issues. Recompute refreshes the list; choosing an issue frames its component in the
graph.

## Simulation lab

| Startup key | Scene | Interaction and purpose |
| --- | --- | --- |
| `playground` | Playground | Drag and spawn bodies; inspect contacts and bounds; break a structure or apply a blast. |
| `particles` | Particle pool | Stir or repel particles; compare 2K/4K/8K workloads and available CPU/GPU compute. |
| `cloth` | Cloth & Jelly | Pull cloth, right-drag to cut fibers, add soft bodies, and change wind and gravity. |
| `springs` | Spring laboratory | Drag cards toward magnetic slots, compare response presets, and flick an inertial scroller. |
| `destruction` | Destruction | Explore welded beams, a wrecking ball, fracture shards, and articulated ragdolls. |
| `vehicle` | Vehicle | Follow spring suspension and powered wheels over ramps and through buoyancy. |
| `character` | Character | Move the pointer to guide the controller; click to jump over slopes and moving platforms. |
| `orbit` | Ray & Orbit | Observe inverse-square orbital motion, reflected rays, proximity queries, and trails. |

Each scene shows relevant controls. Particle settings are confined to the particle scene; spring
presets to the spring laboratory. Collision tools and diagnostic overlays appear where they apply.
**Controls** hides the inspector when more canvas space is useful. Transport buttons have text labels.
**Step** is available while paused; **Reset** clears transient interaction state and resumes the scene.

The history slider records **rigid-body world state** in the playground, destruction, vehicle, and
orbit scenes. Pause before scrubbing. Cloth, particles, spring UI, and character-controller state are
not represented by that rigid-body history, so those scenes do not expose a misleading rewind control.
Jelly creation belongs to Cloth & Jelly; rigid-body workspaces offer tools compatible with their
recorded state. Rewinding keeps the currently selected solver settings and releases pointer constraints.

## Timing and lifetime

- Display frames feed a fixed-step accumulator, so simulation is independent of dispatcher cadence.
  Long frames have bounded catch-up; pausing clears accumulated time.
- The viewport receives its engine through binding. It does not create a second world or GPU device.
- Timers start when a page is attached and stop when it is detached. Capture cancellation releases
  drag state. Compositor simulations unregister on unload.
- Hidden simulation viewports suspend their clock and resume without catching up hidden time. Graph
  outputs stay pending while their preview is hidden; the next visible preview applies the latest
  pending scene when Live preview is enabled. Statistics describe the scene that is actually applied.
- Inspectors refresh at 10 Hz while simulation and drawing retain the frame cadence. The graph
  preview coalesces updates at 20 Hz. These limits avoid repeatedly relaying out text on every frame.
- GPU particle computation currently reads results back for the retained drawing canvas. Performance
  therefore includes synchronization and transfer costs; a GPU label alone does not imply a faster
  end-to-end frame than the CPU path. The particle pool is a collision demo, not a general fluid solver.

## Capture the actual UI without a desktop

The optional preview binary runs the same page builders, theme, layout, and Skia renderer on FerroUI's
headless platform. It is intended for visual review and reproducible sample captures.

```sh
cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- ui light workspace-light.png 1280 800
FERROUI_PHYSICS_CPU_ONLY=1 cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- ui dark dispatch-flow.png 1280 800 tree-dispatch
FERROUI_PHYSICS_CPU_ONLY=1 cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- ui light notifications-flow.png 1280 800 tree-notifications
FERROUI_PHYSICS_CPU_ONLY=1 cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- ui dark inspector-compact.png 760 800 tree-inspector
FERROUI_PHYSICS_CPU_ONLY=1 cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- ui light tree-lifecycle.png 1280 800 tree-lifecycle
cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- nodegraph dark graph-dark.png 1440 900
FERROUI_PHYSICS_CPU_ONLY=1 cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- nodegraph light graph-search.png 1280 800 search
FERROUI_PHYSICS_CPU_ONLY=1 cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- nodegraph dark graph-properties.png 1280 800 properties
FERROUI_PHYSICS_CPU_ONLY=1 cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- nodegraph light graph-defaults.png 1280 800 defaults
FERROUI_PHYSICS_CPU_ONLY=1 cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- nodegraph dark graph-import.png 1280 800 import
FERROUI_PHYSICS_CPU_ONLY=1 cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- nodegraph light graph-diagnostics.png 1280 800 diagnostics
FERROUI_PHYSICS_CPU_ONLY=1 cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- nodegraph dark graph-ribbon.png 1600 1000 ribbon
FERROUI_PHYSICS_CPU_ONLY=1 cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- nodegraph light graph-ribbon-search.png 1280 800 ribbon-search
FERROUI_PHYSICS_CPU_ONLY=1 cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- nodegraph dark graph-ribbon-layout.png 900 700 ribbon-layout
FERROUI_PHYSICS_CPU_ONLY=1 FERROUI_DATA_GRAPH_VIEW=results cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- data dark graph-outputs.png 1600 1000 outputs
FERROUI_PHYSICS_CPU_ONLY=1 FERROUI_DATA_GRAPH_TEMPLATE=geometry FERROUI_DATA_GRAPH_VIEW=results cargo run -p physics-sandbox --no-default-features --features preview --bin physics-studio-preview -- data light radial-pattern.png 1600 1000
```

Arguments are `page theme output.png width height [scenario]`; defaults are `home light physics-studio.png 1280 800`.
Use the startup keys in the tables. For `ui`, `FERROUI_UI_SAMPLE=dispatch`, `notifications`, `inspector`,
`inbox`, `details`, or `workspace` selects an interaction directly (the default is Dispatch queue).
The renderer backend still needs its normal build prerequisites;
the preview does not need an X11 or Wayland session.
`FERROUI_GRAPH_VIEW=preview` docks the simulation in a wide node-graph capture and selects it in a
compact capture. `FERROUI_DATA_GRAPH_VIEW=results` similarly opens the named outputs for `data`.
The optional final argument drives real keyboard/control input and asserts behavior before saving
the frame; an interaction failure exits with an error. Use the default `nodegraph` definition for
editor scenarios and the `data` page with `FERROUI_DATA_GRAPH_VIEW=results` for `outputs`.
The `tree-*` scenarios require the `ui` page and select their workspace tabs themselves. They expand
the native diagnostics controls before checking their visible labels. A failing interaction still
writes its rendered frame for diagnosis.

| Scenario | What it verifies |
| --- | --- |
| `search`, `find`, `context`, `insert`, `lifecycle` | Native control identity, keyboard focus/selection, component insertion, context commands, and popup replacement/lifetime. |
| `properties` | F2 name focus, rename, Find from a native TextBox, invalid integer-range rejection, keyboard Apply, Undo/Redo, and preserved canvas height. |
| `defaults` | Addition input precision, evaluated output, Apply, Reset, and input-default restoration through Undo/Redo. |
| `import` | Invalid JSON rejection, valid definition insertion as one Undo transaction, Redo, and focus restoration. |
| `diagnostics` | A navigable expression error, Recompute while the dialog remains open, and navigation back to the component. |
| `outputs` | All five examples and every named result remain usable through the native ComboBox and TextBox controls. |
| `ribbon` | Native compact/adaptive Ribbon, linked Quick Access Undo/Redo, shortcuts from a ribbon tab, category-menu insertion, contextual Selection visibility, stable control identity, F10/Escape KeyTips, and Ctrl+F1 canvas-space recovery. |
| `ribbon-search` | Alt+Q focus, stable native typing, component and command execution, one-step Undo/Redo, cancellation, and reopening the result popup. |
| `ribbon-layout` | Right/bottom inspector docking and canvas bounds across a live resize, preserving the same pending name edit, focused TextBox, and Ribbon instance. |
| `tree-dispatch` | Real keyboard input and focus before/after keyed reorder; the same TextBox instance survives priority changes; shipment removes its visual and releases its transform; undo restores the saved note in a new control; filtering, insertion, move-first and live resize keep binding counts consistent; pointer movement, release and capture loss wake a clock that stopped during a stationary drag. |
| `tree-notifications` | Native InfoBar identity through retry, updated severity and report output, real removal/reinsertion, read-state restoration, selective clear-read behavior, idle clock shutdown and wake on a new notice. |
| `tree-inspector` | Close/reopen releases the old transform and retains document settings; keyboard docking, real pointer capture, Escape cancellation, idle clock shutdown and resize containment. |
| `tree-lifecycle` | Combines the three workflows, retains an external reference to a removed page to check that its clock stops, and repeats navigation while entrance/reflow motion is active. |

## Validate

```sh
cargo test -p ferroui-physics --no-default-features
cargo test -p ferroui-nodegraph --no-default-features
cargo test -p physics-sandbox --no-default-features --lib
cargo check -p physics-sandbox --bin physics-sandbox
```

The sample's library can build without a desktop renderer. Platform renderers are optional and enabled
by the desktop features, while the preview selects headless + Skia explicitly. On memory-constrained
build machines, `CARGO_BUILD_JOBS=1 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0` reduces compiler memory
use without changing test assertions.
The Ribbon platform layer needs the ICU development package and `pkg-config` on Linux, in addition to
the selected renderer's normal prerequisites. Neither Ribbon nor its platform dependencies are added
to the published `ferroui-nodegraph` crate.

## Source map

| Area | Files |
| --- | --- |
| Application and navigation | `main.rs`, `lib.rs`, `catalog.rs` |
| Scene controls and shared visual language | `workspace.rs`, `showcase_style.rs`, `icons.rs` |
| Simulation and drawing | `scenes.rs`, `scenes/`, `viewport.rs` |
| Practical control interactions | `live_ui_tree.rs`, `live_ui_tree/` |
| Live collection and notification workflows | `live_ui_tree/fulfillment.rs`, `live_ui_tree/notifications.rs` |
| Dockable document tool | `live_ui_tree/floating_panel.rs` |
| Composition and physics graph workspaces | `compositor_showcase.rs`, `node_graph_studio.rs` |
| General graph workspace and result plot | `data_graph_studio.rs`, `data_graph_studio/plot.rs` |
| Native graph ribbon and shared command bindings | `graph_ribbon.rs`, `graph_ribbon/commands.rs`, `graph_ribbon/catalog.rs` |
| Reusable general graph definitions | `../../src/FerroUI.NodeGraph/src/examples.rs` |
| Reproducible visual capture and interaction checks | `preview.rs`, `preview_ribbon.rs`, `preview_tree.rs` |

Engine architecture and API details: [physics](../../docs/physics.md) and [node graphs](../../docs/nodegraph.md).
