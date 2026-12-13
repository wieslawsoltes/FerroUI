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
| **Pinned Shared-Memory Command Ring (`FerroSkiaRing`)** | 64B-aligned thread-local native buffer (256 KB default) with cached `_buf`/`_cap` and cold-split `ReserveSlow`/`ReserveWithPaintSlow`, written directly from C# via `Unsafe.WriteUnaligned` across 33 opcodes (`SKOP_CLEAR`..`SKOP_DRAW_PAINT`), with overflow/bounds validation, single `resolve_paint` per `SKOP_DRAW_TEXT_UTF8`, and re-entrant flush safety | Batches thousands of draw/transform/clip ops into **1 native transition** (~5,233 ops/flush measured) with smaller JITted hot-path draw helpers |
| **16-Byte Inline `SKPaint` POD + `REUSE_LAST_PAINT` + Color-Only Fast Path** | `SKPaint` keeps `Color`, `Style`, `StrokeCap`, `StrokeJoin`, `BlendMode`, `IsAntialias`, `IsDither`, `StrokeWidth`, `StrokeMiter` in managed memory and encodes a 16-byte `FerroSkiaInlinePaint` POD directly into ring commands when no Shader/Filter/PathEffect is attached; when consecutive draws reuse an identical paint, `FERRO_SKIA_FLAG_REUSE_LAST_PAINT` (`0x4000`) elides the 16-byte paint payload entirely; when only `color` changes between consecutive draws, Rust takes a 1-field color-only fast path on the reusable stack `sk::Paint` | **0 native paint allocations**, **0 P/Invoke on paint mutation** (`paint.Color = ...`), **16 B/op smaller ring records** on repeated draws, **1.61× faster** `PaintMutate_DrawLine_20k`, safe immediate `Dispose()` |
| **Managed `SKPath` Batching + Zero-Realloc Polyline Ring Streaming** | `MoveTo`/`LineTo`/`QuadTo`/`ConicTo`/`CubicTo`/`Close` accumulate into managed arrays; simple polylines stream inline via `SKOP_DRAW_POLYLINE` using `PathBuilder::snapshot()` reuse (avoiding detach/reallocation on every stroke) without ever allocating a managed native `SkPath`; complex paths bulk-upload via `PathSetVerbsPoints` in 1 call | Eliminates 100s–1,000s of per-vertex `sk_path_line_to` P/Invokes and per-sparkline Rust buffer reallocations on charts & sparklines |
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
| `bindings/skia/tests/FerroUI.SkiaSharp.Tests/` | Standalone SkiaSharp unit/pixel/encode/decode/font/path/region/Round 2–4 regression tests (`15/15` pass) + live `Avalonia.Skia` `ICustomDrawOperation` pixel test |
| `bindings/skia/tests/FerroUI.SkiaSharp.BinaryCompatTest/` | True binary drop-in test: `UpstreamSkiaPlugin.dll` compiled strictly against official NuGet `SkiaSharp 3.119.4`, run unmodified on packed `FerroUI.SkiaSharp` |
| `bindings/avalonia/native/src/custom_draw.rs` | Zero-touch `AvaloniaCustomControl` + `FerroManagedCustomDrawOp` leasing FerroUI's `ISkiaApiLeaseFeature` (`*mut skia_safe::Canvas`) |
| `bindings/avalonia/src/Avalonia.Skia/Runtime/SkiaRuntime.cs` | Unified Skia API table binding + pooled `ISkiaSharpApiLeaseFeature` / `ISkiaSharpApiLease` + `DrawingContextHelper.RenderAsync` (`SkiaDirectDrawingContext`) + `SkiaSharpExtensions` |
| `scripts/native_build.py`, `scripts/pack_nuget_suite.py`, `scripts/pack_skiasharp_shim.sh` | Cross-platform 11-RID native builder/verifier and granular NuGet suite assembler (`FerroUI.SkiaSharp`, `FerroUI.SkiaSharp.Native`, `Desktop`, `Runtime`, 6 OS groups, and 11 per-RID leaf packages) |

---

## 4. API & Binary Compatibility Verification

Verified via `FerroUI.Avalonia.ApiCompat --prefix SkiaSharp` directly on DLLs extracted from packed NuGet packages against official NuGet `SkiaSharp 3.119.4`:

| Surface | Assembly Identity | Types | Members | Issues |
|---|---|---:|---:|---:|
| `lib/net11.0/SkiaSharp.dll` | `SkiaSharp v3.119.0.0`, `PKT=0738eb9f132ed756` | **205 / 205 (100.00%)** | **3,149 / 3,149 (100.00%)** | **0** |
| `ref/net11.0/SkiaSharp.dll` | `SkiaSharp v3.119.0.0`, `PKT=0738eb9f132ed756` | **205 / 205 (100.00%)** | **3,141 / 3,141 (100.00%)** | **0** |

### Multi-Platform Granular NuGet Package Payloads & Publish Cleanliness Gate

See [`docs/avalonia-native-packaging.md`](avalonia-native-packaging.md) for the full 11-RID matrix and CI publishing pipeline.

| Package | Size (`linux-x64` `release-unwind`) | Contents |
|---|---:|---|
| `FerroUI.SkiaSharp.3.119.4-ferroui.1.nupkg` | **829 KB** | Bait `ref/net11.0/`, switch `lib/net11.0/` + `runtimes/{linux-x64,linux-arm64,win-x64,win-arm64,osx-arm64,osx-x64}/lib/net11.0/` (`SkiaSharp.dll` + `FerroUI.SkiaSharp.Interop.dll`), `buildTransitive/FerroUI.SkiaSharp.{props,targets}` |
| `FerroUI.SkiaSharp.Native.3.119.4-ferroui.1.nupkg` | **2.4 KB** | Smart TFM-aware umbrella (`net11.0` → `Desktop`; platform TFMs `net11.0-{windows7.0,macos12.0,android26.0,ios15.0,browser1.0}` → OS group) + `runtime.json` |
| `FerroUI.SkiaSharp.Native.Runtime.3.119.4-ferroui.1.nupkg` | **2.4 KB** | Pure `runtime.json` RID-scoped resolver (downloads only the `-r <rid>` native package on restore/publish) |
| `FerroUI.SkiaSharp.Native.<OS>.3.119.4-ferroui.1.nupkg` | **2.1–2.2 KB** | OS-group meta-packages (`Desktop`, `Linux`, `Windows`, `macOS`, `Android`, `iOS`, `Browser`) |
| `FerroUI.SkiaSharp.Native.<rid>.3.119.4-ferroui.1.nupkg` | **1.8 MB** (`linux-x64`) | Stripped native payload (`3.97 MB` raw `libferroui_skia_capi.so` vs ~11 MB upstream `libSkiaSharp.so`; Android `<AndroidNativeLibrary>`, iOS `<NativeReference>`, Browser `<NativeFileReference>`, NativeAOT `<DirectPInvoke>` static link support) |

> **Publish Cleanliness & Single-`.so` Unified Deduplication Gate (Verified):** Even in an isolated `/tmp` consumer project explicitly referencing upstream `SkiaSharp 3.119.0`, `SkiaSharp.NativeAssets.Linux.NoDependencies 3.119.0`, and `Avalonia 12.2.1` alongside `FerroUI.Avalonia.Desktop` + `FerroUI.SkiaSharp`, `dotnet build`, portable `dotnet publish`, and `dotnet publish -r linux-x64 --no-self-contained` produce **zero `libSkiaSharp.so`**. Passing `-p:FerroUIPruneStandaloneSkiaNative=true` further prunes `libferroui_skia_capi.so` so only the single unified `libferroui_avalonia.so` is shipped while both Avalonia UI and `SKSurface` execute cleanly.

---

## 5. Benchmarks (Round 4 Verified, Uncontended .NET 11 Release, `release-unwind` Native)

### 5.1 Standalone Skia C ABI Microbenchmarks (512×512 RGBA8888, .NET 11 Release)

| Workload | Official `SkiaSharp 3.119.4` (`libSkiaSharp.so`) Mean / P50 | `FerroUI.SkiaSharp` (`FerroSkiaRing` v2, R4) Mean / P50 | Speedup | Pixel Parity |
|---|---:|---:|---:|---|
| `DrawRect_10k` (10k rects + color mutate) | 10,580.9 / 10,246.0 µs | **7,218.4 / 7,031.9 µs** | **1.47× faster** | Bit-identical (`0x755FF96B7A2BA879`) |
| `DrawRect_10k_DirectCABI` (zero-wrapper ring) | 10,580.9 / 10,246.0 µs | **6,903.8 / 6,870.3 µs** | **1.53× faster** | Bit-identical (`0x755FF96B7A2BA879`) |
| `DrawRoundRect_5k` (5k AA rounded rects) | 22,260.8 / 21,549.4 µs | **12,738.0 / 12,581.1 µs** | **1.75× faster** | Skia AA verified |
| `DrawCircle_10k` (10k AA circles) | 35,548.9 / 35,339.5 µs | **22,349.1 / 22,217.8 µs** | **1.59× faster** | Skia AA verified |
| `SparklineWall_60x120` (60×120pt `SKPath`) | 11,964.2 / 11,729.9 µs | **9,446.3 / 9,208.1 µs** | **1.27× faster** | Skia AA verified |
| `TransformStack_5k` (5k Save/Translate/Rotate/Restore) | 13,490.4 / 13,032.0 µs | **8,014.5 / 7,892.4 µs** | **1.68× faster** | Bit-identical (`0xCA4C8A1D2366CE43`) |
| `PaintMutate_DrawLine_20k` (20k paint mutates + lines) | 69,174.3 / 69,004.9 µs | **42,901.5 / 42,777.5 µs** | **1.61× faster** | Bit-identical (`0x8181FA94E8964EA5`) |
| `Record_DrawRect_20k` (`SKPictureRecorder` Mean / P50) | 2,799.8 / 2,599.0 µs | **2,863.5 / 2,579.6 µs** | **1.01× P50** | Recorded `SKPicture` |
| `Record_TransformStack_10k` (`SKPictureRecorder` Mean / P50) | 7,906.5 / 7,378.5 µs | **6,047.8 / 5,604.6 µs** | **1.31× faster** | Recorded `SKPicture` |
| `Record_SparklineWall_60x120` (`SKPictureRecorder` Mean / P50) | 430.5 / 396.2 µs | **249.7 / 238.7 µs** | **1.72× faster** | Recorded `SKPicture` |

> Ring batching efficiency across the full microbenchmark run: **5,154,740 Skia draw operations executed across 985 flushes (~5,233 ops/flush)**.

### 5.2 Cranpose Skia `ICustomDrawOperation` + `ISkiaSharpApiLeaseFeature` Benchmark (Xvfb 1280×820×24, 120 Completed Rendered Frames)

Identical C# Avalonia application executed head-to-head on **Original Avalonia 12.2.1 + Official `SkiaSharp 3.119.4`** vs **`FerroUI.Avalonia 12.2.1-ferroui.1` (`all-linux`, Skia) + `FerroUI.SkiaSharp 3.119.4-ferroui.1`** (verified **0 `libSkiaSharp.so`** in output):

| Scene | Metric | Original Avalonia + Official `SkiaSharp` | **`FerroUI.Avalonia` + `FerroUI.SkiaSharp` (Round 4)** | Improvement |
|---|---|---:|---:|---:|
| **Cranpose Skia Gauntlet** (60 Sparkline Cards, ~9,000 Skia ops/frame) | **Sustained FPS** | 31.93 FPS | **42.99 FPS** | **+34.6% (1.35×)** |
| | Mean / P50 / P95 / P99 Frame Time | 31.32 / 28.12 / 52.34 / 69.11 ms | **23.26 / 21.49 / 35.26 / 50.98 ms** | **-25.7% mean, -32.6% P95, -26.2% P99** |
| | In-Lease Skia Draw Time (Mean / P50) | 16.30 / 14.56 ms | **14.87 / 13.77 ms** | **-8.8% faster** |
| | Time to First Frame (TTFF) | 543.55 ms | **229.75 ms** | **2.37× faster** |
| | Framebuffer Non-Black Coverage | 98.0% | **98.0%** | **Exact match** |
| **Cranpose Skia Patchwork** (2,000 Rotating Vector Tiles, 12,000 ops/frame) | **Sustained FPS** | 29.72 FPS | **35.88 FPS** | **+20.7% (1.21×)** |
| | Mean / P50 / P95 / P99 Frame Time | 33.65 / 31.55 / 52.67 / 62.73 ms | **27.87 / 23.40 / 49.88 / 55.37 ms** | **-17.2% mean, -25.8% P50, -11.7% P99** |
| | In-Lease Skia Draw Time (Mean / P50) | 22.30 / 20.89 ms | **18.09 / 17.71 ms** | **-18.9% faster** |
| | Time to First Frame (TTFF) | 433.60 ms | **222.14 ms** | **1.95× faster** |
| | Framebuffer Non-Black Coverage | 98.0% | **98.0%** | **Exact match** |

### 5.3 Unmodified Official Cranpose Round 4 Verification (Zero `libSkiaSharp.so`)

Rebuilt unmodified official `PerfAvalonia` strictly against packed Round 4 `FerroUI.Avalonia.Desktop 12.2.1-ferroui.1` (`all-linux` + `release-unwind`, transitively referencing `FerroUI.SkiaSharp 3.119.4-ferroui.1`, **0 `libSkiaSharp.so`**) and benchmarked head-to-head against Official Avalonia 12.2.1 (mean of 2 alternating 8.0 s rounds on Xvfb 1280×820×24, 0 errors):

| Official Cranpose Scenario | Orig Avalonia TTFF / Steady FPS (P95 ms) | **`FerroUI` Round 4 TTFF / Steady FPS (P95 ms)** | TTFF Speedup (vs R3) | Steady Speedup | Overall Speedup |
|---|---:|---:|---:|---:|---:|
| `Still Wall t=5` | 1,751.6 ms / 41.97 FPS (43.7 ms) | **800.3 ms / 60.10 FPS (17.6 ms)** | **2.19×** | **1.43×** | **1.68×** (54.66 vs 32.45 FPS) |
| `Still Wall t=10` | 3,767.1 ms / 15.69 FPS (107.6 ms) | **1,799.3 ms / 57.73 FPS (24.3 ms)** | **2.09× (-48.3%)** | **3.68×** | **4.91×** (45.52 vs 9.27 FPS) |
| `Gauntlet t=5` | 1,543.1 ms / 17.12 FPS (94.0 ms) | **762.6 ms / 55.72 FPS (30.7 ms)** | **2.02×** | **3.25×** | **3.70×** (50.84 vs 13.73 FPS) |
| `Gauntlet t=10` | 1,927.4 ms / 8.37 FPS (223.7 ms) | **956.2 ms / 32.46 FPS (48.9 ms)** | **2.02× (-13.6%)** | **3.88×** | **4.77×** (28.80 vs 6.04 FPS) |
| `Patchwork t=5` | 1,658.1 ms / 22.63 FPS (70.1 ms) | **809.8 ms / 58.43 FPS (27.9 ms)** | **2.05×** | **2.58×** | **2.98×** (52.95 vs 17.76 FPS) |
| `Patchwork t=10` | 2,833.1 ms / 8.62 FPS (179.5 ms) | **1,278.8 ms / 41.45 FPS (37.3 ms)** | **2.22× (-36.4%)** | **4.81×** | **6.12×** (35.34 vs 5.78 FPS) |

