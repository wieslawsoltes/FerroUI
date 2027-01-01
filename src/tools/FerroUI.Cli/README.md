# ferroui-cli (`ferroui`)

Unified FerroUI developer onboarding, diagnostics, scaffolding, workspace synchronization, self-update, and MCP CLI.

- `#![forbid(unsafe_code)]`, zero GUI/Skia/C++ dependencies (runs on bare machines before compilers or SDKs are installed).
- Install via `cargo install ferroui-cli`, `cargo binstall ferroui-cli`, or prebuilt binaries from GitHub Releases.

## Subcommands

- `ferroui doctor` — Parallel environment diagnostics (`--target`, `--renderer`, `--interop`, `--cross`, `--signing`, `--json`, `--markdown`, `--copy`, `--strict`, `--fix`).
- `ferroui setup` — 6-step guided setup wizard with automatic frontend fallback (`ferroui-setup-ui` native GUI -> loopback local browser UI -> interactive terminal TUI / `--non-interactive`).
- `ferroui init` — Unified project scaffolding (`rsx`, `builders`, `xaml-mvvm`, `xaml-codebehind`, `cross-platform`, `control-lib`, remote Git URL) in `--mode crates` or `--mode submodule`.
- `ferroui add` — Add views, controls, XAML windows/styles/dictionaries, or platform targets (`browser`, `android`, `ios`).
- `ferroui sync-workspace` — Synchronize submodule workspace blocks (`Cargo.toml`) without Python.
- `ferroui update` — Hardened self-updater across `stable`/`nightly` channels with HTTPS redirect header stripping, SHA-256 + Ed25519/Minisign verification, and atomic swap.
- `ferroui config` — Manage global defaults (`get`, `set`, `list`, `path`, `reset`).
- `ferroui completions` — Generate shell completions (`bash`, `zsh`, `fish`, `powershell`).
- `ferroui mcp` — Zero-GUI stdio JSON-RPC 2.0 MCP server exposing `ferroui_doctor`, `ferroui_init`, `ferroui_config_get`, and `ferroui_setup_plan`.
