# Modular Skia Crate Split (#2423)

This document describes the modular split of FerroUI's Skia rendering backend across
`#2423`, `#2401`, and `#2413`.

## 1. Crate Architecture (Acyclic DAG)

`ferroui-skia` is now split into four focused crates plus a backwards-compatible meta
facade so applications and platforms only compile and link the Skia backend they need:

```
                   ferroui-skia (meta facade, SemVer-compatible)
                  /          |              |              \
                 v           v              v               v
   ferroui-skia-graphite  ferroui-skia-dawn  ferroui-skia-ganesh
           |                 /      \              |
           |   +------------+        |             |
           v   v                     v             v
     ferroui-skia-core (raster, text, geometry, bitmaps, ISkiaGpuFactory)
```

- **`ferroui-skia-core`** (`src/Skia/FerroUI.Skia.Core`):
  Raster rendering, Skia text/font management, geometries, bitmaps, `DrawingContextImpl`,
  `PlatformRenderInterface`, `SkiaOptions`, `SkiaContext`, and backend-neutral GPU traits
  (`ISkiaGpu`, `ISkiaGrContext`, `ISkiaGpuFactory`).
  Carries **zero** direct `skia-bindings` dependency, **zero** platform GPU crates
  (`ferroui-opengl`, `ferroui-metal`, `ferroui-vulkan`, `ferroui-dawn`), and **zero** GPU
  features on `skia-safe` (CPU raster only).
- **`ferroui-skia-graphite`** (`src/Skia/FerroUI.Skia.Graphite`):
  Core Skia Graphite runtime (`GraphiteGrContext`, `GraphitePrewarmContext`, `.fpr`
  pipeline precompilation, pipelined multi-band frame layers via the open
  `IPipelinedLayerTexture` trait) plus opt-in `metal` (`GraphiteMetalSkiaGpu`,
  `MetalLayerTexture`, `.fmz` precompiled shader libraries, Metal 3D executor) and
  `vulkan` (`GraphiteVulkanSkiaGpu`, `VulkanLayerTexture`, Vulkan 3D executor) drivers.
  Exposes `SkiaGraphiteApplicationExtensions::use_skia_graphite()`.
- **`ferroui-skia-dawn`** (`src/Skia/FerroUI.Skia.Dawn`):
  Skia Graphite on Google Dawn / WebGPU (`GraphiteDawnSkiaGpu`, `DawnLayerTexture` with
  GPU command-buffer retention, `GraphiteDawnExternalObjectsFeature`, yielding native Dawn
  and non-yielding browser `emdawnwebgpu` paths, lock-free `native_queue_wait_idle`).
  Exposes `SkiaDawnApplicationExtensions::use_skia_dawn()`.
  Remains compatible with published `skia-bindings = "=0.153.3"` on crates.io by declaring
  Dawn FFI shims directly and activating native Dawn compilation via `FERROUI_SKIA_DAWN=1`
  (never requiring a `"skia-bindings/dawn"` feature in `Cargo.toml`).
- **`ferroui-skia-ganesh`** (`src/Skia/FerroUI.Skia.Ganesh`):
  `GaneshGrContext` plus opt-in `gl` (`GlSkiaGpu`, OpenGL/GLES/ANGLE/WebGL2 + GL 3D
  executor), `vulkan` (`VulkanSkiaGpu`, Vulkan + DMA-BUF + Vulkan 3D executor), and `metal`
  (`GaneshMetalSkiaGpu` on Apple targets).
  Exposes `SkiaGaneshApplicationExtensions::use_skia_ganesh()`.
- **`ferroui-skia`** (`src/Skia/FerroUI.Skia`):
  Thin backwards-compatible meta facade re-exporting the entire public `ferroui_skia`
  surface, `PlatformRenderInterface`, `SkiaPlatform`, and `SkiaApplicationExtensions`
  with zero breaking API or C ABI changes.

## 2. Dynamic GPU Factory Registration & Multi-Backend Composition

`ferroui-skia-core` decouples `PlatformRenderInterface` from concrete GPU driver types via
`ferroui_skia_core::gpu::ISkiaGpuFactory`:

- Driver crates register their factories with priority ordering (`GraphiteDawnGpuFactory`
  = 300, `GraphiteMetalGpuFactory` / `GraphiteVulkanGpuFactory` = 200,
  `Ganesh*GpuFactory` = 100) via `register_factories()` or `use_skia_{graphite,dawn,ganesh}()`.
- `ferroui-skia` automatically registers every compiled driver factory on first
  `PlatformRenderInterface::new` / `SkiaPlatform::initialize` call, preserving exact
  backwards compatibility for existing applications, benchmarks, and tests.
- `PlatformRenderInterface::with_gpu_factories(...)` lets tests and custom hosts supply an
  explicit factory list without mutating process-wide state.
- Applications can compose multiple drivers in the same binary (for example Graphite Dawn
  with automatic fallback to Graphite Metal, Graphite Vulkan, or Ganesh OpenGL/Vulkan).

## 3. Eliminating `RUSTFLAGS="--cfg ferro_skia_apple_ganesh"`

Previously, selecting Ganesh on macOS or iOS required passing
`RUSTFLAGS="--cfg ferro_skia_apple_ganesh"` because Graphite Metal and Ganesh Metal shared
the same crate and types (`SkiaMetalGpu`).

With the crate split:

- `GraphiteMetalSkiaGpu` lives in `ferroui-skia-graphite` (`features = ["metal"]`).
- `GaneshMetalSkiaGpu` lives in `ferroui-skia-ganesh` (`features = ["gl", "metal"]`).
- Applications targeting Ganesh on Apple platforms can depend directly on
  `ferroui-skia-ganesh` (with `features = ["gl", "metal"]`) and call `use_skia_ganesh()`
  with zero `RUSTFLAGS` and prebuilt `skia-bindings` archive support.
- The legacy `ferro_skia_apple_ganesh` cfg and opt-in `ganesh-apple` Cargo feature remain
  supported on `ferroui-skia` and `ferroui-skia-capi` for backwards compatibility.

## 4. Platform Defaults & Prebuilt Binary Compatibility

`ferroui-skia` keeps target-specific default driver crates aligned with published prebuilt
`skia-bindings = "=0.153.3"` archives:

| Target | Default `ferroui-skia` driver | `skia-bindings` GPU features |
| --- | --- | --- |
| macOS / iOS (default) | `ferroui-skia-graphite` (`metal`) | `graphite`, `metal` |
| Linux | `ferroui-skia-ganesh` (`gl`, `vulkan`) | `ganesh`, `gl`, `vulkan` |
| Windows | `ferroui-skia-ganesh` (`gl`) | `ganesh`, `gl` |
| Android | `ferroui-skia-ganesh` (`gl`) | `ganesh`, `gl` |
| Browser (`wasm32-unknown-emscripten`) | `ferroui-skia-ganesh` (`gl`) | `ganesh`, `gl` |

Software-only raster hosts can depend directly on `ferroui-skia-core` and avoid compiling
or linking any GPU Skia backend altogether.
