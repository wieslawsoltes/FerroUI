---
title: "Design a FerroUI view in VS Code"
description: "Install the extension, open an XAML or Rust view, and choose the preview, animation, or runtime tools for your task."
---

Use FerroUI Designer to edit a view alongside a native preview of its unsaved source. Open an XAML file or a Rust file containing `rsx!`. The designer, Timeline, and editing views follow the active design or its source editor.

## Install and open a view

Use desktop VS Code 1.102 or newer and a FerroUI Designer VSIX that matches the workspace host’s operating system and architecture. The package includes the XAML language server and native preview helper. Install rust-analyzer for Cargo and Rust language features. [rust-analyzer on the Marketplace](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)

- To use a CI build, open the **Visual designer** run for the source you want. Download the matching `ferroui-vsix-<OS>-<architecture>` artifact from **Artifacts** and extract `ferroui-designer.vsix`. The workflow uploads these artifacts when the installed VSIX build is enabled. [Visual designer workflow](https://github.com/wieslawsoltes/FerroUI/actions/workflows/designer.yml)
- For a tagged toolkit release, use the matching VSIX from its **Assets** list. Release packages include SHA-256 files and use the minimum and current stable VS Code smoke tests. Choose a package for your workspace host, including the SSH machine for a remote workspace. [FerroUI releases](https://github.com/wieslawsoltes/FerroUI/releases) · [Release targets and verification](../../release.md)
- To make a package for your own host, build the helpers and package the extension from the same checkout. [Build a VSIX](../../../editors/vscode/README.md#build-a-platform-vsix)

For tagged releases, the GitHub release and its VSIX asset names identify the FerroUI toolkit version. The **Extensions** view shows the independent FerroUI Designer version. To upgrade a VSIX install, download the new package for your workspace host and choose **Install from VSIX** again. [VS Code extension installation](https://code.visualstudio.com/docs/configure/extensions/extension-marketplace#_install-from-a-vsix)

1. In the VS Code window where you will use FerroUI, run **Extensions: Install from VSIX** and choose the platform package.
2. Open a trusted folder containing a FerroUI project or a loose view. To try the designer without building a project, open the XAML sample in a FerroUI checkout or save a copy of it in your folder. [DesignWorkflows.xaml](../samples/DesignWorkflows.xaml)
3. Run **FerroUI: Open Designer** from the editor toolbar or Command Palette. VS Code opens **Design** beside the source. If a Rust file contains several `rsx!` invocations, place the caret inside one before opening Design or select it from the designer’s RSX picker.
4. In **Select** mode, click **Save preferences** in the sample. Run **FerroUI: Show Properties** and change the button’s **Content** from **Save preferences** to **Save changes**. The canvas and unsaved XAML buffer update. Undo in the source editor to restore the previous text.
5. To add a control, select the sample’s button and run **FerroUI: Show Toolbox**. Use Tab to focus a Toolbox item, then press Shift+Enter to review placements before, inside, or after the selection. You can also drag from Toolbox onto a canvas landing hint. Choose **Interact** to use or scroll the native controls. [Place controls with the keyboard](authoring.md#place-or-move-controls-without-dragging)

To try the same authoring workflow in Rust, open the RSX sample from the FerroUI checkout or create a project with **FerroUI: New Project**. [RSX views](../../../editors/vscode/test/fixtures/views.rs) · [Create an XAML or RSX app](authoring.md#start-a-ferroui-project)

## Choose a preview

| What you need | Command |
| --- | --- |
| Edit the unsaved XAML or mapped Rust view and try it with the designer’s native controls | [**Open Designer**](authoring.md#use-the-native-design-preview) |
| Compare sizes, themes, breakpoints, visual states, or fixtures side by side | [**Open Preview Stages**](motion.md#compare-design-data-and-environments) |
| Mount a view using your app’s registered types, services, and fixture data | [**Open App-Hosted Design**](runtime.md#render-with-your-app-in-app-preview) |
| Inspect or interact with windows in a managed or attached app session | [**Open Live App**](runtime.md#inspect-the-actual-window-in-live-app) |
| Compare measured layout and effective property origins for one authored control | [**Compare Layout**](runtime.md#compare-layout-across-previews) |

Use **Run with Hot Reload** to launch a managed Cargo app and see eligible XAML and Rust changes apply as you save. [Hot reload and debug](runtime.md#hot-reload-and-debug-the-running-application)

## Open a remote workspace

1. Connect to the workspace from desktop VS Code with **Remote–SSH**. Open the project folder on the remote machine and install FerroUI from VSIX in that window. Choose the remote machine’s platform and architecture, such as `linux-arm64` for an ARM64 Linux host. The Extensions view lists FerroUI under the SSH host. [VS Code Remote–SSH](https://code.visualstudio.com/docs/remote/ssh)
2. Open an XAML or Rust view and run **FerroUI: Open Designer**. The language server and native preview helper run on the workspace host. The desktop window shows the source, diagnostics, and rendered frames.
3. If you supply your own helpers or Cargo, use **Preferences: Open Remote Settings (JSON)**. Set `ferroui.languageServer.path`, `ferroui.preview.path`, or `ferroui.hotReload.cargoPath` to absolute executable paths on the workspace host.

Build and run Cargo targets from the connected window. Install your Rust debug adapter on the SSH host when you want to debug there. Live App and the editor's MCP server connect to application inspectors on that same host. [Run and inspect a view](runtime.md) · [Run app tools through the editor MCP server](reference.md#run-app-tools-through-the-editor-mcp-server)

![Rust source and its native FerroUI design preview in a VS Code Remote–SSH window](../images/vscode-remote-rsx.png)

## Choose the tools for your task

| Task | Where to work |
| --- | --- |
| Create a runnable XAML or RSX app and check the active Rust toolchain | [Start a FerroUI project](authoring.md#start-a-ferroui-project) |
| Find a project view, edit source and layout, configure columns and behaviors, or work with bindings and resources | [Author views and components](authoring.md) |
| Select several controls or move through their hierarchy | [Select controls with a marquee](authoring.md#select-controls-with-a-marquee) · [Navigate related controls](authoring.md#navigate-the-related-controls) |
| Set application visibility or change sibling drawing order | [Author layer visibility and stacking](authoring.md#author-layer-visibility-and-stacking) |
| See where a drag or keyboard placement will land | [Review the drop destination](authoring.md#review-the-drop-destination) |
| Group consecutive controls inside a new container | [Wrap selected controls](authoring.md#wrap-selected-controls) |
| Review a direction change, switch panel type, or remove a wrapper while preserving measured Canvas positions | [Review flow direction](authoring.md#review-flow-direction) · [Convert a panel type](authoring.md#convert-a-panel-type) · [Unwrap a container](authoring.md#unwrap-a-container) |
| Preview exact gaps, align or distribute Canvas controls, or match their sizes | [Set equal gaps](authoring.md#space-selected-canvas-controls-evenly) · [Align or distribute controls](authoring.md#align-or-distribute-canvas-controls) · [Match control sizes](authoring.md#match-canvas-control-sizes) |
| Preview an exact visual gap across a stack | [Set equal gaps in a StackPanel](authoring.md#space-selected-stackpanel-controls-evenly) |
| Change an authored label without leaving the canvas | [Edit text directly on the canvas](authoring.md#edit-text-directly-on-the-canvas) |
| Size a control to its content or available space, or set min and max limits | [Set responsive control sizing](authoring.md#set-responsive-control-sizing) |
| Configure wrap item sizes, flex wrapping, alignment, or item growth | [Set panel flow and alignment](authoring.md#set-panel-flow-and-alignment) |
| Dock a child or set the DockPanel’s fill and spacing | [Dock a child to an edge](authoring.md#dock-a-child-to-an-edge) |
| Measure overflow and the visible interval in a scroll view | [Inspect a scroll region](authoring.md#inspect-a-scroll-region) |
| Resize or reorder Grid tracks, set several lengths, or move a child across cells | [Edit Grid tracks](authoring.md#edit-grid-tracks-on-the-canvas) · [Set several track lengths](authoring.md#set-several-grid-track-lengths-together) · [Reorder Grid tracks](authoring.md#reorder-grid-tracks) · [Edit a Grid cell range](authoring.md#move-or-resize-a-grid-cell-range) |
| Edit an item, cell, or control template and share an inline template | [Edit item and cell templates](authoring.md#edit-item-and-cell-templates) · [Extract a reusable template](authoring.md#extract-an-inline-template-for-reuse) · [Edit a control template](authoring.md#edit-a-control-template) |
| Compare a template with several sample sizes, fixtures, or states | [Compare a template in Stages](motion.md#compare-an-xaml-template-in-stages) |
| Map external components, exchange assets, and convert design tokens | [Review design handoff](authoring.md#review-design-handoff) |
| Compose XAML styles and compare Light, Dark, and High contrast colors | [Edit styles, control themes, and palettes](styles.md) |
| Edit a clip or state transition, compare variants, or play a prototype | [Animate and preview variations](motion.md) |
| Inspect responsive rules, edit thresholds or XAML state overrides, and compare native layouts around a boundary | [Inspect and compare responsive breakpoints](motion.md#inspect-and-compare-responsive-breakpoints) |
| Preview with the app’s types and data, inspect a running window, or hot reload | [Run and inspect a view](runtime.md) |
| Run several Cargo targets and open a Live App editor for each | [Run several app sessions](runtime.md#run-several-app-sessions) |
| Launch, inspect, or debug a mobile app | [iOS Simulator](runtime.md#run-an-app-on-an-ios-simulator) · [iPhone and iPad](runtime.md#run-an-app-on-an-iphone-or-ipad) · [Android](runtime.md#run-or-attach-an-android-app) · [Android Rust debugging](runtime.md#debug-rust-on-android) |
| Launch or attach a Chromium debug tab with a FerroUI WebAssembly app | [Browser Live App](runtime.md#run-or-attach-a-browser-app) |
| Verify interaction and accessibility, compare baseline images, or run a CI suite | [Test UI and review visual changes](testing.md) |
| Share XAML with a Studio or VS Code collaborator and review changes in the editor | [Share and review XAML in a room](collaboration.md) |
| Set up MCP, find a command, or configure the workspace | [Use agents and configure the extension](reference.md) |

The canvas toolbar and its **More designer actions** menu open the workbench views. You can also run their **FerroUI** commands from the Command Palette. Drag a view’s title or use **View: Move View** to place Toolbox, Outline, Properties, Events, Behaviors, Resources, and Assets where you use them. **FerroUI Timeline** opens in the VS Code Panel, below the editor groups in the default workbench layout. Drag the Panel divider to size it or use **Maximize Panel**. [VS Code custom layout](https://code.visualstudio.com/docs/configure/custom-layout)

When a design changes, the last accepted frame stays visible until the replacement is ready. Source-backed actions resume when the current frame has rendered.

## If the designer does not open

| Symptom | What to check |
| --- | --- |
| FerroUI commands are unavailable | Use desktop VS Code and a trusted folder on a supported workspace host. Open an XAML file or a Rust file that contains `rsx!`. Check that **FerroUI Designer** is enabled in the Extensions view. |
| XAML has no completion or diagnostics | Select **FerroUI XAML** as the file’s language mode. Check that the native language server matches the workspace host, then run **FerroUI: Restart XAML Language Server**. |
| The renderer fails to start | Check the platform package or set `ferroui.preview.path` to the native executable from the matching checkout. |
| A layout action or policy is missing | Select an eligible authored control in **Select** mode and wait for the current frame to render. Use the native preview helper bundled with your VSIX, or set `ferroui.preview.path` to a helper built from the same revision. [Layout actions](authoring.md#wrap-selected-controls) |
| FerroUI completion or hover is missing inside `rsx!` | Check the **FerroUI Designer** output. Once the preview helper is available, invoke completion or hover again in the same Rust buffer. |
| The canvas shows an earlier image | Correct the source or a referenced file. The designer retains its last accepted frame while the current buffer is invalid. Source-backed actions become available after the current text renders. |
| A type, relative include, or binding path is unknown | Keep the file in its authored folder and build the owning project’s schema. Use [App Preview](runtime.md#render-with-your-app-in-app-preview) for types and loaders supplied at application startup. |
| A Rust preview omits part of the view | Open the preview message to find expressions or dynamic children that require compiled Rust. Use the actual view in an [app-hosted fixture](runtime.md#render-with-your-app-in-app-preview). |

See the native workbench guide for Studio’s standalone workflow. [Designer Studio in this checkout](../README.md) · [FerroUI documentation](https://ferroui.com/docs/next/tools/designer/)
