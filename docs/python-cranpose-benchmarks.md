# Python 3.14.7 (`ctypes`) C ABI Bindings — Cranpose Benchmarks & Fixes

Part of Epic #2549 (Issue #2557).

## Environment & Methodology

- **Host**: Apple M3 Pro (`arm64`), macOS, CPython `3.14.7` (`ctypes`)
- **Viewport**: `2560 × 1640` (`1280 × 820 @ 2.0×`)
- **Frames**: `60` warmup + `240` measured frames per scenario
- **Library**: Shared `libferroui_capi.dylib` (`FERROUI_LIBRARY` dynamic load) built from `perf/2538-benchmark-parity-results` in both Quartz CPU and Quartz-Metal GPU (`FERROUI_HEADLESS_NO_READBACK=1`) variants
- **Benchmark**: [`samples/CApi/python/cranpose_bench/main.py`](../samples/CApi/python/cranpose_bench/main.py) using generated [`bindings/python/full/ferroui/`](../bindings/python/full/ferroui/__init__.py) (`FrameEncoder`, `SignalTable`, `ferroui.abi.{headless,controls,drawing,images,values,lifetimes,core}`) and `ctypes.CFUNCTYPE` custom render callbacks

## Binding Fixes (`scripts/generate_python_bindings.py`)

1. **Direct ctypes `FuncPtr` binding in `_fn()`**: immediately binds exported symbols to the raw `ctypes` callable (only falling back to `_LazyFn` when absent so trimmed libraries still raise `FERRO_NOT_SUPPORTED` naming `ferroui.json`), eliminating the Python `__call__(self, *args)` wrapper frame and tuple packing on every FFI call.
2. **Zero-copy `memoryview.cast` shared-memory `SignalTable` / `Signal`**: replaced per-access `struct.pack`/`struct.unpack` and `ctypes.POINTER` indexing with `memoryview.cast("d" | "q" | "Q")` over `values` and `dirty`, precomputed `_word`/`_mask` per slot, fixed `(cap + 63) // 64` dirty-word sizing, and added `create_text` / text signal writes.
3. **Eliminated ctypes array class leak + precompiled `struct.Struct` encoders**:
   - Precompiled `struct.Struct` packers for all `FrameEncoder` opcodes (`key_str=9`, `memo=10`, `reuse=11`, `bind=12`).
   - Replaced per-commit `(_c.c_ubyte * len(self._buf)).from_buffer(...)` (which dynamically constructed and cached a new `ctypes` array class per unique buffer length!) with `_c.byref(_BYTE1.from_buffer(self._buf))` (and applied the same fix to `Bitmap.read_pixels`).
   - Precompiled `struct.Struct.pack` helpers + padding table and added `str_bytes`.
4. **Added `FerroColor` (`kind=6`) in `_value_of` and `type_id()`**, plus bytes/str fast path in `_set_str`.

### Verification

- `python3 scripts/generate_python_bindings.py --check`: PASS
- `python3 -m unittest scripts/test_generate_bindings.py -k Python`: 6/6 OK
- `samples/CApi/python/binding_test/main.py`: `ok: 93 checks` (`write FontSize` dropped from `577 ns → 486 ns`)

### Before vs. After Microbenchmarks (`samples/CApi/python/call_overhead/main.py`)

| Operation | Before (ns/op) | After (ns/op) | Speedup | Notes |
| --- | ---: | ---: | ---: | --- |
| `signal: 100 stores and one apply` | 54,034.0 | **14,858.8** | **3.64×** | Zero-copy `memoryview.cast('d')` + precomputed mask |
| `signal: a load of a watched value` | 232.6 | **64.9** | **3.58×** | Eliminated `struct.pack`/`unpack` + pointer wrap |
| `signal: a store and an apply (FontSize)` | 738.0 | **282.0** | **2.62×** | Direct `memoryview` store + direct ctypes `apply` |
| `FrameEncoder: 100 text blocks (encode)` | 47,673.8 | **37,988.6** | **1.25×** | Precompiled `struct.Struct.pack` + padding table |
| `property_id("FontSize")` | 372.2 | **299.7** | **1.24×** | Eliminated `_LazyFn.__call__` wrapper |
| `frame: 100 text blocks (bytes)` | 51,308.3 | **41,645.3** | **1.23×** | Eliminated ctypes array-type leak on commit |
| `100 setter calls` | 55,776.6 | **46,523.3** | **1.20×** | Signals now **3.13× faster** than 100 setters |
| `read FontSize with a fallback` | 494.5 | **414.6** | **1.19×** | Direct ctypes `FuncPtr` |
| `write FontSize (double)` | 590.4 | **501.6** | **1.18×** | Direct ctypes `FuncPtr` |
| `write Text (ASCII)` | 725.8 | **640.1** | **1.13×** | Avoided redundant `str(value)` |

## Source / Artifact Sizes

| Artifact | Size | Notes |
| --- | ---: | --- |
| `samples/CApi/python/cranpose_bench/main.py` | **75.1 KiB** (76,917 B) | Pure Python source (no native compilation) |
| `bindings/python/full/ferroui/__init__.py` | **853.5 KiB** (874,024 B) | Full 545-class Python binding module + lazy `abi/*.py` |
| `libferroui_capi.dylib` (shared runtime) | 31.0 MiB | Loaded via `FERROUI_LIBRARY` |

## Cranpose Benchmark Results (`2560 × 1640`, 60 warmup + 240 measured)

### Quartz CPU (Direct Mode)

| Scenario | Setup (ms) | Mutate (ms) | Engine (ms) | Wall (ms) | FPS | p50 (ms) | p95 (ms) | p99 (ms) | Drift | RSS (MiB) | Footprint (MiB) | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/14` | 2,461.38 | 0.0055 | 0.6088 | **0.6142** | **1,628.0** | 0.5693 | 0.8461 | 1.0032 | 0.970× | 617.7 | 573.5 | 56 |
| `wall/20` | 21,398.94 | 0.0061 | 0.7272 | **0.7332** | **1,363.8** | 0.6914 | 0.9998 | 1.1469 | 1.052× | 2,018.6 | 1,899.0 | 56 |
| `gauntlet/8` | 247.22 | 0.4540 | 44.3780 | **44.8320** | **22.3** | 44.5795 | 49.7492 | 52.0904 | 1.020× | 167.2 | 139.3 | 1,453 |
| `gauntlet/16` | 558.07 | 3.2723 | 130.6868 | **133.9591** | **7.5** | 126.4055 | 179.7972 | 185.9709 | 1.005× | 272.7 | 245.0 | 8,158 |
| `patchwork/12` | 646.14 | 0.7896 | 16.2673 | **17.0569** | **58.6** | 16.5181 | 23.5242 | 27.3017 | 1.343× | 280.2 | 246.3 | 7,914 |
| `patchwork/17` | 3,101.03 | 1.4936 | 38.8737 | **40.3673** | **24.8** | 40.3092 | 60.7659 | 70.5748 | 1.666× | 662.9 | 612.8 | 32,307 |

### Quartz-Metal GPU (`FERROUI_HEADLESS_NO_READBACK=1`, Direct Mode)

| Scenario | Setup (ms) | Mutate (ms) | Engine (ms) | Wall (ms) | FPS | p50 (ms) | p95 (ms) | p99 (ms) | Drift | RSS (MiB) | Footprint (MiB) | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/14` | 2,434.65 | 0.0131 | 1.6611 | **1.6742** | **597.3** | 1.1632 | 5.9480 | 6.4989 | 1.353× | 584.6 | 722.7 | 56 |
| `wall/20` | 20,479.97 | 0.0072 | 1.2817 | **1.2889** | **775.9** | 1.0230 | 3.5007 | 6.4167 | 1.930× | 2,126.6 | 2,386.5 | 56 |
| `gauntlet/8` | 298.19 | 0.4364 | 19.4984 | **19.9349** | **50.2** | 18.6018 | 28.4340 | 34.5642 | 0.943× | 170.4 | 426.2 | 1,453 |
| `gauntlet/16` | 470.01 | 3.4021 | 100.2318 | **103.6339** | **9.6** | 80.0231 | 183.3500 | 242.2341 | 1.939× | 360.3 | 681.4 | 8,158 |
| `patchwork/12` | 428.45 | 0.7484 | 9.4511 | **10.1995** | **98.0** | 9.6493 | 15.5320 | 18.8332 | 1.142× | 325.0 | 597.7 | 7,914 |
| `patchwork/17` | 2,197.75 | 1.4998 | 23.2570 | **24.7569** | **40.4** | 22.3381 | 37.3756 | 57.0137 | 1.031× | 808.3 | 1,098.5 | 32,307 |

### Shared-Memory Signals Mode (Quartz CPU)

| Scenario | Mutate (ms) | Engine (ms) | Wall (ms) | FPS | p50 (ms) | p95 (ms) | Drift | RSS (MiB) | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/20` | 0.0063 | 0.7540 | **0.7603** | **1,315.3** | 0.7050 | 1.0212 | 1.042× | 2,021.3 | 56 |
| `gauntlet/16` | 3.2535 | 131.1479 | **134.4014** | **7.4** | 126.6514 | 182.4328 | 1.005× | 272.5 | 8,158 |
| `patchwork/17` | 1.5045 | 39.4571 | **40.9616** | **24.4** | 40.8865 | 64.9183 | 1.654× | 668.6 | 32,307 |

## Key Takeaways

- **Interpreted Python matches C11 on engine-bound scenes**: `wall/14` CPU hits **1,628.0 FPS** (C11: 1,649.6), `patchwork/12` Metal hits **98.0 FPS** (C11: 98.2), and `patchwork/17` Metal hits **40.4 FPS** (C11: 41.9) with only **1.50 ms** mutation time across 32,307 handles.
- **Where Python pays for `ctypes` callbacks**: on `gauntlet/16` Metal, engine time rises to **100.2 ms** (vs. C11 65 ms) because `ferro_headless_render` calls back into 300 Python `CFUNCTYPE` sparkline/bar render callbacks executing ~14,400 `path_line_to` `ctypes` calls per frame inside the render pass — making vector path batching the single biggest future win for dynamic languages.
- **Signals are 3.64× faster after switching to `memoryview.cast`**, turning Python's `SignalTable` from parity with setters (`54.0 µs` vs. `55.8 µs`) into a **3.13× advantage** (`14.9 µs` vs. `46.5 µs`).
