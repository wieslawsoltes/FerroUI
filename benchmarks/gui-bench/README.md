# FerroUI `gui-bench` Benchmark Suite

Cross-platform, all-backend implementation of the [`huacnlee/gui-bench`](https://huacnlee.github.io/gui-bench/) benchmark specification (`1280×800`, `app` and `list` scenarios) for FerroUI.

## Fidelity to `huacnlee/gui-bench`

- Follows `huacnlee/gui-bench`'s shared specification (`apps/shared/dashboard.rs`) and `IDIOMS.md`:
  - **`app` (Analytics Workbench, non-virtualized)**: constructs all `--rows` real order rows (e.g., `30` = 558 elements, `300` = 3,528, `1,000` = 11,228, `3,000` = 33,228) and all `--rows` real message cards using native FerroUI controls (`Border`, `StackPanel`, `Grid`, `Canvas`, `ScrollViewer`, `TextBlock`, `TextBox`, `CheckBox`, `ToggleSwitch`, `Button`) with zero app-side virtualization or culling.
  - **`list` (Virtual List)**: renders `10,000` or `1,000,000` rows through FerroUI's native `ListBox` + `VirtualizingStackPanel` with an `IRecyclingDataTemplate` (`OrderRowTemplate`) that rebinds recycled row controls in-place.
  - Verifies all `APP_CHECKS` (9 pixels) and `LIST_CHECKS` (4 pixels) plus `idle_frames == 0`.

## Backends & Platforms

| Feature flag | Backend (`--backend` / `FERROUI_RENDERER`) | Platforms |
|---|---|---|
| `skia` *(default)* | `skia` (Metal / Vulkan / OpenGL / Software raster) | macOS, Linux, Windows |
| `progpu` | `progpu` (ProGPU C++ native) | macOS, Linux, Windows |
| `progpu-rust` | `progpu-rust` (ProGPU Rust `wgpu 31`) | macOS, Linux, Windows |
| `quartz-metal` | `quartz-metal` (Apple CoreText + Metal) | macOS |
| `quartz` | `quartz` (Apple CoreGraphics/CoreText CPU) | macOS |
| `vello-gpu` | `vello-gpu` (Vello GPU compute) | macOS, Linux, Windows |
| `vello-hybrid` | `vello-hybrid` (Vello hybrid raster) | macOS, Linux, Windows |
| `vello` | `vello` (Vello CPU raster) | macOS, Linux, Windows |
| `direct2d` | `direct2d` (Windows Direct2D) | Windows |
| `all-macos` | All 5 macOS GPU backends (`skia`, `progpu`, `progpu-rust`, `quartz-metal`, `vello-gpu`) | macOS |
| `all-linux` | `skia`, `progpu`, `progpu-rust`, `vello-gpu` | Linux |
| `all-windows` | `skia`, `progpu`, `progpu-rust`, `vello-gpu` | Windows |

## Usage

### 1. Automated Cross-Backend Benchmark Mode

Build with the desired backend features (or `all-macos` / `all-linux` / `all-windows`). The manifest is a workspace of its own whose `release` profile has the settings of the framework's
`dist`, the build that ships (fat LTO, one code generation unit, no symbols):

```bash
cargo build --release --manifest-path benchmarks/gui-bench/Cargo.toml --features all-macos
```

Run a single scenario/backend with pixel verification and JSON output:

```bash
target/release/ferroui-gui-bench \
  --bench \
  --scenario app --rows 3000 \
  --backend skia --surface metal \
  --iterations 3 --verify-pixels \
  --json out/app_3000_skia.json
```

Run the full multi-backend matrix via `run.py`:

```bash
python3 benchmarks/gui-bench/run.py \
  --backends skia,progpu,progpu-rust,quartz-metal,vello-gpu \
  --surface metal \
  --app-rows 30,300,1000,3000 \
  --list-rows 10000,1000000 \
  --iterations 3 \
  --verify-pixels \
  --output out/
```

### 2. Standalone Windowed Mode (`huacnlee/gui-bench` Compatible)

Drop-in compatible with `huacnlee/gui-bench`'s CLI (`--scenario app|list --rows N`) for interactive inspection or running under Linux `fakeland`:

```bash
FERROUI_RENDERER=skia target/release/ferroui-gui-bench --scenario app --rows 3000
FERROUI_RENDERER=progpu-rust target/release/ferroui-gui-bench --scenario list --rows 1000000
```
