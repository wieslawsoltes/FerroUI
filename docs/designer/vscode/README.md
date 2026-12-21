# FerroUI Designer for VS Code — User Guide

FerroUI Designer brings native FerroUI XAML and declarative Rust (`rsx!`) visual authoring, animation, multi-stage comparison, hot reload, live app inspection, and MCP tooling directly into VS Code.

## Install and open a view

### Requirements

- Desktop **VS Code 1.102** or newer.
- **Workspace trust**: Untrusted workspaces run in **limited mode** — XAML TextMate highlighting, language configuration, XAML/RSX snippets, and built-in JSON schemas (`*.ferroui-scenario.json`, `*.ferroui-handoff.json`, `*.ferrostages`) stay active without spawning any native processes. Trust the workspace to enable native preview (`ferroui-designer-preview`), the XAML language server (`ferroui-xaml-lsp`), MCP tools, collaboration rooms, and Cargo tasks.
- [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer) (recommended for Rust IntelliSense and cross-language refactoring).

### Install a VSIX

1. Download the platform-specific VSIX matching your workspace host (`darwin-arm64`, `linux-x64`, `linux-arm64`, or `win32-x64`) from [FerroUI Releases](https://github.com/wieslawsoltes/FerroUI/releases) or build one locally ([Build a platform VSIX](../../../editors/vscode/README.md#build-a-platform-vsix)).
2. In VS Code, run **Extensions: Install from VSIX…** and select the `.vsix` file. In Remote–SSH windows, install the package matching the remote SSH host architecture.
3. Open a `.xaml` file (such as [DesignWorkflows.xaml](../samples/DesignWorkflows.xaml)) or a `.rs` file with `rsx!` and run **FerroUI: Open Designer** from the editor toolbar or Command Palette.

## Choose a preview mode

| Mode | Command | When to use it |
| --- | --- | --- |
| **Design** | `FerroUI: Open Designer` | Fast, isolated native preview of unsaved XAML or mapped `rsx!` with full visual manipulation, Toolbox, Properties, Outline, and Timeline. |
| **Stages** | `FerroUI: Open Preview Stages` | Side-by-side board comparing viewports, Light/Dark themes, RTL/LTR directions, design fixtures, visual states, responsive breakpoints, and interactive prototypes. |
| **App Preview** | `FerroUI: Open App-Hosted Design` | Builds and hosts your Cargo binary in design mode so custom controls, app themes, animation codecs, and registered Rust/DataContext fixtures render natively. |
| **Live App** | `FerroUI: Run with Hot Reload` / `Open Live App` | Launches or attaches to a running desktop, browser, Android, or iOS app for hot reload, visual/logical/accessibility tree inspection, property tracing, and UI profiling. |

## Authoring views and components

### Canvas and workbench views

- **Toolbox, Outline, Properties, Events, Resources, Styles & Themes, Assets, Data, Columns, Behaviors, Studio, and Library** are standard VS Code views that can be docked in either side bar or panel.
- **Select vs. Interact**: Select mode supports picking, marquee selection, multi-select alignment/distribution, resize handles, canvas guides (`Shift+R`), grid/guide/object snapping, measured spacing handles, Grid track/cell editing, panel flow conversion, wrap/unwrap, inline text editing (`F2`), and Focus Order overlay. Interact mode forwards pointer, scroll, and keyboard input to the live native controls without modifying source.
- **Viewport & zoom**: Switch presets, custom dimensions, Light/Dark themes, and zoom (`0` fit, `1` actual size, `+`/`−` step, `Ctrl`/`Cmd`+wheel zoom, `Space`+drag pan).
- **Single-step Undo**: Every visual edit, property commit, drag-and-drop insertion, or reviewed refactoring applies as one undoable workspace edit.

### XAML language server & refactorings

The bundled `ferroui-xaml-lsp` activates automatically for `.xaml` files and reports its state in the **FerroUI XAML** status bar item:

- Schema-backed completion, hover, live diagnostics, linked tag editing, document/range formatting, and binding type inlay hints.
- Run **FerroUI: Build Project XAML Schema** to index custom application controls and properties (`.xamlmeta`).
- Reviewed multi-file refactorings: **Extract Resource Dictionary**, **Move XAML File**, **Move or Rename Asset**, **Rename Resource and References**, **Move Resource**, **Rename Registered Property**, and **Rename Registered Type**.

### Declarative Rust (`rsx!`)

- Open any Rust file with `rsx!` in **Design** (place the caret inside the target macro or choose it from the RSX picker).
- Edit mapped literals, attached properties, inline child arrays, routed event handlers, styles, visual states, and animations directly in place while leaving surrounding Rust intact.
- Switch to the **XAML** / **RSX** alternate source tab to inspect or apply static bidirectional projections.
- Register custom Rust controls for RSX mapping via `FerroUI.Designer.Rsx.v1:<FullXamlType>` metadata (see [TodoWorkbench](../../../samples/TodoWorkbench/app_preview.rs)).

## Motion, states, and stages

- **Animation Timeline** (`FerroUI: Show Animation Timeline`): Opens in the VS Code Panel with track folding, playhead scrubbing, frame snapping, keyframe recording, easing presets & cubic Bézier editors, value/velocity curve graphs, clip comparison/sequencing, preview ranges, named markers, and cross-track copy/paste/mirror/scale.
- **Visual States & Property Transitions**: Author XAML or inline Rust state groups, setters, directional transitions, event triggers, and typed property transitions from **Studio** or **App Preview**.
- **Stages & Prototypes**: Add views or pinned XAML definitions, generate comparison matrices, inspect/edit responsive breakpoints, export native PNGs, and wire interactive navigation/overlay prototype flows.

## App Preview, Hot Reload, and Live App

- **App-Hosted Design**: Integrates via `RemoteDesignerEntryPoint::run_if_requested` from `ferroui-designer-support` (demonstrated in [TodoWorkbench](../../../samples/TodoWorkbench/README.md)). Supports live unsaved workspace includes, DataContext and RustView fixtures, app-registered palettes/styles/templates, and custom animation codecs.
- **App Sessions**: Manage desktop, browser (WASM), Android, and iOS simulator/device hot-reload sessions from the **App Sessions** view, with debugger attach/detach, rebuild, output channels, and Live App inspection.
- **Diagnostics & Profiling**: Trace effective property values to their winning style/resource/local source, inspect runtime visual/logical/accessibility trees, and record/export UI profiles.

## Scenarios, design tokens, handoff, and collaboration

- **Scenario Baselines**: Author `*.ferroui-scenario.json` with built-in JSON schema validation, then run and visually review baselines or compare against Git (`FerroUI: Review Scenario Baselines`, `Compare Scenario Baselines with Git`).
- **Design Tokens & Handoff**: Import/export design tokens and review `*.ferroui-handoff.json` manifests with built-in JSON schema validation.
- **Collaboration Rooms**: Host, join, resume, checkpoint, and review shared XAML rooms (`FerroUI: Host XAML Room…` / `Join XAML Room…`) using `ferroui-designer-collaboration-host`.

## Editor MCP integration

FerroUI registers the `ferroui.mcp` MCP server definition provider in VS Code. Enable it in your MCP-compatible assistant to expose structured design, layout, timeline, stage, project setup, scenario review, collaboration, and live runtime inspection tools without bypassing source revision guards or workspace trust.

## Settings and troubleshooting

| Setting | Purpose |
| --- | --- |
| `ferroui.languageServer.path` | Absolute path override for `ferroui-xaml-lsp`. Leave empty to use the bundled binary or `PATH`. |
| `ferroui.preview.path` | Absolute path override for `ferroui-designer-preview`. Leave empty to use the bundled binary or `PATH`. |
| `ferroui.types` | Explicit `.xamlmeta` schema override for XAML IntelliSense. |
| `ferroui.rsx.inlayHints` | Show type hints beside mapped RSX literal fields. |
| `ferroui.hotReload.targets` | Configure Cargo targets, features, and arguments for hot reload and App Preview. |
| `ferroui.hostedPreview.assembly` | Override the markup assembly name when it differs from the Cargo package name. |

If a native helper fails to start:

1. Run **FerroUI: Check Extension Health** to verify workspace trust, helper binary resolution, live XAML server status, Cargo, and `rust-analyzer`.
2. Run **FerroUI: Show XAML Language Server Output** or **FerroUI: Show Designer Output** (or click the **FerroUI XAML** status bar item).
3. Verify any configured `ferroui.*.path` points to an executable matching the workspace host architecture, then run **FerroUI: Restart XAML Language Server**.

## Development and testing

From the repository root:

```sh
cargo build --locked -p ferroui-designer-language -p ferroui-designer-preview
cd editors/vscode
npm ci
npm run check
npm run build
FERROUI_TEST_BIN_DIR=../../target/debug npm test
```

To package and verify a platform VSIX locally:

```sh
npm run package:platform -- ../../target/debug ferroui-designer.vsix
```

See [docs/release.md](../../release.md) for the release VSIX verification pipeline and [docs/designer/README.md](../README.md) for the underlying Rust designer engines.
