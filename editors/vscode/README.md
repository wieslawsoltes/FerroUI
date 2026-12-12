# FerroUI Designer for VS Code

Edit FerroUI XAML and declarative Rust (`rsx!`) beside a native Vello/HarfBuzz preview. Drag controls from the Toolbox, inspect and edit properties, compare responsive variants in Stages, animate on the Timeline, and hot reload or inspect live desktop, browser, Android, and iOS apps. [VS Code user guides](../../docs/designer/vscode/README.md)

## Visual showcase

### Native Design Canvas, Toolbox, Outline & Properties
![FerroUI Designer Workspace](media/showcase/designer-workspace.png)

### Synchronized Split Editing (XAML / `rsx!` + Live Native Preview)
![FerroUI Designer Split View](media/showcase/designer-split.png)

### Responsive & Theme Comparison Stages
![FerroUI Designer Preview Stages](media/showcase/designer-preview-stages.png)

### Animation Timeline & Visual States
![FerroUI Designer Animation Timeline](media/showcase/designer-animation.png)

## Quick start

1. In desktop VS Code 1.102 or newer, install the platform-specific **FerroUI Designer** VSIX for your workspace host (bundles `ferroui-xaml-lsp` and `ferroui-designer-preview`). Install [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer) for Rust language features.
2. Open a folder containing a FerroUI project or a standalone `.xaml` view (for example [DesignWorkflows.xaml](../../docs/designer/samples/DesignWorkflows.xaml)). In **untrusted workspaces**, declarative XAML syntax highlighting, language configuration, XAML/RSX snippets, and JSON schemas (`*.ferroui-scenario.json`, `*.ferroui-handoff.json`, `*.ferrostages`) remain active in limited mode; trust the workspace to enable native preview, LSP, MCP, collaboration, and Cargo tasks.
3. Open a `.xaml` file or a `.rs` file containing `rsx!` and run **FerroUI: Open Designer** from the editor toolbar or Command Palette.
4. Use **Select** mode to pick, drag, resize, align, and edit controls in **Properties**, **Outline**, **Toolbox**, **Styles & Themes**, **Resources**, and **Timeline**. Switch to **Interact** to test live input, focus order, and behaviors.

## Core capabilities

- **Native Design Canvas**: Real FerroUI rendering for XAML and mapped `rsx!`, with Select/Interact modes, canvas guides, grid/object snapping, spacing handles, measured Grid track/cell editors, panel conversion, wrap/unwrap, focus order overlay, and full single-step Undo/Redo.
- **XAML Language Service (`ferroui-xaml-lsp`)**: Syntax highlighting for XAML markup extensions, attached properties, directives, and color literals; XAML and `rsx!` code snippets; schema-aware completion, live diagnostics, formatting, linked tag editing, binding type inlay hints, Go to Definition into Rust, and reviewed multi-file refactorings (extract resource dictionary, move XAML/asset files, rename resources/registered properties/types).
- **RSX & Bidirectional Projection**: Inline RSX property editing, completion, hover, inlay hints, and static XAML/RSX alternate-source tabs.
- **Motion & Visual States**: Dockable **Timeline** panel with keyframe recording, easing presets & cubic Bézier handles, value/velocity curves, clip comparison & sequencing, property transitions, and XAML/Rust visual state authoring.
- **Stages & Prototyping**: Side-by-side responsive/theme/locale/state comparison cards, breakpoint inspection, variant matrices, PNG export, and interactive navigation/overlay prototypes.
- **App Preview & Live App**: Render custom app controls, themes, and fixtures in **App-Hosted Design**, or run and hot reload apps with **Live App** visual/logical/accessibility inspection, value tracing, UI profiling, and debugging on desktop, browser, Android, and iOS.
- **Scenarios, Tokens, Handoff & Collaboration**: Visual baseline review against Git, design token import/export, design handoff review, and authenticated XAML collaboration rooms.
- **Editor MCP Integration**: Built-in `ferroui.mcp` server definition provider exposing design, preview, staging, timeline, project setup, and runtime tools to MCP-compatible clients.

## Build a platform VSIX

From the repository root, build both native helpers and package the extension for the current host (`darwin-arm64`, `linux-x64`, `linux-arm64`, or `win32-x64`):

```sh
cargo build --locked --profile dist-unwind -p ferroui-designer-language -p ferroui-designer-preview
cd editors/vscode
npm ci
npm run package:platform -- ../../target/dist-unwind ferroui-designer.vsix
```

Install `ferroui-designer.vsix` via **Extensions: Install from VSIX…**. See [docs/release.md](../../docs/release.md) for release verification and checksum details.

## Develop from source

```sh
cargo build --locked -p ferroui-designer-language -p ferroui-designer-preview
cd editors/vscode
npm ci
npm run build
```

Set `ferroui.languageServer.path` and `ferroui.preview.path` in VS Code settings to the built binaries (or place them on `PATH`), then launch an extension development host with `code --extensionDevelopmentPath="$PWD"` or run `npm test`.

## Requirements & configuration

- **VS Code**: Desktop 1.102 or newer. Supports **limited mode** in untrusted workspaces (XAML syntax grammar, language configuration, XAML/RSX snippets, and JSON schemas stay active; native helpers, MCP, collaboration, and Cargo tasks stay paused until the workspace is trusted).
- **Key settings**:
  - `ferroui.languageServer.path` / `ferroui.preview.path`: Override bundled helper executables (trusted workspaces only).
  - `ferroui.types`: Schema-validated custom XAML type and property metadata overrides for `ferroui-xaml-lsp`.
  - `ferroui.rsx.inlayHints`: Toggle type hints for mapped RSX literal fields.
  - `ferroui.hotReload.targets` / `ferroui.hostedPreview.assembly`: Configure Cargo targets and markup assemblies for hot reload and App Preview (trusted workspaces only).
- **Troubleshooting**: Run **FerroUI: Check Extension Health** to verify workspace trust/mode, native helpers, Cargo, and `rust-analyzer`, or click the **FerroUI XAML** status bar item / run **FerroUI: Show XAML Language Server Output** / **FerroUI: Show Designer Output**.

For full workflows, shortcuts, preview modes, and MCP reference, read the [VS Code user guides](../../docs/designer/vscode/README.md).
