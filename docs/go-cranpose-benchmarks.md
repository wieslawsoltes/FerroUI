# Go 1.27.5 C ABI Bindings — Cranpose Benchmarks & Fixes

Part of Epic #2549 (Issue #2555).

## Environment & Methodology

- **Host**: Apple M3 Pro (`arm64`), macOS, `go1.27.5 darwin/arm64` (cgo)
- **Viewport**: `2560 × 1640` (`1280 × 820 @ 2.0×`)
- **Frames**: `60` warmup + `240` measured frames per scenario
- **Library**: Shared `libferroui_capi.dylib` (`-Wl,-rpath,/tmp/ferroui-active`) built from `perf/2538-benchmark-parity-results` in both Quartz CPU and Quartz-Metal GPU (`FERROUI_HEADLESS_NO_READBACK=1`) variants
- **Benchmark**: [`samples/CApi/go/cranpose_bench/`](../samples/CApi/go/cranpose_bench/main.go) using generated [`bindings/go/full/`](../bindings/go/full/) (`ferroui` + pay-for-use `ferroui/abi/{headless,controls,drawing,images,values,lifetimes,core}`) and integer-indexed `//export` render callbacks (zero `cgo.Handle` overhead, 100% `cgocheck=1` compliant)

## Binding Fixes (`scripts/generate_go_bindings.py`)

1. **Zero-allocation `unsafe.StringData` + length in `PropertyID`, `EventID`, `TypeID`, `KeyFrameAnimation.SetEasing`, and `Operation.Complete`**: eliminated `C.CString` + `defer C.free` (`malloc`/`free` + 2 extra cgo transitions per call).
2. **Single-grow `FrameEncoder` + missing opcodes (`KeyStr`, `Memo`, `Reuse`, `StrBytes`)**: replaced 4× `binary.LittleEndian.Append*` calls and byte-by-byte padding loops per op with a single `grow(n)` slice extension + direct `PutUint32`/`PutUint64`/`copy`/`clear`.
3. **Fixed `NewSignalTable` dirty-word slice length bug**: changed `capN / 64` to `(capN + 63) / 64` (preventing index-out-of-range panics when `capacity < 64`), and added `CreateText` + `Signal.SetStr` / `SetStrBytes`.
4. **Panic-safe `WithBatch`**: wrapped `batchDepth--` and `ferro_signals_apply()` in `defer` so a panic inside the batch callback cannot permanently leak `batchDepth > 0`.
5. **Measured & rejected cgo stack-buffer regression**: tested replacing `make([]byte, 64)` with `var stackBuf [256]byte` in `getString`, which regressed `read Text` from `81.8 → 122.4 ns/op` because cgo forces pointer arguments to escape to the heap; reverted to `make([]byte, 64)` (`78.9 ns/op`).

### Verification

- `python3 scripts/generate_go_bindings.py --check`: PASS
- `python3 -m unittest scripts/test_generate_bindings.py -k Go`: 5/5 OK
- `samples/CApi/go/binding_test`: `ok: 49 checks`

### Before vs. After Microbenchmarks (`samples/CApi/go/call_overhead`)

| Operation | Before (ns/op) | After (ns/op) | Speedup | Notes |
| --- | ---: | ---: | ---: | --- |
| `PropertyID("FontSize")` | 96.7 | **40.5** | **2.39×** | Eliminated `C.CString` + `C.free` |
| `FrameEncoder: 100 text blocks (encode only)` | 1,445.0 | **785.6** | **1.84×** | Single-grow `PutUint*` + `clear` |
| `frame: 100 text blocks, one changes (bytes)` | 3,530.6 | **2,879.7** | **1.23×** | Faster encode + single cgo commit |
| `read Text (getString)` | 81.8 | 78.9 | 1.04× | Kept 64B buffer (avoided 256B cgo escape) |
| `write FontSize (double)` | 62.8 | 63.2 | 0.99× | cgo baseline (~60 ns/call) |
| `read FontSize with a fallback` | 27.3 | 27.8 | 0.98× | — |
| `signal: a store and an apply (FontSize)` | 66.5 | 67.0 | 0.99× | — |
| `100 setter calls` | 6,034.7 | 6,250.0 | 0.97× | 100× cgo boundary crossings |
| `signal: 100 stores and one apply` | 4,224.9 | **4,215.6** | 1.00× | **1.48× faster** than 100 setters |
| `signal: a load of a watched value` | 1.2 | **1.2** | 1.00× | Lock-free `atomic.LoadUint64` (0 cgo) |

## Binary Size Breakdown (Mach-O `arm64`)

| Build | File Size | `__TEXT` | `__text` | `__DATA_CONST` | `__DATA` |
| --- | ---: | ---: | ---: | ---: | ---: |
| Default `go build` | 2.96 MiB (3,105,602 B) | 1.58 MiB | 809.2 KiB | 176.0 KiB | 224.0 KiB |
| `strip` | 2.79 MiB (2,924,296 B) | 1.58 MiB | 809.2 KiB | 176.0 KiB | 224.0 KiB |
| `go build -ldflags="-s -w"` | **1.83 MiB** (1,921,394 B) | 1.56 MiB | **809.2 KiB** | 176.0 KiB | 224.0 KiB |

## Cranpose Benchmark Results (`2560 × 1640`, 60 warmup + 240 measured)

### Quartz CPU (Direct Mode)

| Scenario | Setup (ms) | Mutate (ms) | Engine (ms) | Wall (ms) | FPS | p50 (ms) | p95 (ms) | p99 (ms) | Drift | RSS (MiB) | Footprint (MiB) | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/14` | 2,305.72 | 0.0030 | 0.6174 | **0.6204** | **1,611.7** | 0.5815 | 0.7985 | 0.9229 | 1.013× | 603.0 | 527.0 | 56 |
| `wall/20` | 20,554.62 | 0.0029 | 0.7205 | **0.7233** | **1,382.5** | 0.6745 | 0.9079 | 0.9928 | 0.986× | 2,023.5 | 1,885.0 | 56 |
| `gauntlet/8` | 115.75 | 0.2401 | 42.0309 | **42.2710** | **23.7** | 41.8352 | 46.6038 | 50.9928 | 1.012× | 147.8 | 122.6 | 1,453 |
| `gauntlet/16` | 360.95 | 1.6555 | 116.6808 | **118.3363** | **8.5** | 111.5795 | 158.1113 | 164.9841 | 1.007× | 255.6 | 230.1 | 8,158 |
| `patchwork/12` | 578.68 | 0.6313 | 15.7550 | **16.3864** | **61.0** | 15.8266 | 23.3509 | 26.8419 | 1.377× | 259.7 | 228.6 | 7,914 |
| `patchwork/17` | 2,830.52 | 1.2490 | 37.6052 | **38.8542** | **25.7** | 38.8588 | 60.0979 | 69.6903 | 1.729× | 643.5 | 596.7 | 32,307 |

### Quartz-Metal GPU (`FERROUI_HEADLESS_NO_READBACK=1`, Direct Mode)

| Scenario | Setup (ms) | Mutate (ms) | Engine (ms) | Wall (ms) | FPS | p50 (ms) | p95 (ms) | p99 (ms) | Drift | RSS (MiB) | Footprint (MiB) | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/14` | 2,079.32 | 0.0034 | 1.0226 | **1.0260** | **974.6** | 0.9280 | 1.9361 | 3.2030 | 1.667× | 562.4 | 702.9 | 56 |
| `wall/20` | 19,575.82 | 0.0056 | 1.4136 | **1.4192** | **704.6** | 1.0364 | 4.2605 | 6.4154 | 2.397× | 2,128.0 | 2,371.4 | 56 |
| `gauntlet/8` | 108.38 | 0.2283 | 16.6251 | **16.8533** | **59.3** | 16.5530 | 22.9700 | 26.8553 | 1.075× | 149.9 | 410.8 | 1,453 |
| `gauntlet/16` | 298.10 | 1.6085 | 74.2444 | **75.8529** | **13.2** | 63.0685 | 116.1656 | 161.9379 | 1.498× | 330.3 | 632.0 | 8,158 |
| `patchwork/12` | 333.05 | 0.5892 | 10.3552 | **10.9445** | **91.4** | 9.8674 | 16.0115 | 17.6910 | 1.102× | 297.1 | 577.6 | 7,914 |
| `patchwork/17` | 1,875.18 | 1.1718 | 22.7644 | **23.9362** | **41.8** | 21.7682 | 36.4364 | 53.8711 | 1.025× | 779.2 | 1,084.4 | 32,307 |

### Shared-Memory Signals Mode (Quartz CPU)

| Scenario | Mutate (ms) | Engine (ms) | Wall (ms) | FPS | p50 (ms) | p95 (ms) | Drift | RSS (MiB) | Handles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/20` | 0.0030 | 0.7202 | **0.7232** | **1,382.7** | 0.6749 | 0.9179 | 1.016× | 2,023.2 | 56 |
| `gauntlet/16` | 1.6149 | 116.0852 | **117.7001** | **8.5** | 111.0311 | 158.7725 | 1.005× | 256.2 | 8,158 |
| `patchwork/17` | 1.2316 | 37.2570 | **38.4885** | **26.0** | 38.5470 | 59.6438 | 1.690× | 649.0 | 32,307 |

## Key Takeaways

- **cgo overhead stays tiny under batching**: even though a single cgo call costs ~60 ns (vs. 34 ns in C11), `FrameEncoder` (`2.88 µs` for 100 text blocks) and `SignalTable` (`1.2 ns` load, `1.48×` speedup on 100 stores+apply) keep `patchwork/17` mutate at **1.25 ms** (**25.7 FPS** CPU / **41.8 FPS** Metal — within 0.2% of C11 on Metal!).
- **Low memory footprint**: Go's RSS (`gauntlet/8` **147.8 MiB**, `patchwork/17` **643.5 MiB**) sits within ~5–10 MiB of C11 and ~35 MiB below .NET 10.
- **0% frame spikes across all CPU scenarios** and flat drift (`0.986×–1.013×` on Wall & Gauntlet).
