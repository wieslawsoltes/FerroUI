# FerroUI.SkiaSharp — High-Performance Shared-Memory Skia C ABI & Avalonia.Skia Custom Draw Architecture

## 1. Overview & Design Goals

`FerroUI.SkiaSharp` provides a **100.00% API- and binary-compatible** drop-in replacement for official `SkiaSharp 3.119.4` on `.NET 11`, powered directly by **FerroUI's own Skia build** (`skia-safe = "=0.153.3"` + patched `external/rust-skia-bindings`) with **zero upstream `libSkiaSharp.so` dependency**.

It brings FerroUI's shared-memory interop architecture to Skia 2D graphics and integrates directly into `FerroUI.Avalonia`'s live Skia backend for zero-copy `DrawingContext.Custom(ICustomDrawOperation)` + `ISkiaSharpApiLeaseFeature` rendering:

1. **Zero Upstream `libSkiaSharp`:** Ships as `FerroUI.SkiaSharp` + `FerroUI.SkiaSharp.Native.<rid>` (and automatically strips transitive upstream `SkiaSharp` / `SkiaSharp.NativeAssets.*` via MSBuild `buildTransitive` targets). `FerroUI.Avalonia.Desktop` depends on `FerroUI.SkiaSharp` directly.
2. **Single Unified Skia Runtime In-Process:** `ferroui-avalonia-native` (`libferroui_avalonia.so`) links `ferroui-skia-capi` (`rlib`) and exposes `FerroAvaloniaApiTable.skia_api_table` (ABI v4, `FerroSkiaApiTable` v2). `Avalonia.Skia`'s `[ModuleInitializer]` binds `FerroSkiaNative.BindApiTable(...)` to that table at startup so Avalonia UI rendering and user `SkiaSharp` code share **one** Skia C++ build, **one** font/image cache, and live `*mut skia_safe::Canvas` pointers without duplicating Skia in memory.
3. **Zero Modifications to `src/FerroUI.CApi/`:** All Skia C ABI symbols live in `bindings/skia/native` (`ferroui-skia-capi`) and the Avalonia custom-draw bridge lives in `bindings/avalonia/native/src/custom_draw.rs`, keeping `git diff src/FerroUI.CApi/` at `+0 B` with 0 ABI breaks.
4. **100.00% Binary Compatibility:** Compiled with `AssemblyName = SkiaSharp`, `AssemblyVersion = 3.119.0.0`, and OSS `PublicSign` matching official `PublicKeyToken = 0738eb9f132ed756`, verified across both `lib/` and `ref/` assemblies (`205/205` types, `3,149/3,149` `lib/` members, `3,141/3,141` `ref/` members, `0` issues).

---

## 2. Shared-Memory Architecture & Hot-Path Optimizations

```mermaid
flowchart LR
    App["Avalonia / SkiaSharp App (.NET 11)<br/>SKCanvas / SKPaint / SKPath / ICustomDrawOperation"]
    Lease["Avalonia.Skia<br/>Pooled ISkiaSharpApiLeaseFeature<br/>(0 allocs/frame)"]
    RingCS["FerroSkiaRing (.NET TLS)<br/>Unsafe.WriteUnaligned into pinned shared memory<br/>16B inline SKPaint POD + REUSE_LAST_PAINT + managed SKPath"]
    RingRS["ferroui-skia-capi (Rust, v2)<br/>Single-call ring replay onto live *mut sk::Canvas<br/>Diff-patched stack sk::Paint + polyline fast path"]
    AvaloniaBridge["ferroui-avalonia-native (v4)<br/>AvaloniaCustomControl + FerroManagedCustomDrawOp<br/>ISkiaApiLeaseFeature -> live *mut sk::Canvas"]
    Skia["FerroUI Skia Build<br/>skia-safe 0.153.3 (Single C++ runtime)"]

    App -->|"DrawingContext.Custom(op)"| AvaloniaBridge
    AvaloniaBridge -->|"UnmanagedCallersOnly (sk_canvas*, opacity)"| Lease
    Lease -->|"RebindBorrowed(sk_canvas*)"| App
    App -->|"0 P/Invoke per draw call"| RingCS
    RingCS -->|"Single flush on lease.Dispose() / PeekPixels()"| RingRS
    RingRS --> Skia
    AvaloniaBridge --> Skia
```

### Key Optimizations

| Optimization | Mechanism | Benefit |
|---|---|---|
| **Versioned Function-Pointer Table (`FerroSkiaApiTable` v2)** | Single `ferro_skia_api_table()` lookup at startup; leaf non-reentrant calls use `delegate* unmanaged[Cdecl, SuppressGCTransition]`; v2 appends 9 native ops (`path_add_rrect_radii`, `path_arc_to`, `path_get_points`, `bitmap_scale_pixels`, `canvas_draw_round_rect_difference`, `canvas_clip_region`, `font_get_glyph_positions`, `typeface_get_style`, `picture_recorder_begin_bbh`) while preserving v1 offsets | Eliminates per-symbol marshaling & GC transition overhead (~2 ns leaf calls) and brings full Skia fidelity for complex paths, regions, typography, and R-Tree BBH recording |
| **Pinned Shared-Memory Command Ring (`FerroSkiaRing`)** | 64B-aligned thread-local native buffer (256 KB default) written directly from C# via `Unsafe.WriteUnaligned` across 33 opcodes (`SKOP_CLEAR`..`SKOP_DRAW_PAINT`), with overflow/bounds validation and re-entrant flush safety | Batches thousands of draw/transform/clip ops into **1 native transition** (~5,233 ops/flush measured) |
| **16-Byte Inline `SKPaint` POD + `REUSE_LAST_PAINT`** | `SKPaint` keeps `Color`, `Style`, `StrokeCap`, `StrokeJoin`, `BlendMode`, `IsAntialias`, `IsDither`, `StrokeWidth`, `StrokeMiter` in managed memory and encodes a 16-byte `FerroSkiaInlinePaint` POD directly into ring commands when no Shader/Filter/PathEffect is attached; when consecutive draws reuse an identical paint, `FERRO_SKIA_FLAG_REUSE_LAST_PAINT` (`0x4000`) elides the 16-byte paint payload entirely; Rust diff-patches ONE reusable stack `sk::Paint` | **0 native paint allocations**, **0 P/Invoke on paint mutation** (`paint.Color = ...`), **16 B/op smaller ring records** on repeated draws, safe immediate `Dispose()` |
| **Managed `SKPath` Batching + Polyline Ring Streaming** | `MoveTo`/`LineTo`/`QuadTo`/`ConicTo`/`CubicTo`/`Close` accumulate into managed arrays; simple polylines stream inline via `SKOP_DRAW_POLYLINE` without ever allocating a native `SkPath`; complex paths bulk-upload via `PathSetVerbsPoints` in 1 call | Eliminates 100s–1,000s of per-vertex `sk_path_line_to` P/Invokes on charts & sparklines |
| **Managed `SKCanvas._saveCount` Shadow** | Initialized once on surface creation (`1`) or borrowed-canvas rebind (`CanvasSaveCount`), updated in managed code on `Save`/`SaveLayer`/`Restore`/`RestoreToCount` | `Save()`/`Restore()` never flush the ring or cross FFI |
| **Automatic Native-Ref Lifetime & Thread-Safety Guards** | Tracks whether pending ring commands reference native heap objects (`_hasNativeRefs`) and auto-flushes before disposing or mutating referenced objects; `Interlocked.Exchange` handle disposal, explicit `ThreadStatic` ring isolation, `SKObject` finalizer safety, and Rust `usize`/overflow checks across all FFI entrypoints | Zero use-after-free, zero double-free, and zero slice-truncation UB under `using var` and multi-threaded GC finalization |
| **Zero-Lock Opaque Pointer Handles** | Native objects stored directly as `Box::into_raw` opaque pointers (`*mut c_void`) without global lock tables | Zero lock contention and zero hash-table indirection |
| **Zero-Copy Pixel & Buffer Access** | `SKSurface.PeekPixels()`, `SKBitmap.GetPixels()`, `SKData.Span` expose native memory pointers directly | Zero framebuffer copies between Rust Skia and .NET 11 |
| **Zero-Allocation Pooled `ISkiaSharpApiLeaseFeature`** | Thread-local reusable `FerroSkiaSharpApiLeaseFeature` + `FerroSkiaSharpApiLease` + borrowed `SKCanvas.RebindBorrowed(skCanvasPtr)` | Zero GC pressure per `ICustomDrawOperation.Render()` frame |

---

## 3. Repository Layout

| Path | Role |
|---|---|
| `bindings/skia/native/` | `ferroui-skia-capi` Rust crate (`rlib`, `cdylib`, `staticlib`): `types.rs`, `ring.rs`, `ops.rs`, `api_table.rs`, `include/ferroui_skia.h` |
| `bindings/skia/src/FerroUI.SkiaSharp.Interop/` | Low-level .NET 11 `FerroSkiaNative` loader/binder (`BindApiTable` unified + standalone `libferroui_skia_capi`) and `FerroSkiaRing` encoder |
| `bindings/skia/src/SkiaSharp/` | 100% API & binary-compatible `SkiaSharp` assembly (`Generated/SkiaSharp.g.cs` + `Runtime/*.cs`, signed with `keys/SkiaSharpPublicKey.snk`) |
| `bindings/skia/packages/` | Bait-and-switch `PackHost.csproj` and `buildTransitive/FerroUI.SkiaSharp.{props,targets}` |
| `bindings/skia/tests/FerroUI.SkiaSharp.Tests/` | Standalone SkiaSharp unit/pixel/encode/decode/font/path/region/Round 2 & Round 3 regression tests (`14/14` pass) + live `Avalonia.Skia` `ICustomDrawOperation` pixel test |
| `bindings/skia/tests/FerroUI.SkiaSharp.BinaryCompatTest/` | True binary drop-in test: `UpstreamSkiaPlugin.dll` compiled strictly against official NuGet `SkiaSharp 3.119.4`, run unmodified on packed `FerroUI.SkiaSharp` |
| `bindings/avalonia/native/src/custom_draw.rs` | Zero-touch `AvaloniaCustomControl` + `FerroManagedCustomDrawOp` leasing FerroUI's `ISkiaApiLeaseFeature` (`*mut skia_safe::Canvas`) |
| `bindings/avalonia/src/Avalonia.Skia/Runtime/SkiaRuntime.cs` | Unified Skia API table binding + pooled `ISkiaSharpApiLeaseFeature` / `ISkiaSharpApiLease` + `DrawingContextHelper.RenderAsync` (`SkiaDirectDrawingContext`) + `SkiaSharpExtensions` |
| `scripts/pack_skiasharp_shim.sh` | Builds (`release-unwind`) and packs `FerroUI.SkiaSharp.<ver>.nupkg` + `FerroUI.SkiaSharp.Native.linux-x64.<ver>.nupkg` |

---

## 4. API & Binary Compatibility Verification

Verified via `FerroUI.Avalonia.ApiCompat --prefix SkiaSharp` against official NuGet `SkiaSharp 3.119.4`:

| Surface | Assembly Identity | Types | Members | Issues |
|---|---|---:|---:|---:|
| `lib/net11.0/SkiaSharp.dll` | `SkiaSharp v3.119.0.0`, `PKT=0738eb9f132ed756` | **205 / 205 (100.00%)** | **3,149 / 3,149 (100.00%)** | **0** |
| `ref/net11.0/SkiaSharp.dll` | `SkiaSharp v3.119.0.0`, `PKT=0738eb9f132ed756` | **205 / 205 (100.00%)** | **3,141 / 3,141 (100.00%)** | **0** |

### NuGet Package Payloads & Publish Cleanliness Gate

| Package | Size | Contents |
|---|---:|---|
| `FerroUI.SkiaSharp.3.119.4-ferroui.1.nupkg` | **499 KB** | Bait `ref/net11.0/`, switch `lib/net11.0/` + `runtimes/{linux-x64,win-x64,osx-arm64}/lib/net11.0/` (`SkiaSharp.dll` + `FerroUI.SkiaSharp.Interop.dll`), `buildTransitive/FerroUI.SkiaSharp.{props,targets}` |
| `FerroUI.SkiaSharp.Native.linux-x64.3.119.4-ferroui.1.nupkg` | **1.8 MB** | Stripped `release-unwind` `runtimes/linux-x64/native/libferroui_skia_capi.so` (4.0 MB uncompressed; vs ~11 MB upstream `libSkiaSharp.so`) |

> **Publish Cleanliness Gate (Verified Round 3):** Even in a project explicitly referencing upstream `SkiaSharp 3.119.0`, `SkiaSharp.NativeAssets.Linux.NoDependencies 3.119.0`, and `Avalonia 12.2.1` alongside `FerroUI.Avalonia.Desktop` + `FerroUI.SkiaSharp`, `dotnet build`, portable `dotnet publish`, and `dotnet publish -r linux-x64` all produce **zero `libSkiaSharp.so`** and resolve `SkiaSharp.dll` + `Avalonia.Controls.dll` exclusively to the FerroUI shims.

---

## 5. Benchmarks (Round 3 Verified, Uncontended .NET 11 Release, `release-unwind` Native)

### 5.1 Standalone Skia C ABI Microbenchmarks (512×512 RGBA8888, .NET 11 Release)

| Workload | Official `SkiaSharp 3.119.4` (`libSkiaSharp.so`) Mean / P50 | `FerroUI.SkiaSharp` (`FerroSkiaRing` v2, R3) Mean / P50 | Speedup | Pixel Parity |
|---|---:|---:|---:|---|
| `DrawRect_10k` (10k rects + color mutate) | 10,582.3 / 10,246.3 µs | **7,197.9 / 6,911.9 µs** | **1.47× faster** | Bit-identical (`0x755FF96B7A2BA879`) |
| `DrawRoundRect_5k` (5k AA rounded rects) | 21,273.1 / 21,028.9 µs | **13,096.5 / 12,860.0 µs** | **1.62× faster** | Skia AA verified |
| `DrawCircle_10k` (10k AA circles) | 36,126.4 / 35,653.5 µs | **24,236.3 / 23,373.0 µs** | **1.49× faster** | Skia AA verified |
| `SparklineWall_60x120` (60×120pt `SKPath`) | 12,124.1 / 11,848.0 µs | **9,637.0 / 9,337.3 µs** | **1.26× faster** | Skia AA verified |
| `TransformStack_5k` (5k Save/Translate/Rotate/Restore) | 13,154.5 / 12,894.2 µs | **8,909.8 / 8,784.6 µs** | **1.48× faster** | Bit-identical (`0xCA4C8A1D2366CE43`) |
| `PaintMutate_DrawLine_20k` (20k paint mutates + lines) | 67,154.4 / 66,220.1 µs | **45,066.4 / 43,874.0 µs** | **1.49× faster** | Bit-identical (`0x8181FA94E8964EA5`) |
| `Record_TransformStack_10k` (`SKPictureRecorder` Mean / P50) | 7,456.8 / 6,925.3 µs | **4,764.3 / 4,789.5 µs** | **1.57× faster** | Recorded `SKPicture` |
| `Record_SparklineWall_60x120` (`SKPictureRecorder` Mean / P50) | 394.8 / 388.1 µs | **255.7 / 243.1 µs** | **1.54× faster** | Recorded `SKPicture` |

> Ring batching efficiency across the full microbenchmark run: **5,154,740 Skia draw operations executed across 985 flushes (~5,233 ops/flush)**.

### 5.2 Cranpose Skia `ICustomDrawOperation` + `ISkiaSharpApiLeaseFeature` Benchmark (Xvfb 1280×820×24, 120 Completed Rendered Frames)

Identical C# Avalonia application executed head-to-head on **Original Avalonia 12.2.1 + Official `SkiaSharp 3.119.4`** vs **`FerroUI.Avalonia 12.2.1-ferroui.1` (`all-linux`, Skia) + `FerroUI.SkiaSharp 3.119.4-ferroui.1`** (verified **0 `libSkiaSharp.so`** in output):

| Scene | Metric | Original Avalonia + Official `SkiaSharp` | **`FerroUI.Avalonia` + `FerroUI.SkiaSharp` (Round 3)** | Improvement |
|---|---|---:|---:|---:|
| **Cranpose Skia Gauntlet** (60 Sparkline Cards, ~9,000 Skia ops/frame) | **Sustained FPS** | 38.31 FPS | **53.15 FPS** | **+38.7% (1.39×)** |
| | Mean / P50 / P95 / P99 Frame Time | 26.10 / 23.45 / 43.46 / 57.01 ms | **18.82 / 17.85 / 22.80 / 37.23 ms** | **-27.9% mean, -47.5% P95, -34.7% P99** |
| | In-Lease Skia Draw Time (Mean / P50) | 14.38 / 12.95 ms | **12.81 / 12.07 ms** | **-10.9% faster** |
| | Time to First Frame (TTFF) | 428.39 ms | **225.92 ms** | **1.90× faster** |
| **Cranpose Skia Patchwork** (2,000 Rotating Vector Tiles, 12,000 ops/frame) | **Sustained FPS** | 30.41 FPS | **40.92 FPS** | **+34.6% (1.35×)** |
| | Mean / P50 / P95 / P99 Frame Time | 32.89 / 30.93 / 47.25 / 61.85 ms | **24.44 / 23.82 / 28.04 / 34.66 ms** | **-25.7% mean, -40.7% P95, -44.0% P99** |
| | In-Lease Skia Draw Time (Mean / P50) | 21.35 / 20.34 ms | **18.32 / 17.94 ms** | **-14.2% faster** |
| | Time to First Frame (TTFF) | 426.65 ms | **232.41 ms** | **1.84× faster** |

### 5.3 Unmodified Official Cranpose Round 3 Verification (Zero `libSkiaSharp.so`)

Rebuilt unmodified official `PerfAvalonia` strictly against packed Round 3 `FerroUI.Avalonia.Desktop 12.2.1-ferroui.1` (`all-linux` + `release-unwind`, transitively referencing `FerroUI.SkiaSharp 3.119.4-ferroui.1`, **0 `libSkiaSharp.so`**) and benchmarked head-to-head against Official Avalonia 12.2.1 (mean of 2 alternating 8.0 s rounds on Xvfb 1280×820×24, 0 errors):

| Official Cranpose Scenario | Orig Avalonia Steady FPS (P50 / P95 ms) | **`FerroUI.Avalonia` + `FerroUI.SkiaSharp` (R3) Steady FPS (P50 / P95 ms)** | Steady Speedup | Overall Speedup |
|---|---:|---:|---:|---:|
| `Still Wall t=10` | 15.38 FPS (55.82 / 105.07 ms) | **60.39 FPS (16.67 / 16.99 ms)** | **3.93×** | **4.64×** (40.94 vs 8.82 FPS) |
| `Gauntlet t=10` | 8.36 FPS (105.24 / 245.43 ms) | **31.34 FPS (29.55 / 46.77 ms)** | **3.75×** | **4.59×** (27.23 vs 5.93 FPS) |
| `Patchwork t=10` | 8.55 FPS (104.56 / 172.69 ms) | **42.57 FPS (22.66 / 29.09 ms)** | **4.98×** | **5.82×** (33.63 vs 5.78 FPS) |
