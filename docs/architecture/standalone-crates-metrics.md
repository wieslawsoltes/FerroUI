# Standalone Crates: Build-Time, Dependency-Graph, and Binary-Size Metrics (Epic #1775)

This document records measured dependency counts, clean `--release` build wall times, and release binary sizes for FerroUI's decoupled Layer 0–3 standalone crates and standalone samples compared against the smallest full-framework FerroUI desktop baseline (`samples/HelloWorld` using the same pure-Rust Vello CPU backend).

## Test Environment & Methodology

- **Host target:** `x86_64-unknown-linux-gnu` (Linux VM, `CARGO_INCREMENTAL=0`, `cargo build --release`).
- **Clean-build isolation:** Each crate/sample was built into its own fresh empty `CARGO_TARGET_DIR` and timed end-to-end with wall-clock monotonic time (`time.monotonic()`).
- **Binary sizes:** Measured directly from `release/<bin>` (unstripped) and after `strip` (stripped).
- **Dependency counts:** Measured via `cargo tree -e normal,build --prefix none --format '{p}'` (unique package names across normal and build dependencies).
- **Baseline:** `hello-world --no-default-features --features vello` (`samples/HelloWorld`, the smallest full FerroUI desktop application with XAML + `ferroui-base` + `ferroui-controls` + `ferroui-themes-winui` + `ferroui-desktop` + Vello CPU).

## Summary Comparison

| Target / Sample | Total Crates (`normal,build`) | FerroUI Workspace Crates | Clean `--release` Wall Time | vs. Full FerroUI Time | Unstripped Binary | Stripped Binary | vs. Full FerroUI Size |
|---|---:|---:|---:|---:|---:|---:|---:|
| **`hello-world` (`vello` baseline)** | 182 | 36 | **480.50 s** | 1.00× (baseline) | 37.22 MiB (39,025,752 B) | **23.44 MiB** (24,582,312 B) | baseline |
| **`ferroui-geometry`** (default) | **1** | **1** | **1.81 s** | **265× faster** (-99.6%) | library | library | — |
| **`ferroui-window`** (`headless`) | 55 | 10 | **70.70 s** | **6.80× faster** (-85.3%) | library | library | — |
| **`ferroui-window`** (`wayland`, zero X11) | 116 | 15 | **99.08 s** | **4.85× faster** (-79.4%) | library | library | — |
| **`ferroui-window`** (`x11`) | 94 | 15 | — | — | library | library | — |
| **`ferroui-render`** (`vello-cpu,harfbuzz`) | 116 | 11 | — | — | library | library | — |
| **`standalone-headless-png`** | 117 | 12 | **146.69 s** | **3.28× faster** (-69.5%) | 7.31 MiB (7,668,416 B) | **5.90 MiB** (6,189,448 B) | **-74.8%** |
| **`standalone-canvas-2d`** | 171 | 21 | **254.45 s** | **1.89× faster** (-47.0%) | 17.42 MiB (18,265,232 B) | **13.01 MiB** (13,643,272 B) | **-44.5%** |
| **`standalone-window-wgpu`** | 161 | 18 | **401.49 s** | **1.20× faster** (-16.4%) | 16.63 MiB (17,439,944 B) | **12.38 MiB** (12,979,888 B) | **-47.2%** |

> **Notes:**
> - `standalone-headless-png` ships a complete pure-Rust 2D vector + HarfBuzz text + PNG renderer with **zero windowing backend**, **zero `ferroui-base`**, and **zero `ferroui-controls`** in **5.90 MiB stripped** (a **74.8%** size reduction and **3.28×** faster clean build than `hello-world`).
> - `standalone-canvas-2d` ships both native Linux Wayland + X11 + headless windowing (`ferroui-window`) and Vello CPU + HarfBuzz 2D rendering (`ferroui-render`) in **13.01 MiB stripped** (**-44.5%** size, **1.89×** faster clean build).
> - `standalone-window-wgpu` embeds `wgpu 30` + `naga` (accounting for the majority of its 401.49 s build time) with **zero FerroUI renderer** and **zero UI framework crates**, producing a **12.38 MiB stripped** binary (**-47.2%** smaller than `hello-world`).
> - `ferroui-window --no-default-features --features wayland` compiles with **zero X11 crates** (`ferroui-x11` absent from the dependency graph) in **99.08 s** (**-79.4%** vs full FerroUI).
> - Standalone compositor and host C ABI crates added in PR #2524 (`x86_64-unknown-linux-gnu`, default features): `ferroui-compositor` depends on **53** normal crates with zero UI or windowing dependencies; `ferroui-host-capi` depends on **121** normal crates and produces a **5.50 MiB stripped** (`5,765,872 B`; `7.24 MiB` / `7,592,848 B` unstripped) shared library (`libferroui_host_capi.so`, **-76.5%** vs `hello-world`, 97 s `--release` build).

## Enforced CI Dependency-Isolation Gates

All isolation invariants from Epic #1775 (ADR-1) and the standalone compositor/host follow-up (PR #2524) are permanently enforced in `.github/workflows/ci.yml`:

- `python3 scripts/ci/check-standalone-crate-isolation.py`: inspects `cargo metadata` across all **39 Layer 0–3 standalone crates** (including `ferroui-compositor` and `ferroui-host-capi`) and **3 standalone samples**, verifying zero direct or transitive normal/build dependencies (including `optional = true`) on `ferroui-base`, `ferroui-controls`, `ferroui-dialogs`, `ferroui-printing`, `ferroui-themes-*`, `ferroui-mcp`, or `ferroui-view`, plus renderer-free windowing crates and X11-free Wayland.
- `python3 scripts/ci/check_standalone_deps.py`: verifies **60 resolved `cargo tree` boundary invariants** across feature combinations and multi-target (`--target all`) configurations.
- `scripts/release/crates.py check` & `scripts/release/publish.sh --dry-run --no-verify`: verifies all **205 published workspace crates** remain cleanly packageable with aligned version pins and metadata.
- Standalone sample headless smoke runs in `.github/workflows/ci.yml` execute `standalone-headless-png`, `standalone-canvas-2d --headless`, and `standalone-window-wgpu --headless` on every Linux CI run so runtime regressions in `ferroui-window` and `ferroui-render` are caught continuously.

## Post-Epic Layering Notes

### `ferroui-uwp` (`src/Windows/FerroUI.Uwp`, PR #2577)

`ferroui-uwp` implements FerroUI's UWP `CoreWindow` / `CoreApplication` host (DXGI swap chain via ANGLE, gamepad input, WinRT text input / OSK) and is currently kept unpublished (`publish = false`) during initial Xbox console validation. Because it was authored as a full application host that directly binds `ferroui-base` and `ferroui-controls` (alongside `ferroui-win32`), it is intentionally classified as a Layer 4 UI host crate rather than a Layer 2 standalone windowing crate. Before `ferroui-uwp` is promoted to a published crate, it should follow the ADR-1 split used by the desktop and mobile backends: keep pure `CoreWindow` / `CoreDispatcher` / `raw-window-handle` / ANGLE swap-chain hosting in `ferroui-uwp` (depending only on Layer 0–1 contracts and `ferroui-win32` / `ferroui-microcom`) and move `AppBuilder` / UI integration adapters into `ferroui-platform-integration`.

## Reproducing These Measurements

```bash
# Verify isolation invariants
python3 scripts/ci/check-standalone-crate-isolation.py
python3 scripts/ci/check_standalone_deps.py

# Run the standalone samples (headless/smoke mode works without a display server)
cargo run -p standalone-headless-png -- --out target/standalone-headless-output.png
cargo run -p standalone-canvas-2d -- --headless
cargo run -p standalone-window-wgpu -- --headless

# Clean release build timing example
CARGO_TARGET_DIR=/tmp/bench-png CARGO_INCREMENTAL=0 \
  /usr/bin/time -f "%e s" cargo build --release -p standalone-headless-png
strip -o /tmp/bench-png/release/standalone-headless-png.stripped \
  /tmp/bench-png/release/standalone-headless-png
ls -lh /tmp/bench-png/release/standalone-headless-png*
```
