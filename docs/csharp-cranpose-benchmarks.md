# C# (.NET 10 / `net8.0`) C ABI Bindings — Cranpose Benchmarks & Fixes

Part of Epic #2549 (Issue #2554).

## Environment & Methodology

- **Host**: Apple M3 Pro (`arm64`), macOS, .NET SDK `10.0.404` (`net8.0`, Release)
- **Viewport**: `2560 × 1640` (`1280 × 820 @ 2.0×`)
- **Frames**: `60` warmup + `240` measured frames per scenario
- **Library**: Shared `libferroui_capi.dylib` (`FERROUI_LIBRARY` dynamic load) built from `perf/2538-benchmark-parity-results` in both Quartz CPU and Quartz-Metal GPU (`FERROUI_HEADLESS_NO_READBACK=1`) variants
- **Benchmark**: [`samples/CApi/csharp/cranpose_bench/Program.cs`](../samples/CApi/csharp/cranpose_bench/Program.cs) using generated [`bindings/csharp/full/FerroUI.cs`](../bindings/csharp/full/FerroUI.cs) and unmanaged `[UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]` render callbacks (`NativeMemory.AllocZeroed` state, zero GC pinning during draw)

## Binding Fixes (`scripts/generate_csharp_bindings.py`)

1. **Cached function pointers (`static IntPtr`) across `FerroOperation`, `SliceView<T>`, `OpaqueHandle`, and every `GeneratedApi` method**: eliminated per-call `NativeLibrary.TryGetExport` (`dlsym`) lookups.
2. **Zero-allocation stack UTF-8 encoding in `Native.WithName`**: replaced heap `Encoding.UTF8.GetBytes` with `stackalloc byte[256]` for property/event/type name lookups.
3. **Direct UTF-8 `OpText` / `OpKeyText` encoding in `FerroFrameBuffer.SetString` & `Key`**: encodes UTF-8 directly into the byte buffer using `Unsafe.WriteUnaligned` (zero `byte[]` allocation, zero array pinning, eliminates Rust-side UTF-16→UTF-8 transcoding on `ferro_frame_commit_bytes`).
4. **Exposed `FerroValue`, `FerroGradientStop`, and `FerroExtendedAbi`**: cached exports for headless rendering, drawing/paths, custom controls, `ferro_panel_move_child`, tagged values, and handle counting, with `[SuppressGCTransition]` strictly on provably callback-free leaf drawing/path/bounds/handle-count functions.

### Verification

- `python3 scripts/generate_csharp_bindings.py --check`: PASS
- `python3 -m unittest scripts/test_generate_bindings.py -k CSharp`: 7/7 OK
- `samples/CApi/csharp/binding_test` (Release): `ok: 72 checks` (including `TestZeroBoxing` = 0 bytes allocated)

### Before vs. After Microbenchmarks (`call_overhead` + targeted microbench, Release)

| Operation | Before (ns/op) | After (ns/op) | Speedup | Notes |
| --- | ---: | ---: | ---: | --- |
| `FerroOperation` create + dispose | 468.8 | **64.1** | **7.31×** | Eliminated 2× `dlsym` per op |
| `frame: 100 text blocks, one changes (bytes)` | 5,728.9 | **3,825.9 – 5,176.4** | **1.11× – 1.50×** | Direct UTF-8 `OpText`, zero Rust UTF-16 transcode |
| `100 setter calls` | 3,859.4 | **3,645.3** | **1.06×** | — |
| `Ferro.PropertyId("FontSize")` | 56.8 | **56.6** | 1.00× | **0 B** heap allocated (was `byte[]` per call) |
| `write FontSize (double)` | 47.0 | 46.5 | 1.01× | — |
| `read FontSize with a fallback` | 11.0 | 11.3 | 0.97× | `[SuppressGCTransition]` leaf P/Invoke |
| `call the frame dispatcher` | 14.2 | 15.1 | 0.94× | — |
| `frame: 100 text blocks, one changes` (scalar) | 6,165.3 | 5,984.9 | 1.03× | — |
| `frame: 100 memo text blocks, one changes` | 2,365.8 | 2,351.8 | 1.01× | — |
| `signal: a store and an apply (FontSize)` | 55.8 | 54.1 | 1.03× | Shared-memory `Volatile.Write` + `Interlocked.Or` |
| `signal: 100 stores and one apply` | 4,049.5 | 3,941.4 | 1.03× | — |
| `signal: a load of a watched value` | 2.4 | 2.4 | 1.00× | Zero P/Invoke direct shared-memory load |

## Artifact Sizes

| Artifact | Size | Notes |
| --- | ---: | --- |
| `cranpose_bench.dll` (Release IL + full 545-class `FerroUI.cs`) | **593.5 KiB** (607,744 B) | Managed IL assembly |
| `cranpose_bench` (macOS arm64 apphost) | **104.3 KiB** (106,792 B) | Framework-dependent launcher |
| `cranpose_bench.pdb` (debug symbols) | 243.1 KiB (248,932 B) | Portable PDB |
| `libferroui_capi.dylib` (shared runtime) | 31.0 MiB | Loaded via `FERROUI_LIBRARY` |

## Cranpose Benchmark Results (`2560 × 1640`, 60 warmup + 240 measured)

### Quartz CPU (Direct Mode)

| Scenario | Setup (ms) | Mutate (ms) | Engine (ms) | Wall (ms) | FPS | p50 (ms) | p95 (ms) | p99 (ms) | Drift | RSS (MiB) | Footprint (MiB) | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/14` | 2,250.02 | 0.0024 | 0.6252 | **0.6276** | **1,593.5** | 0.5970 | 0.8239 | 0.9392 | 1.044× | 628.5 | 575.5 | 56 |
| `wall/20` | 20,581.24 | 0.0020 | 0.6853 | **0.6873** | **1,455.0** | 0.6592 | 0.8173 | 0.8884 | 0.969× | 2,045.4 | 1,898.5 | 56 |
| `gauntlet/8` | 139.21 | 0.1810 | 41.4203 | **41.6014** | **24.0** | 41.2361 | 45.4186 | 49.1221 | 1.017× | 182.2 | 145.8 | 1,453 |
| `gauntlet/16` | 373.48 | 1.3809 | 113.8348 | **115.2157** | **8.7** | 108.7352 | 155.8138 | 161.4054 | 1.011× | 287.6 | 251.4 | 8,158 |
| `patchwork/12` | 582.68 | 0.5823 | 15.7530 | **16.3353** | **61.2** | 15.6886 | 22.9881 | 26.6472 | 1.331× | 291.8 | 249.6 | 7,914 |
| `patchwork/17` | 2,812.19 | 1.1759 | 37.0156 | **38.1915** | **26.2** | 38.2363 | 60.3438 | 65.3800 | 1.658× | 680.9 | 618.5 | 32,307 |

### Quartz-Metal GPU (`FERROUI_HEADLESS_NO_READBACK=1`, Direct Mode)

| Scenario | Setup (ms) | Mutate (ms) | Engine (ms) | Wall (ms) | FPS | p50 (ms) | p95 (ms) | p99 (ms) | Drift | RSS (MiB) | Footprint (MiB) | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/14` | 2,312.06 | 0.0034 | 1.3037 | **1.3071** | **765.1** | 1.0601 | 2.8199 | 6.1780 | 1.559× | 587.3 | 751.3 | 56 |
| `wall/20` | 19,437.04 | 0.0029 | 1.0364 | **1.0393** | **962.2** | 0.8255 | 2.7840 | 5.4140 | 1.363× | 2,151.2 | 2,384.4 | 56 |
| `gauntlet/8` | 183.47 | 0.1668 | 15.2527 | **15.4195** | **64.9** | 15.1385 | 21.0064 | 23.3816 | 1.031× | 182.2 | 433.1 | 1,453 |
| `gauntlet/16` | 316.94 | 1.3890 | 75.4328 | **76.8218** | **13.0** | 62.8551 | 119.4926 | 161.5437 | 1.636× | 365.6 | 649.1 | 8,158 |
| `patchwork/12` | 365.77 | 0.5785 | 10.5751 | **11.1536** | **89.7** | 10.1765 | 16.8109 | 18.1499 | 0.965× | 332.2 | 597.9 | 7,914 |
| `patchwork/17` | 1,844.17 | 1.1278 | 22.9302 | **24.0580** | **41.6** | 21.8536 | 36.1446 | 54.4472 | 1.036× | 809.8 | 1,102.2 | 32,307 |

### Shared-Memory Signals Mode (Quartz CPU)

| Scenario | Mutate (ms) | Engine (ms) | Wall (ms) | FPS | p50 (ms) | p95 (ms) | Drift | RSS (MiB) | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/20` | 0.0032 | 0.7133 | **0.7165** | **1,395.6** | 0.6729 | 0.9275 | 1.013× | 2,046.1 | 56 |
| `gauntlet/16` | 1.4063 | 114.2549 | **115.6612** | **8.6** | 109.1664 | 155.0130 | 0.998× | 289.8 | 8,158 |
| `patchwork/17` | 1.1418 | 37.1160 | **38.2578** | **26.1** | 38.1336 | 60.1328 | 1.712× | 681.6 | 32,307 |

## Key Takeaways

- **Native-class frame rate across every scenario**: C# (.NET 10 JIT) matches C11 direct within measurement noise on `wall/20` (**1,455.0 FPS** vs. C11 1,443.2 FPS), `gauntlet/16` (**8.7 FPS** vs. 8.7 FPS), and `patchwork/17` (**26.2 FPS** CPU / **41.6 FPS** Metal vs. C11 26.3 / 41.9 FPS).
- **Sub-1.4 ms mutation overhead even at 32,307 handles**: stack-allocated UTF-8 formatting, cached function pointers, `[SuppressGCTransition]` leaf draw/path calls, and `FerroFrameBuffer` direct UTF-8 encoding keep `patchwork/17` mutate at **1.18 ms** (3.1% of frame time) and `gauntlet/16` mutate at **1.38 ms** (1.2% of frame time), with **0% frame spikes** across all CPU scenarios.
- **Moderate runtime RSS delta**: the .NET 10 runtime adds ~18–25 MiB baseline RSS relative to C11 (e.g., `gauntlet/8` 182.2 MiB, `patchwork/17` 680.9 MiB).
