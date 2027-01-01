# ferroui-setup-core

Pure-Rust, `#![forbid(unsafe_code)]`, zero-GUI core library powering the unified `ferroui` CLI (`ferroui-cli`) and optional native GUI setup wizard (`ferroui-setup-ui`).

## Modules

- `pins` — Dynamic toolchain pin discovery (`Cargo.toml`, `scripts/browser/setup.sh`, `scripts/android/env.sh`) with compiled-in defaults matching FerroUI `main`.
- `config` — OS-native `config.toml` store with `schema_version = 1`, atomic writes, comment and unknown-key preservation, and secret-free validation.
- `env` — Mockable `ProbeEnv` abstraction (`CommandRunner`, `Fs`, `Env`) with per-command timeouts.
- `probes` — Parallel host/target/renderer/interop/cross-compile/signing diagnostic probe engine, JSON report schema, and redacted Markdown issue-report export.
- `remediation` — Typed, transactional, idempotent installer engine with dry-run previews, privilege isolation, streaming events, and post-step verification.
- `workspace_sync` — Pure-Rust workspace synchronization with exact marker parity to `scripts/apps/sync-workspace.py`.
- `scaffold` — Unified project scaffolding (`ferroui init`), item & target generators (`ferroui add`), and safe remote template ingestion.
- `crypto` — Pure-Rust SHA-256, SHA-512, BLAKE2b-512, Ed25519 / Minisign signature verification, Base64, and path-traversal-safe `.tar.gz`/`.zip` archive extractors.
- `updater` — Hardened self-updater with HTTPS-only manual redirect header stripping, cryptographic verification, downgrade protection, managed-install detection, and cross-platform atomic swap.
- `wizard` — Shared 6-step setup wizard state machine and frontend resolution (`ferroui-setup-ui` -> browser loopback UI -> terminal TUI).
- `mcp` — Strict JSON-schema MCP tool handlers (`ferroui_doctor`, `ferroui_init`, `ferroui_config_get`, `ferroui_setup_plan`).
