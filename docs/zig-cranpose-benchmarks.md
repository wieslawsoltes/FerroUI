# FerroUI Zig (`0.16.0`) C ABI Cranpose Benchmarks, Binding Fixes & Binary Sizes

End-to-end Cranpose performance, memory, binary-size, and before/after binding optimization report for **Zig `0.16.0` (`-Doptimize=ReleaseFast`)** over `bindings/zig/full/ferroui.zig` (`samples/CApi/zig/cranpose_bench/`, `samples/CApi/zig/call_overhead/`) (Epic [#2549](https://github.com/wieslawsoltes/FerroUI/issues/2549), Issue [#2552](https://github.com/wieslawsoltes/FerroUI/issues/2552)).

---

## 1. Binding Performance & Correctness Fixes (`scripts/generate_zig_bindings.py`)

Auditing `scripts/generate_zig_bindings.py` identified four issues, all fixed and verified with `samples/CApi/zig/binding_test` (including `std.testing.refAllDecls(ui)`) and `scripts/test_generate_bindings.py -k Zig` (4/4 PASS):

1. **Single-reservation `FrameEncoder` + missing opcodes (`keyStr`, `memo`, `reuse`)**: `FrameEncoder` previously called `self.buf.appendSlice` 2–6 times per record plus `appendNTimes` for padding, running at **6,445.9 ns/op** for 100 `TextBlock`s. Replaced with one `addManyAsSlice` reservation per record and added ops 9–11 (`keyStr`, `memo`, `reuse`).
2. **Thread-safe atomic `requireSymbolCached` & `resolveRawSymbol`**: Replaced non-atomic `cache.*` reads/writes with `@atomicLoad(..., .acquire)` and `@atomicStore(..., .release)` in an `inline fn` so lazy per-function caches are data-race free.
3. **Darwin `RTLD_LOCAL` flag on `dlopen`**: `dl.dlopen(path, 1)` omitted `RTLD_LOCAL` (`0x4` on Darwin). Updated to `1 | 4` on macOS/iOS/tvOS/watchOS.
4. **C-layout `FerroValue`, `FerroValueRecord`, and `FerroGradientStop` `extern struct`s**: Added compile-time size-verified (`40 B`, `64 B`, `16 B`) `extern struct` definitions with `.color(argb)` and `.thickness(l, t, r, b)` helpers so Zig callers pass typed tagged values without manual byte layouts.

### Before vs After Microbenchmarks (`samples/CApi/zig/call_overhead`, `-Doptimize=ReleaseFast`, 1024 signal slots)

| Operation | Before (`ns/op`) | After (`ns/op`) | Change |
| --- | ---: | ---: | ---: |
| **`FrameEncoder` 100-TextBlock encode only** | 6,445.9 | **896.0** | **7.19× faster (−86.1%)** |
| **`FrameEncoder` 100-TextBlock encode + commit** | 8,770.8 | **3,192.4** | **2.75× faster (−63.6%)** |
| **Write `FontSize` (`f64`)** | 37.2 | **37.0** | parity |
| **Read `FontSize` (`ferro_get_f64_or`)** | 7.9 | **8.5** | parity |
| **Write `Text` (UTF-8 + length)** | 66.3 | **67.9** | parity |
| **Raise `Click` (no handler)** | 29.3 | **29.3** | parity |
| **Raise `Click` (1 Zig `callconv(.c)` callback)** | 46.2 | **47.0** | parity |
| **Lazy `abi.lifetimes.handle_count`** | 18.4 | **19.2** | atomic acquire |
| **Shared-memory signal load (atomic)** | 0.3 | **0.3** | parity |
| **Shared-memory signal store (atomic)** | 1.9 | **1.9** | parity |
| **Signal store + `apply` (`1024` slots)** | 40.4 | **40.2** | parity |

---

## 2. Binary Size Comparison (Zig vs C11 vs C++17 vs Blood vs Native Rust)

| Binary | Linkage | Unstripped | `strip -x` | Full `strip` | `__TEXT` | `__text` | Ratio vs Rust Quartz (stripped) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| **Zig `cranpose_bench`** *(`-Doptimize=ReleaseFast`, full `ferroui.zig`)* | Direct + lazy `dlopen` (`libferroui_capi.dylib`) | 482,208 B (470.9 KiB) | 420,344 B (410.5 KiB) | **420,296 B (410.4 KiB)** | 357,080 B | **302,992 B (295.9 KiB)** | **51.1× smaller** (app binary) |
| **Zig `call_overhead`** | Direct + lazy `dlopen` | 399,024 B (389.7 KiB) | 353,880 B (345.6 KiB) | **353,816 B (345.5 KiB)** | 286,800 B | 243,952 B (238.2 KiB) | 60.7× smaller |
| **C11 `cranpose_bench`** | Direct `libferroui_capi.dylib` | 125,720 B (122.8 KiB) | 103,816 B (101.4 KiB) | 103,800 B (101.4 KiB) | 81,920 B | 59,324 B | 211.9× smaller |
| **C++17 `cranpose_bench`** | Direct `libferroui_capi.dylib` | 169,360 B (165.4 KiB) | 157,480 B (153.8 KiB) | 157,464 B (153.8 KiB) | 114,688 B | 81,536 B | 139.7× smaller |
| **Blood `cranpose_bench`** | Blood + C11 shim (`dlopen`) | 405,067 B (395.6 KiB) | 405,120 B (395.6 KiB) | 402,832 B (393.4 KiB) | 360,448 B | 286,244 B | 53.3× smaller |
| **Rust `perf-compare-ferroui` (Quartz)** | Rust static | 33,104,176 B (31.57 MiB) | 24,058,256 B (22.94 MiB) | 21,480,128 B (20.49 MiB) | 18,104,320 B | 16,094,172 B | 1.00× |

Zig's lazy semantic analysis ensures unused areas in the 724 KiB `ferroui.zig` emit zero bytes; the entire stripped executable is **410.4 KiB** (nearly identical to Blood's 393.4 KiB).

---

## 3. Cranpose End-to-End Benchmarks (`2560 × 1640`, 60 warm-up + 240 frames)

### 3.1 Throughput & Frame-Time Breakdown

| Scenario | Backend / Mode | Setup (ms) | Mutate (ms/f) | Engine (ms/f) | Wall (ms/f) | FPS | p50 (ms) | p95 (ms) | p99 (ms) | Max (ms) | Drift | Spikes |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **wall/14** *(14,910 tiles)* | Quartz CPU (Direct) | 2,208.6 | **0.0021** | 0.6005 | **0.6025** | **1,659.6** | 0.562 | 0.763 | 0.907 | 1.010 | 1.02× | 0.00% |
| **wall/14** *(14,910 tiles)* | Quartz-Metal GPU (`NO_READBACK=1`) | 2,014.6 | **0.0027** | 0.9664 | **0.9690** | **1,032.0** | 0.845 | 1.673 | 3.427 | 6.500 | 1.69× | 0.83% |
| **wall/20** *(58,696 tiles)* | Quartz CPU (Direct) | 20,527.7 | **0.0021** | 0.7180 | **0.7201** | **1,388.6** | 0.685 | 0.895 | 1.009 | 1.058 | 0.95× | 0.00% |
| **wall/20** *(58,696 tiles)* | Quartz CPU (Signals) | 20,433.1 | 0.0036 | 0.7712 | 0.7748 | 1,290.7 | 0.723 | 1.032 | 1.210 | 1.252 | 1.01× | 0.00% |
| **wall/20** *(58,696 tiles)* | Quartz-Metal GPU (`NO_READBACK=1`) | 19,462.0 | 0.0031 | 1.2747 | 1.2778 | 782.6 | 1.035 | 3.141 | 6.461 | 7.287 | 1.80× | 2.08% |
| **gauntlet/8** *(full viewport)* | Quartz CPU (Direct) | 126.6 | **0.1774** | 45.8528 | **46.0302** | **21.7** | 45.657 | 50.162 | 56.476 | 70.702 | 1.01× | 0.00% |
| **gauntlet/8** *(full viewport)* | Quartz-Metal GPU (`NO_READBACK=1`) | 116.1 | 0.1787 | 16.8249 | **17.0035** | **58.8** | 16.456 | 24.683 | 28.657 | 31.151 | 0.95× | 0.00% |
| **gauntlet/16** *(full viewport)* | Quartz CPU (Direct) | 374.7 | **1.2188** | 126.0629 | **127.2818** | **7.9** | 121.966 | 169.005 | 179.345 | 197.793 | 1.00× | 0.00% |
| **gauntlet/16** *(full viewport)* | Quartz CPU (Signals) | 378.9 | **1.2048** | 127.4301 | 128.6349 | **7.8** | 122.613 | 171.920 | 180.322 | 187.884 | 1.02× | 0.00% |
| **gauntlet/16** *(full viewport)* | Quartz-Metal GPU (`NO_READBACK=1`) | 298.5 | 1.2550 | 78.4291 | **79.6841** | **12.5** | 70.087 | 121.806 | 155.580 | 178.231 | 1.42× | 2.50% |
| **patchwork/12** *(9 patches + Chat)* | Quartz CPU (Direct) | 566.6 | **0.5851** | 15.8033 | **16.3884** | **61.0** | 15.880 | 23.149 | 26.548 | 33.265 | 1.33× | 0.42% |
| **patchwork/12** *(9 patches + Chat)* | Quartz-Metal GPU (`NO_READBACK=1`) | 333.8 | **0.5601** | 9.8821 | **10.4422** | **95.8** | 9.855 | 15.240 | 17.376 | 19.347 | 1.29× | 0.00% |
| **patchwork/17** *(9 patches + Chat)* | Quartz CPU (Direct) | 2,777.6 | **1.1493** | 37.5091 | **38.6584** | **25.9** | 38.732 | 59.609 | 66.422 | 74.118 | 1.65× | 0.00% |
| **patchwork/17** *(9 patches + Chat)* | Quartz CPU (Signals) | 2,815.2 | **1.1137** | 37.3205 | **38.4342** | **26.0** | 38.372 | 59.754 | 66.351 | 74.727 | 1.70× | 0.00% |
| **patchwork/17** *(9 patches + Chat)* | Quartz-Metal GPU (`NO_READBACK=1`) | 1,854.8 | **1.1253** | 22.9239 | **24.0492** | **41.6** | 21.747 | 36.909 | 54.184 | 62.800 | 1.03× | 2.08% |

### 3.2 Stability & Memory Profile

| Scenario | Backend / Mode | Worst-16f (ms) | Live C ABI Handles | OS Max RSS (MiB) | OS Peak Footprint (MiB) |
| --- | --- | ---: | ---: | ---: | ---: |
| **wall/14** | Quartz CPU (Direct) | 0.662 | 56 | 597.9 | 556.5 |
| **wall/20** | Quartz CPU (Direct) | 0.780 | 56 | 2,014.0 | 1,877.3 |
| **gauntlet/8** | Quartz CPU (Direct) | 47.777 | 1,453 | 141.9 | 117.9 |
| **gauntlet/16** | Quartz CPU (Direct) | 133.275 | 8,158 | 247.8 | 223.9 |
| **patchwork/12** | Quartz CPU (Direct) | 23.023 | 7,914 | 255.8 | 225.9 |
| **patchwork/17** | Quartz CPU (Direct) | 59.472 | 32,307 | 637.5 | 592.4 |
| **patchwork/17** | Quartz-Metal GPU | 34.795 | 32,307 | 775.2 | 1,079.3 |

---

## 4. Key Takeaways

- **7.19× faster `FrameEncoder`**: Eliminating repeated `appendSlice` calls inside `FrameEncoder` dropped 100-TextBlock frame encoding from `6,445.9 ns` to **`896.0 ns`** and total commit from `8,770.8 ns` to **`3,192.4 ns`**, matching C++ and Blood on `ScrollPatch`.
- **Full C11/C++17/Blood parity**: Zig matches C11 handle counts (`56 / 1,453 / 8,158 / 7,914 / 32,307`), OS RSS (`141.9–637.5 MiB`), and frame times (`wall/14` **1,659.6 FPS** CPU / **1,032.0 FPS** Metal; `patchwork/17` **25.9 FPS** CPU / **41.6 FPS** Metal).
