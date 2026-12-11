# Changelog

All notable changes to the FerroUI Designer VS Code extension are documented in this file.

## [0.7.0]

### Added

- Native XAML and RSX visual designer with synchronized Outline, Properties, Toolbox, Events, Resources, Styles & Themes, Assets, Design Data, Columns, Behaviors, Studio, and Library views.
- Multi-view **Stages** board with responsive breakpoint inspection, variant comparisons, and interactive prototyping.
- **Animation Timeline** panel with keyframe editing, value/velocity curves, property transitions, clip sequencing, and live recording.
- **App-Hosted Design (App Preview)** and **Live App** runtime inspection with hot reload across desktop, browser (WASM), Android, and iOS targets.
- Built-in XAML Language Server (`ferroui-xaml-lsp`) with FerroUI XAML TextMate grammar (markup extensions, attached properties, directives, hex colors), XAML & `rsx!` snippets, completion, diagnostics, formatting, Go to Definition, cross-file refactoring, and status bar diagnostics.
- JSON Schema validation for `*.ferroui-handoff.json` and `*.ferroui-scenario.json`, plus a **Get Started with FerroUI Designer** walkthrough.
- **FerroUI: Check Extension Health**, **FerroUI: Show XAML Language Server Output**, and **FerroUI: Show Designer Output** commands, plus actionable notifications when helper executables cannot be started.
- Native **Model Context Protocol (MCP)** server provider for AI-assisted design, inspection, and scenario review workflows.
- Multi-user XAML collaboration rooms, design token import/export, design handoff review, and scenario baseline verification.
- Platform-specific VSIX packaging with bundled native helpers (`darwin-arm64`, `linux-x64`, `linux-arm64`, `win32-x64`), extension icon, and minified production bundles.
