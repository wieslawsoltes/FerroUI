# Known warnings: application frameworks, tools and remaining framework crates

Part of the warning-free builds epic (#2052), ticket #2055. This file lists the compiler warnings
in the crates of #2055 that are left in the code on purpose because a fix could affect
performance (hot paths, the layout of hot types, inlining). The CI gate (#2051) reads it as the
list of known exceptions of these crates. Each entry gives the place and the lint, why a fix could
affect performance, and what a fix would need.

The crates: the Reactive, ReactiveUI, DynamicData, Splat and DependencyInjection crates; Dialogs,
`src/Behaviors/**`, `src/Dock/**`, `src/TreeDataGrid/**`, Edit, Edit.Core, TextMate,
TextMate.Grammars, Svg, LiveCharts, AnimatedVisuals, `FerroUI.Fonts.*`, `src/ProTranslate/**`,
`src/StaticViewLocator/**`; Diagnostics, DevTools, Inspect, HotReload, HotPatch, Mcp, the Designer
crates, DesignerSupport, `src/tools/**`; CApi, MicroCom, OspreyNative, Remote.Protocol; Desktop,
the `FerroUI` facade, View.Macros and Ident.Macros.

## Exceptions

None. Every warning these crates printed was an unused import, test-only code or a function used
by tests only; none of the fixes changes the code that a non-test build compiles.

## Not in these crates

| Location | Lint | Why it is left | What a fix needs |
|---|---|---|---|
| `Cargo.toml:511` | `cargo::unused_workspace_dependencies` (`ferroui-controls-virtual-image`) | Workspace member declared in `[workspace.dependencies]` for downstream samples and feature integrations (#2352). | Reference via `.workspace = true` from a consumer or drop from `[workspace.dependencies]`. |
| `Cargo.toml:561` | `cargo::unused_workspace_dependencies` (`ferroui-resources-web`) | Workspace member declared in `[workspace.dependencies]` for downstream web-resource integrations (#2361). | Reference via `.workspace = true` from a consumer or drop from `[workspace.dependencies]`. |
| `Cargo.toml:598` | `cargo::unused_workspace_dependencies` (`ferroui-skia-svg`) | A published crate has its entry in `[workspace.dependencies]` ([release.md](../release.md)), and `scripts/apps/sync-workspace.py` copies the table to applications outside of this repository. | Reference via `.workspace = true` from a consumer or drop from `[workspace.dependencies]`. |

- `package.homepage is redundant with package.repository` (`cargo::redundant_homepage`), printed
  once for each crate that inherits `homepage.workspace = true`: the workspace manifest sets
  `homepage` to the repository address. The fix is one line in the root `Cargo.toml`, outside the
  crates of this ticket.
