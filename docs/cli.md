# Unified `ferroui` CLI

The `ferroui` CLI (`ferroui-cli`, backed by `ferroui-setup-core` and optional native GUI `ferroui-setup-ui`) provides single-binary environment diagnostics, guided onboarding, project scaffolding, workspace syncing, signed self-updates, and MCP tooling.

## Architecture

- **`ferroui-setup-core`** (`src/tools/FerroUI.Setup.Core`): `#![forbid(unsafe_code)]`, zero GUI/Skia/C++ dependencies. Owns toolchain pin discovery, parallel probes, transactional remediation, atomic comment-preserving `config.toml`, scaffolding, workspace sync (`sync-workspace.py` parity), pure-Rust SHA-256 + Ed25519/Minisign self-updater, shared 6-step wizard state machine, and MCP tool handlers.
- **`ferroui-cli`** (`src/tools/FerroUI.Cli`, binary `ferroui`): `#![forbid(unsafe_code)]`, zero GUI/Skia dependencies (< 1 MB stripped in `dist`, CI gate < 5 MB). Bundles interactive terminal TUI and authenticated loopback HTTP/SSE browser setup wizard (`127.0.0.1`).
- **`ferroui-setup-ui`** (`src/tools/FerroUI.Setup.Ui`): optional native FerroUI desktop setup wizard built with `ferroui-view` (`rsx!` + signals + OS-matched theme) driving the same `ferroui-setup-core` wizard state machine.
- **`cargo-ferro`** (`src/tools/cargo-ferro`): complementary Cargo build-accelerator wrapper (`sccache` worktree-safe basedirs, split incremental compilation, feature coherence).

## Commands

- `ferroui doctor [--target <all|desktop|macos|windows|linux|ios|android|browser|headless>] [--renderer <skia|vello|vello-hybrid|vello-gpu|progpu|progpu-rust|quartz|d2d>] [--interop] [--signing] [--cross] [--check-network] [--strict] [--json] [--markdown] [--copy] [--verbose] [--fix] [--dry-run] [--yes]`
- `ferroui setup [--gui | --browser | --cli] [--target <...>] [--reset] [--non-interactive] [--dry-run] [--yes]`
- `ferroui init [name] [--dir <path>] [--template <rsx|builders|xaml-mvvm|xaml-codebehind|cross-platform|control-lib|https://...>] [--theme <fluent|winui3|material3|macos26|simple>] [--renderer <...>] [--mode <crates|submodule>] [--no-git] [--yes] [--json]`
- `ferroui add <view|control|window|user-control|templated-control|styles|resource-dictionary|target> <name>`
- `ferroui sync-workspace [--check] [--ferroui-path <path>]`
- `ferroui update [--check] [--channel <stable|nightly>] [--version <semver>] [--allow-downgrade] [--force] [--manifest-url <url>] [--json]`
- `ferroui config <get|set|list|path|reset> [--json]`
- `ferroui completions <bash|zsh|fish|powershell>`
- `ferroui mcp [--allow-write]`

## JSON Schema

`ferroui doctor --json` and the `ferroui_doctor` MCP tool conform to [cli-doctor-schema.json](cli-doctor-schema.json).
