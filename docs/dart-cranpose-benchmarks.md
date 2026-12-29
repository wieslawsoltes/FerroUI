# Dart 3.5.4 (AOT & JIT) C ABI Bindings — Cranpose Benchmarks & Fixes

Part of Epic #2549 (Issue #2556).

## Environment & Methodology

- **Host**: Apple M3 Pro (`arm64`), macOS, Dart SDK `3.5.4 (stable)` (`macos_arm64`)
- **Viewport**: `2560 × 1640` (`1280 × 820 @ 2.0×`)
- **Frames**: `60` warmup + `240` measured frames per scenario (compiled AOT via `dart compile exe`)
- **Library**: Shared `libferroui_capi.dylib` (`FERROUI_LIBRARY` dynamic load) built from `perf/2538-benchmark-parity-results` in both Quartz CPU and Quartz-Metal GPU (`FERROUI_HEADLESS_NO_READBACK=1`) variants
- **Benchmark**: [`samples/CApi/dart/cranpose_bench/main.dart`](../samples/CApi/dart/cranpose_bench/main.dart) using generated [`bindings/dart/full/ferroui.dart`](../bindings/dart/full/ferroui.dart) (`FerroAbiHeadless`, `FerroAbiControls`, `FerroAbiDrawing`, `FerroAbiImages`, `FerroAbiValues`, `FerroAbiLifetimes`, `FerroAbiCore`, `FerroFrameEncoder`, `FerroSignalTable`) and synchronous `NativeCallable.isolateLocal` render callbacks

## Binding Fixes (`scripts/generate_dart_bindings.py`)

1. **Persistent native-backed `FerroFrameEncoder` + fast ASCII encoding + missing opcodes (`strBytes`, `keyStr`, `memo`, `reuse`, `dispose`)**: eliminated per-commit `malloc` + buffer copy + `free`, collapsed 4× `_ensure` checks per op into one, and added a zero-allocation ASCII encode loop directly into native memory.
2. **Leaf FFI (`isLeaf: true`) across provably callback-free `FerroAbi<Area>` and core calls**: enabled `isLeaf: true` on `ferro_draw_*`, `ferro_path_*`, `ferro_layout_bounds_*`, `ferro_layout_desired_*`, `ferro_handle_count`, `ferro_property_id`, `ferro_event_id`, `ferro_type_id`, `ferro_retain`, `ferro_get_*_or`, and scalar `ferro_signal_get_*`/`set_*` (strictly keeping `isLeaf` off callback-capable mutators/lifetimes as enforced by `test_only_reads_are_leaf_calls`).
3. **Zero-allocation `_scratchStrView` + ASCII fast path in `_setString` and `_withName`**: eliminated per-call `utf8.encode()` / `toNativeUtf8()` heap allocations and `.asTypedList()` view allocations for ASCII strings < 256 bytes; added `typeId(name)`.
4. **Direct `Float64List` view + dirty-word length fix in `FerroSignalTable`**: fixed `cap ~/ 64` → `(cap + 63) ~/ 64` (preventing crashes when `capacity < 64`), replaced `ByteData` bit-casting in `getF64`/`setF64` with direct `Float64List` loads/stores, and added `createText` + `setStr`.
5. **Cached `FerroProps.content` in `HostView.setContent`** (eliminated per-call `propertyId('Content')`) and **double-release guard in `BufferLock.release()`**.

### Verification

- `python3 scripts/generate_dart_bindings.py --check`: PASS
- `python3 -m unittest scripts/test_generate_bindings.py -k Dart`: 7/7 OK
- `samples/CApi/dart/binding_test`: `ok: 49 checks`

### Before vs. After Microbenchmarks (`samples/CApi/dart/call_overhead`)

| Operation | AOT Before (ns/op) | AOT After (ns/op) | AOT Speedup | JIT Before (ns/op) | JIT After (ns/op) | JIT Speedup |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `FrameEncoder: 100 text blocks (encode)` | 6,397.9 | **2,059.3** | **3.11×** | 8,548.0 | **2,422.1** | **3.53×** |
| `frame: 100 text blocks (bytes)` | 8,442.6 | **4,082.6** | **2.07×** | 11,413.0 | **4,504.0** | **2.53×** |
| `PropertyId("FontSize")` | 84.2 | **38.2** | **2.20×** | 107.7 | **38.4** | **2.80×** |
| `signal: a load of a watched value` | 4.1 | **2.7** | **1.52×** | 4.5 | **3.5** | **1.29×** |
| `write Text (ASCII)` | 126.6 | **98.5** | **1.29×** | 138.2 | **100.1** | **1.38×** |
| `write FontSize (double)` | 45.5 | 44.2 | 1.03× | 46.8 | 44.2 | 1.06× |
| `read FontSize with a fallback` | 13.1 | 13.0 | 1.01× | 14.3 | 13.3 | 1.08× |
| `signal: a store and an apply` | 53.9 | 53.8 | 1.00× | 61.9 | 53.4 | 1.16× |
| `100 setter calls` | 4,573.6 | 4,469.6 | 1.02× | 4,114.2 | 4,182.4 | 0.98× |
| `signal: 100 stores and one apply` | 4,059.2 | 4,045.4 | 1.00× | 3,929.4 | 3,845.2 | 1.02× |

## Binary Size Breakdown (Mach-O `arm64`, Dart AOT `dart compile exe`)

| Build | File Size | `__TEXT` | `__text` | `__DATA_CONST` | `__DATA` |
| --- | ---: | ---: | ---: | ---: | ---: |
| `dart compile exe` | **4.63 MiB** (4,854,640 B) | 3.17 MiB | 2.57 MiB | 208.0 KiB | 48.0 KiB |
| `strip` | **4.63 MiB** (4,852,952 B) | 3.17 MiB | 2.57 MiB | 208.0 KiB | 48.0 KiB |

*(Self-contained AOT snapshot + Dart runtime; unused `FerroAbi<Area>` classes are tree-shaken by the Dart AOT compiler.)*

## Cranpose Benchmark Results (`2560 × 1640`, 60 warmup + 240 measured, AOT)

### Quartz CPU (Direct Mode)

| Scenario | Setup (ms) | Mutate (ms) | Engine (ms) | Wall (ms) | FPS | p50 (ms) | p95 (ms) | p99 (ms) | Drift | RSS (MiB) | Footprint (MiB) | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/14` | 2,394.04 | 0.0031 | 1.1657 | **1.1688** | **855.6** | 1.1041 | 1.6225 | 1.7362 | 1.051× | 621.5 | 524.4 | 56 |
| `wall/20` | 21,134.08 | 0.0026 | 1.2450 | **1.2476** | **801.5** | 1.1983 | 1.6978 | 1.9635 | 1.029× | 2,100.8 | 1,761.5 | 56 |
| `gauntlet/8` | 120.03 | 0.1967 | 43.3302 | **43.5270** | **23.0** | 43.0688 | 47.8968 | 51.5388 | 1.003× | 185.5 | 143.1 | 1,453 |
| `gauntlet/16` | 369.10 | 1.6172 | 118.8786 | **120.4958** | **8.3** | 113.6433 | 166.4125 | 171.7060 | 0.993× | 350.1 | 256.6 | 8,158 |
| `patchwork/12` | 588.43 | 0.7365 | 16.5710 | **17.3075** | **57.8** | 17.0487 | 24.3012 | 27.9960 | 1.399× | 280.6 | 220.7 | 7,914 |
| `patchwork/17` | 2,947.49 | 1.3983 | 39.6699 | **41.0682** | **24.3** | 41.0639 | 64.8474 | 73.9162 | 1.710× | 776.4 | 542.5 | 32,307 |

### Quartz-Metal GPU (`FERROUI_HEADLESS_NO_READBACK=1`, Direct Mode)

| Scenario | Setup (ms) | Mutate (ms) | Engine (ms) | Wall (ms) | FPS | p50 (ms) | p95 (ms) | p99 (ms) | Drift | RSS (MiB) | Footprint (MiB) | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/14` | 2,145.40 | 0.0033 | 1.0129 | **1.0162** | **984.1** | 0.8877 | 1.8558 | 5.4201 | 1.670× | 605.2 | 729.8 | 56 |
| `wall/20` | 20,127.13 | 0.0050 | 1.9318 | **1.9368** | **516.3** | 1.3561 | 6.4323 | 6.9370 | 1.414× | 2,178.5 | 2,225.3 | 56 |
| `gauntlet/8` | 102.06 | 0.1855 | 16.4467 | **16.6322** | **60.1** | 16.3797 | 20.9029 | 25.5773 | 0.926× | 212.6 | 435.9 | 1,453 |
| `gauntlet/16` | 313.22 | 1.5813 | 69.7939 | **71.3752** | **14.0** | 64.0570 | 114.5368 | 140.4839 | 1.114× | 371.2 | 577.4 | 8,158 |
| `patchwork/12` | 360.71 | 0.8232 | 10.0455 | **10.8687** | **92.0** | 10.1626 | 16.1895 | 19.6385 | 1.158× | 318.2 | 574.1 | 7,914 |
| `patchwork/17` | 1,929.70 | 1.3900 | 23.9138 | **25.3038** | **39.5** | 23.1070 | 36.2263 | 63.4631 | 1.032× | 899.1 | 1,048.1 | 32,307 |

### Shared-Memory Signals Mode (Quartz CPU)

| Scenario | Mutate (ms) | Engine (ms) | Wall (ms) | FPS | p50 (ms) | p95 (ms) | Drift | RSS (MiB) | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/20` | 0.0035 | 1.2726 | **1.2761** | **783.6** | 1.2139 | 1.7756 | 0.977× | 2,093.3 | 56 |
| `gauntlet/16` | 1.6025 | 119.9837 | **121.5862** | **8.2** | 114.4471 | 168.0311 | 1.003× | 355.7 | 8,158 |
| `patchwork/17` | 1.4760 | 39.6964 | **41.1724** | **24.3** | 41.0315 | 66.0127 | 1.681× | 782.1 | 32,307 |

## Key Takeaways

- **Strong Metal GPU & batched-frame throughput**: after eliminating per-commit `malloc`/`free` in `FerroFrameEncoder` (**2.07×** faster AOT, **2.53×** JIT) and enabling `isLeaf: true` on draw/path calls, Dart AOT reaches **92.0 FPS** on `patchwork/12` Metal, **60.1 FPS** on `gauntlet/8` Metal, **14.0 FPS** on `gauntlet/16` Metal, and **39.5 FPS** on `patchwork/17` Metal (`1.39 ms` mutate across 32,307 handles).
- **Direct `Float64List` shared-memory signals** cut signal loads to **2.7 ns/op** (AOT) with zero `ByteData` boxing.
- **CPU `wall` sub-ms delta**: `wall/14` and `wall/20` CPU spend ~0.5 ms extra inside `ferro_headless_render` vs. C11 (`1.17–1.25 ms` vs. `0.61–0.69 ms`) due to Dart VM isolate safepoint transitions on non-leaf FFI frames, while `mutate` itself remains **2.6 µs**.
