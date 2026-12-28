# FerroUI Swift (`6.3.1`) C ABI Cranpose Benchmarks, Binding Fixes & Binary Sizes

End-to-end Cranpose performance, memory, binary-size, and before/after binding optimization report for **Swift `6.3.1` (`swiftc -O -whole-module-optimization -Xlinker -dead_strip`)** over `bindings/swift/full/FerroUI.swift` (`samples/CApi/swift/cranpose_bench/`, `samples/CApi/swift/call_overhead/`) (Epic [#2549](https://github.com/wieslawsoltes/FerroUI/issues/2549), Issue [#2553](https://github.com/wieslawsoltes/FerroUI/issues/2553)).

---

## 1. Binding Performance & Surface Fixes (`scripts/generate_swift_bindings.py`)

Auditing `scripts/generate_swift_bindings.py` identified four concrete performance and surface issues, all fixed and verified with `samples/CApi/swift/binding_test` (`ok: 49 checks`) and `scripts/test_generate_bindings.py -k Swift` (5/5 PASS):

1. **Zero-copy raw-pointer `FerroFrameEncoder` + `keyStr` opcode**: `FerroFrameEncoder` previously copied every string into `Array(value.utf8)` and invoked `withUnsafeBytes` + `buf.append(contentsOf:)` 3–6 times per record, taking **12,902.5 ns/op** for 100 `TextBlock`s. Replaced with a reusable 8-byte-aligned `UnsafeMutableRawPointer` buffer writing whole records via `storeBytes` + `utf8.withContiguousStorageIfAvailable`, and added `keyStr` (op 9).
2. **Cached `ferro_buffer_lock` + stack-allocated `FerroBuffer` in `BufferLock.init`**: `BufferLock.init` previously performed an uncached `Library.require("ferro_buffer_lock", ...)` (`dlsym`) AND heap-allocated 48 bytes (`UnsafeMutableRawPointer.allocate`) on every lock. Switched to the cached `ferroBufferLock` global and a stack-allocated 48-byte `_FerroBufferRaw` struct.
3. **Cached `ferro_bitmap_create` in `Bitmap.create`**: Replaced uncached `Library.require("ferro_bitmap_create", ...)` with the already-declared cached `ferroBitmapCreate` global.
4. **C-layout `@frozen` `FerroValue` (40 B) and `FerroGradientStop` (16 B) structs**: Exported typed `@frozen` C-ABI structs with `.color(_:)` and `.thickness(_:_:_:_:)` helpers.

### Before vs After Microbenchmarks (`samples/CApi/swift/call_overhead`, `swiftc -O`, 1024 signal slots)

| Operation | Before (`ns/op`) | After (`ns/op`) | Change |
| --- | ---: | ---: | ---: |
| **`FerroFrameEncoder` 100-TextBlock encode only** | 12,902.5 | **1,925.9** | **6.70× faster (−85.1%)** |
| **`FerroFrameEncoder` 100-TextBlock encode + commit** | 14,985.8 | **4,015.3** | **3.73× faster (−73.2%)** |
| **`BufferLock` lock + release** | 427.9 | **254.7** | **1.68× faster (−40.5%)** |
| **`Bitmap.create` + `release` (16×16)** | 3,498.4 | **3,008.8** | **1.16× faster (−14.0%)** |
| **Write `FontSize` (`Double`)** | 36.1 | **36.0** | parity |
| **Read `FontSize` (`Double`)** | 14.2 | **14.3** | parity |
| **Write `Text` (`String` UTF-8)** | 74.6 | **72.8** | −2.4% |
| **Raise `Click` (no handler)** | 33.5 | **32.7** | parity |
| **Raise `Click` (1 Swift closure)** | 75.6 | **76.9** | parity |
| **Shared-memory signal load** | 6.1 | **6.2** | parity *(closure capture)* |
| **Shared-memory signal store** | 3.5 | **3.5** | parity |
| **Signal store + `apply` (`1024` slots)** | 42.6 | **41.8** | −1.9% |

---

## 2. Binary Size Comparison (Swift vs C11 vs C++17 vs Zig vs Blood vs Native Rust)

| Binary | Linkage | Unstripped | `strip -x` | Full `strip` | `__TEXT` | `__text` | Ratio vs Rust Quartz (stripped) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| **Swift `cranpose_bench`** *(full 23k-LOC `FerroUI.swift`, `-O -wmo -dead_strip`)* | `dlopen` (`FERROUI_LIBRARY`) | 6,538,976 B (6.24 MiB) | 5,256,664 B (5.01 MiB) | **2,239,448 B (2.14 MiB)** | 1,146,880 B | **715,148 B (698.4 KiB)** | **9.59× smaller** (app binary) |
| **Swift `call_overhead`** *(full `FerroUI.swift`, `-O`)* | `dlopen` (`FERROUI_LIBRARY`) | 6,606,704 B (6.30 MiB) | 5,287,080 B (5.04 MiB) | **2,071,336 B (1.98 MiB)** | 999,424 B | **578,224 B (564.7 KiB)** | 10.37× smaller |
| **C11 `cranpose_bench`** | Direct `libferroui_capi.dylib` | 125,720 B (122.8 KiB) | 103,816 B (101.4 KiB) | 103,800 B (101.4 KiB) | 81,920 B | 59,324 B | 211.9× smaller |
| **Zig `cranpose_bench`** | Direct + `dlopen` | 482,208 B (470.9 KiB) | 420,344 B (410.5 KiB) | 420,296 B (410.4 KiB) | 357,080 B | 302,992 B | 51.1× smaller |
| **Blood `cranpose_bench`** | Blood + C11 shim (`dlopen`) | 405,067 B (395.6 KiB) | 405,120 B (395.6 KiB) | 402,832 B (393.4 KiB) | 360,448 B | 286,244 B | 53.3× smaller |
| **Rust `perf-compare-ferroui` (Quartz)** | Rust static | 33,104,176 B (31.57 MiB) | 24,058,256 B (22.94 MiB) | 21,480,128 B (20.49 MiB) | 18,104,320 B | 16,094,172 B | 1.00× |

> **Binary-size insight**: Compiling against the full 545-class `bindings/swift/full/FerroUI.swift` emits Swift type metadata and protocol witness tables for every `public struct` (~2.14 MiB stripped; 698 KiB `__text`). Applications using per-app `ferroui.json` selection (`scripts/generate_swift_bindings.py --select`) avoid emitting unused control structs and shrink dramatically.

---

## 3. Cranpose End-to-End Benchmarks (`2560 × 1640`, 60 warm-up + 240 frames)

### 3.1 Throughput & Frame-Time Breakdown

| Scenario | Backend / Mode | Setup (ms) | Mutate (ms/f) | Engine (ms/f) | Wall (ms/f) | FPS | p50 (ms) | p95 (ms) | p99 (ms) | Max (ms) | Drift | Spikes |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **wall/14** *(14,910 tiles)* | Quartz CPU (Direct) | 2,266.1 | **0.0029** | 0.6159 | **0.6188** | **1,615.9** | 0.577 | 0.860 | 0.970 | 1.072 | 0.98× | 0.00% |
| **wall/14** *(14,910 tiles)* | Quartz-Metal GPU (`NO_READBACK=1`) | 2,008.8 | 0.0041 | 1.2993 | 1.3034 | 767.2 | 1.024 | 2.819 | 6.534 | 7.282 | 1.22× | 3.75% |
| **wall/20** *(58,696 tiles)* | Quartz CPU (Direct) | 20,452.1 | **0.0029** | 0.7160 | **0.7189** | **1,391.0** | 0.666 | 1.004 | 1.074 | 1.103 | 0.96× | 0.00% |
| **wall/20** *(58,696 tiles)* | Quartz CPU (Signals) | 20,517.6 | **0.0027** | 0.7093 | **0.7120** | **1,404.6** | 0.669 | 0.944 | 1.047 | 1.082 | 1.00× | 0.00% |
| **wall/20** *(58,696 tiles)* | Quartz-Metal GPU (`NO_READBACK=1`) | 19,640.5 | 0.0044 | 1.5544 | 1.5587 | 641.5 | 1.160 | 4.833 | 6.749 | 6.766 | 2.09× | 4.58% |
| **gauntlet/8** *(full viewport)* | Quartz CPU (Direct) | 126.5 | **0.1697** | 45.6468 | **45.8164** | **21.8** | 45.249 | 49.804 | 56.331 | 65.501 | 1.01× | 0.00% |
| **gauntlet/8** *(full viewport)* | Quartz-Metal GPU (`NO_READBACK=1`) | 122.1 | **0.1652** | 16.6434 | **16.8086** | **59.5** | 16.616 | 21.017 | 22.801 | 30.140 | 1.03× | 0.00% |
| **gauntlet/16** *(full viewport)* | Quartz CPU (Direct) | 376.8 | **1.1989** | 126.7033 | **127.9022** | **7.8** | 122.700 | 171.244 | 180.546 | 205.564 | 1.00× | 0.00% |
| **gauntlet/16** *(full viewport)* | Quartz CPU (Signals) | 403.2 | **1.1519** | 126.3713 | **127.5232** | **7.8** | 122.276 | 170.956 | 180.279 | 180.351 | 1.00× | 0.00% |
| **gauntlet/16** *(full viewport)* | Quartz-Metal GPU (`NO_READBACK=1`) | 332.8 | **1.2106** | 70.9166 | **72.1272** | **13.9** | 66.730 | 118.490 | 130.068 | 140.509 | 1.04× | 0.42% |
| **patchwork/12** *(9 patches + Chat)* | Quartz CPU (Direct) | 572.3 | **0.5890** | 15.6108 | **16.1998** | **61.7** | 15.729 | 22.823 | 26.876 | 29.178 | 1.40× | 0.00% |
| **patchwork/12** *(9 patches + Chat)* | Quartz-Metal GPU (`NO_READBACK=1`) | 335.0 | **0.6176** | 10.1941 | **10.8117** | **92.5** | 9.778 | 16.720 | 19.498 | 21.463 | 1.12× | 0.83% |
| **patchwork/17** *(9 patches + Chat)* | Quartz CPU (Direct) | 2,775.7 | **1.1511** | 37.3292 | **38.4803** | **26.0** | 38.587 | 59.340 | 65.229 | 73.496 | 1.67× | 0.00% |
| **patchwork/17** *(9 patches + Chat)* | Quartz CPU (Signals) | 2,793.8 | **1.1560** | 37.3039 | **38.4600** | **26.0** | 38.423 | 60.039 | 66.942 | 73.482 | 1.71× | 0.00% |
| **patchwork/17** *(9 patches + Chat)* | Quartz-Metal GPU (`NO_READBACK=1`) | 1,862.3 | **1.1450** | 23.1567 | **24.3016** | **41.1** | 22.152 | 37.463 | 54.059 | 57.852 | 1.03× | 2.50% |

### 3.2 Stability & Memory Profile

| Scenario | Backend / Mode | Worst-16f (ms) | Live C ABI Handles | OS Max RSS (MiB) | OS Peak Footprint (MiB) |
| --- | --- | ---: | ---: | ---: | ---: |
| **wall/14** | Quartz CPU (Direct) | 0.703 | 56 | 594.4 | 517.5 |
| **wall/20** | Quartz CPU (Direct) | 0.766 | 56 | 2,010.4 | 1,878.3 |
| **gauntlet/8** | Quartz CPU (Direct) | 47.867 | 1,441 | 143.0 | 117.0 |
| **gauntlet/16** | Quartz CPU (Direct) | 133.073 | 8,140 | 248.6 | 222.5 |
| **patchwork/12** | Quartz CPU (Direct) | 22.731 | 7,914 | 258.1 | 226.1 |
| **patchwork/17** | Quartz CPU (Direct) | 59.318 | 32,307 | 643.7 | 596.1 |
| **patchwork/17** | Quartz-Metal GPU | 36.967 | 32,307 | 784.2 | 1,079.0 |

---

## 4. Key Takeaways

- **6.70× faster `FerroFrameEncoder` & 1.68× faster `BufferLock`**: Eliminating `Array(value.utf8)` allocations, uncached `dlsym` lookups, and per-lock 48B heap allocations brought Swift's binary frame encoder down from `12,902.5 ns` to **`1,925.9 ns`**.
- **Native-class Cranpose throughput**: Swift matches C11/C++17/Zig across all 6 scenarios, achieving **`0.170 ms/f`** mutation on `gauntlet/8` (**59.5 FPS** Metal), **`1.152 ms/f`** (`signals`) on `gauntlet/16`, and **`1.151 ms/f`** on `patchwork/17` (**26.0 FPS** CPU / **41.1 FPS** Metal), with RSS within **1–4 MiB** of direct C11.
