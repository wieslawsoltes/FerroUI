# FerroUI.SkiaSharp — High-Performance Shared-Memory Skia C ABI & Avalonia.Skia Custom Draw Architecture

## 1. Overview & Design Goals

`FerroUI.SkiaSharp` provides a **100.00% API- and binary-compatible** drop-in replacement for official `SkiaSharp 3.119.4` on `.NET 11`, powered directly by **FerroUI's own Skia build** (`skia-safe = "=0.153.3"` + patched `external/rust-skia-bindings`) with **zero upstream `libSkiaSharp.so` dependency**.

It brings FerroUI's shared-memory interop architecture to Skia 2D graphics and integrates directly into `FerroUI.Avalonia`'s live Skia backend for zero-copy `DrawingContext.Custom(ICustomDrawOperation)` + `ISkiaSharpApiLeaseFeature` rendering:

1. **Zero Upstream `libSkiaSharp`:** Ships as `FerroUI.SkiaSharp` + `FerroUI.SkiaSharp.Native.<rid>` (and automatically strips transitive upstream `SkiaSharp` / `SkiaSharp.NativeAssets.*` via MSBuild `buildTransitive` targets). `FerroUI.Avalonia.Desktop` depends on `FerroUI.SkiaSharp` directly.
2. **Single Unified Skia Runtime In-Process:** `ferroui-avalonia-native` (`libferroui_avalonia.so`) links `ferroui-skia-capi` (`rlib`) and exposes `FerroAvaloniaApiTable.skia_api_table` (ABI v3). `Avalonia.Skia`'s `[ModuleInitializer]` binds `FerroSkiaNative.BindApiTable(...)` to that table at startup so Avalonia UI rendering and user `SkiaSharp` code share **one** Skia C++ build, **one** font/image cache, and live `*mut skia_safe::Canvas` pointers without duplicating Skia in memory.
3. **Zero Modifications to `src/FerroUI.CApi/`:** All Skia C ABI symbols live in `bindings/skia/native` (`ferroui-skia-capi`) and the Avalonia custom-draw bridge lives in `bindings/avalonia/native/src/custom_draw.rs`, keeping `git diff src/FerroUI.CApi/` at `+0 B` with 0 ABI breaks.
4. **100.00% Binary Compatibility:** Compiled with `AssemblyName = SkiaSharp`, `AssemblyVersion = 3.119.0.0`, and OSS `PublicSign` matching official `PublicKeyToken = 0738eb9f132ed756`, verified across both `lib/` and `ref/` assemblies (`205/205` types, `3,149/3,149` `lib/` members, `3,141/3,141` `ref/` members, `0` issues).

---

## 2. Shared-Memory Architecture & Hot-Path Optimizations

```mermaid
flowchart LR
    App["Avalonia / SkiaSharp App (.NET 11)<br/>SKCanvas / SKPaint / SKPath / ICustomDrawOperation"]
    Lease["Avalonia.Skia<br/>Pooled ISkiaSharpApiLeaseFeature<br/>(0 allocs/frame)"]
    RingCS["FerroSkiaRing (.NET TLS)<br/>Unsafe.WriteUnaligned into pinned shared memory<br/>16B inline SKPaint POD + managed SKPath + SaveCount shadow"]
    RingRS["ferroui-skia-capi (Rust)<br/>Single-call ring replay onto live *mut sk::Canvas<br/>Diff-patched stack sk::Paint + polyline fast path"]
    AvaloniaBridge["ferroui-avalonia-native (v3)<br/>AvaloniaCustomControl + FerroManagedCustomDrawOp<br/>ISkiaApiLeaseFeature -> live *mut sk::Canvas"]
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
| **Versioned Function-Pointer Table (`FerroSkiaApiTable` v1)** | Single `ferro_skia_api_table()` lookup at startup; leaf non-reentrant calls use `delegate* unmanaged[Cdecl, SuppressGCTransition]` | Eliminates per-symbol marshaling & GC transition overhead (~2 ns leaf calls) |
| **Pinned Shared-Memory Command Ring (`FerroSkiaRing`)** | 64B-aligned thread-local native buffer (256 KB default) written directly from C# via `Unsafe.WriteUnaligned` across 33 opcodes (`SKOP_CLEAR`..`SKOP_DRAW_PAINT`) | Batches thousands of draw/transform/clip ops into **1 native transition** (~5,200 ops/flush measured) |
| **16-Byte Inline `SKPaint` POD** | `SKPaint` keeps `Color`, `Style`, `StrokeCap`, `StrokeJoin`, `BlendMode`, `IsAntialias`, `IsDither`, `StrokeWidth`, `StrokeMiter` in managed memory and encodes a 16-byte `FerroSkiaInlinePaint` POD directly into ring commands when no Shader/Filter/PathEffect is attached; Rust diff-patches ONE reusable stack `sk::Paint` | **0 native paint allocations**, **0 P/Invoke on paint mutation** (`paint.Color = ...`), safe immediate `Dispose()` |
| **Managed `SKPath` Batching + Polyline Ring Streaming** | `MoveTo`/`LineTo`/`QuadTo`/`ConicTo`/`CubicTo`/`Close` accumulate into managed arrays; simple polylines stream inline via `SKOP_DRAW_POLYLINE` without ever allocating a native `SkPath`; complex paths bulk-upload via `PathSetVerbsPoints` in 1 call | Eliminates 100s–1,000s of per-vertex `sk_path_line_to` P/Invokes on charts & sparklines |
| **Managed `SKCanvas._saveCount` Shadow** | Initialized once on surface creation (`1`) or borrowed-canvas rebind (`CanvasSaveCount`), updated in managed code on `Save`/`SaveLayer`/`Restore`/`RestoreToCount` | `Save()`/`Restore()` never flush the ring or cross FFI |
| **Automatic Native-Ref Lifetime Guard (`_hasNativeRefs`)** | Tracks whether pending ring commands reference native heap objects (`SKPaint` with shader/filter, `SKPath`, `SKImage`, `SKTextBlob`, `SKPicture`, `SKRegion`); auto-flushes before disposing or mutating any referenced native object | Zero use-after-free under `using var` idioms with 1-cycle fast path (zero cost on inline-POD batches) |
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
| `bindings/skia/tests/FerroUI.SkiaSharp.Tests/` | Standalone SkiaSharp unit/pixel/encode/decode/font/path/region tests + live `Avalonia.Skia` `ICustomDrawOperation` pixel test |
| `bindings/skia/tests/FerroUI.SkiaSharp.BinaryCompatTest/` | True binary drop-in test: `UpstreamSkiaPlugin.dll` compiled strictly against official NuGet `SkiaSharp 3.119.4`, run unmodified on packed `FerroUI.SkiaSharp` |
| `bindings/avalonia/native/src/custom_draw.rs` | Zero-touch `AvaloniaCustomControl` + `FerroManagedCustomDrawOp` leasing FerroUI's `ISkiaApiLeaseFeature` (`*mut skia_safe::Canvas`) |
| `bindings/avalonia/src/Avalonia.Skia/Runtime/SkiaRuntime.cs` | Unified Skia API table binding + pooled `ISkiaSharpApiLeaseFeature` / `ISkiaSharpApiLease` + `SkiaSharpExtensions` / helpers |
| `scripts/pack_skiasharp_shim.sh` | Builds and packs `FerroUI.SkiaSharp.<ver>.nupkg` + `FerroUI.SkiaSharp.Native.linux-x64.<ver>.nupkg` |

---

## 4. API & Binary Compatibility Verification

Verified via `FerroUI.Avalonia.ApiCompat --prefix SkiaSharp` against official NuGet `SkiaSharp 3.119.4`:

| Surface | Assembly Identity | Types | Members | Issues |
|---|---|---:|---:|---:|
| `lib/net11.0/SkiaSharp.dll` | `SkiaSharp v3.119.0.0`, `PKT=0738eb9f132ed756` | **205 / 205 (100.00%)** | **3,149 / 3,149 (100.00%)** | **0** |
| `ref/net11.0/SkiaSharp.dll` | `SkiaSharp v3.119.0.0`, `PKT=0738eb9f132ed756` | **205 / 205 (100.00%)** | **3,141 / 3,141 (100.00%)** | **0** |

### NuGet Package Payloads

| Package | Size | Contents |
|---|---:|---|
| `FerroUI.SkiaSharp.3.119.4-ferroui.1.nupkg` | **455 KB** | Bait `ref/net11.0/`, switch `lib/net11.0/` + `runtimes/{linux-x64,win-x64,osx-arm64}/lib/net11.0/` (`SkiaSharp.dll` + `FerroUI.SkiaSharp.Interop.dll`), `buildTransitive/FerroUI.SkiaSharp.{props,targets}` |
| `FerroUI.SkiaSharp.Native.linux-x64.3.119.4-ferroui.1.nupkg` | **1.8 MB** | Stripped `runtimes/linux-x64/native/libferroui_skia_capi.so` (4.0 MB uncompressed; vs ~11 MB upstream `libSkiaSharp.so`) |

---

## 5. Benchmarks

### 5.1 Standalone Skia C ABI Microbenchmarks (512×512 RGBA8888, .NET 11 Release)

| Workload | Official `SkiaSharp 3.119.4` (`libSkiaSharp.so`) Mean / P50 | `FerroUI.SkiaSharp` (`FerroSkiaRing`) Mean / P50 | Speedup | Pixel Parity |
|---|---:|---:|---:|---|
| `DrawRect_10k` (10k rects + color mutate) | 11,723.5 / 10,176.8 µs | **7,388.0 / 7,071.1 µs** | **1.59× faster** | Bit-identical (`0x755FF96B7A2BA879`) |
| `DrawRoundRect_5k` (5k AA rounded rects) | 21,503.3 / 21,062.6 µs | **13,309.9 / 12,935.4 µs** | **1.62× faster** | Skia AA verified |
| `DrawCircle_10k` (10k AA circles) | 35,256.1 / 35,062.7 µs | **24,188.1 / 23,866.6 µs** | **1.46× faster** | Skia AA verified |
| `SparklineWall_60x120` (60×120pt `SKPath`) | 11,664.5 / 11,537.2 µs | **9,590.0 / 9,349.8 µs** | **1.22× faster** | Skia AA verified |
| `TransformStack_5k` (5k Save/Translate/Rotate/Draw/Restore) | 13,120.5 / 12,948.7 µs | **8,325.0 / 8,170.5 µs** | **1.58× faster** | Bit-identical (`0xCA4C8A1D2366CE43`) |
| `PaintMutate_DrawLine_20k` (20k paint mutates + lines) | 65,560.2 / 65,448.8 µs | **41,753.6 / 41,635.3 µs** | **1.57× faster** | Bit-identical (`0x8181FA94E8964EA5`) |
| `Record_SparklineWall_60x120` (`SKPictureRecorder` P50) | 382.7 µs | **292.4 µs** | **1.31× faster** | Recorded `SKPicture` |

> Ring batching efficiency across the full microbenchmark run: **5,154,740 Skia draw operations executed across 985 flushes (~5,233 ops/flush)**.

### 5.2 Cranpose Skia `ICustomDrawOperation` + `ISkiaSharpApiLeaseFeature` Benchmark (Xvfb 1280×820×24, 120 Completed Rendered Frames)

Identical C# Avalonia application executed head-to-head on **Original Avalonia 12.2.1 + Official `SkiaSharp 3.119.4`** vs **`FerroUI.Avalonia 12.2.1-ferroui.1` (Skia) + `FerroUI.SkiaSharp 3.119.4-ferroui.1`** (verified **0 `libSkiaSharp.so`** in output):

| Scene | Metric | Original Avalonia + Official `SkiaSharp` | **`FerroUI.Avalonia` + `FerroUI.SkiaSharp`** | Improvement |
|---|---|---:|---:|---:|
| **Cranpose Skia Gauntlet** (60 Sparkline Cards, ~9,000 Skia ops/frame) | **Sustained FPS** | 35.16 FPS | **53.66 FPS** | **+52.6% (1.53×)** |
| | Mean / P50 / P95 Frame Time | 28.44 / 24.89 / 50.63 ms | **18.64 / 17.41 / 26.84 ms** | **-34.5% mean, -47.0% P95** |
| | In-Lease Skia Draw Time (Mean / P50) | 15.04 / 13.31 ms | **12.33 / 11.70 ms** | **-18.0% faster** |
| | Time to First Frame (TTFF) | 438.0 ms | **238.1 ms** | **1.84× faster** |
| **Cranpose Skia Patchwork** (2,000 Rotating Vector Tiles, 12,000 ops/frame) | **Sustained FPS** | 29.49 FPS | **37.19 FPS** | **+26.1% (1.26×)** |
| | Mean / P50 / P95 Frame Time | 33.91 / 31.67 / 56.03 ms | **26.89 / 23.73 / 51.18 ms** | **-20.7% mean, -25.1% P50** |
| | In-Lease Skia Draw Time (Mean / P50) | 21.19 / 20.52 ms | **18.07 / 17.84 ms** | **-14.8% faster** |
| | Time to First Frame (TTFF) | 439.9 ms | **234.3 ms** | **1.88× faster** |

### 5.3 Unmodified Official Cranpose Verification (Zero `libSkiaSharp.so`)

Rebuilt unmodified official `PerfAvalonia` strictly against packed `FerroUI.Avalonia.Desktop 12.2.1-ferroui.1` (transitively referencing `FerroUI.SkiaSharp 3.119.4-ferroui.1`, **0 `libSkiaSharp.so`**):

| Official Cranpose Scenario (tier 3, Xvfb 1280×820×24) | Steady FPS | P50 Frame Time | Xvfb Pixel Check | Errors |
|---|---:|---:|---|---:|
| `Still Wall` | **55.54 FPS** | 16.67 ms | 98.0% non-black, 412 quantized colors | 0 |
| `Gauntlet` | **55.62 FPS** | 16.68 ms | 98.0% non-black, 1,356 quantized colors | 0 |
| `Patchwork` | **65.98 FPS** | 16.63 ms | 97.94% non-black, 1,524 quantized colors | 0 |
