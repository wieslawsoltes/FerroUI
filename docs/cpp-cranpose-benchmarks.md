# FerroUI C++17 C ABI Cranpose Benchmarks, Binding Fixes & Binary Sizes

End-to-end Cranpose performance, memory, binary-size, and before/after binding optimization report for **C++17 (`clang++ 21.0.0 -O3`)** over `bindings/cpp/full/ferroui.hpp` (`samples/CApi/cpp/cranpose_bench/`, `samples/CApi/cpp/call_overhead/`) (Epic [#2549](https://github.com/wieslawsoltes/FerroUI/issues/2549), Issue [#2551](https://github.com/wieslawsoltes/FerroUI/issues/2551)).

---

## 1. Binding Performance Fixes & Before/After Microbenchmarks

Auditing `scripts/generate_cpp_bindings.py` uncovered four concrete performance and safety issues, all fixed and verified with `samples/CApi/cpp/binding_test` (`ok: 119 checks`):

1. **Uncached `dlsym` on every RAII destruction**: `BufferLock::~BufferLock()`, `Operation::release_nothrow()`, and `SliceView::release_nothrow()` called `detail::resolve_raw_symbol(...)` on every destructor instead of using a cached `static std::atomic<void*>` slot. Fixed by adding `detail::resolve_cached_nothrow(...)`.
2. **Double-release safety in `BufferLock::release()`**: `BufferLock::release()` passed `std::exchange(lock_, 0)` unconditionally into `ferro_buffer_release` (throwing on a second call). Guarded with `if (cur != 0)` matching `Operation::release()` and `SliceView::release()`.
3. **Eliminated `std::vector::resize()` zero-filling in `FrameEncoder`**: `FrameEncoder` previously invoked `buf_.resize()` (zero-filling bytes before `memcpy`) 2–4 times per attribute record. Replaced with a raw growable byte buffer writing whole 8/24/32-byte records with a single capacity check and zero redundant zeroing.

### Before vs After Binding Microbenchmarks (`clang++ -O3`, Apple M3 Pro, median of 9 samples)

| Operation | Before (`ns/op`) | After (`ns/op`) | Improvement |
| --- | ---: | ---: | ---: |
| **`Operation` create + RAII destructor** | 229.7 | **38.1** | **6.03× faster (−83.4%)** |
| **`BufferLock` RAII lock + destructor** | 393.8 | **219.3** | **1.80× faster (−44.3%)** |
| **`FrameEncoder` 100-TextBlock encode (no commit)** | 2,183.3 | **764.8** | **2.85× faster (−65.0%)** |
| **`FrameEncoder` 100-TextBlock encode + commit** | 4,226.8 | **2,801.6** | **1.51× faster (−33.7%)** |
| **`SignalTable` atomic load (`1024` slots)** | 0.3 | **0.3** | parity (0.3 ns) |
| **`SignalTable` store + `apply` (`1024` slots)** | 39.8 | **39.6** | parity (39.6 ns) |

### Standard `samples/CApi/cpp/call_overhead` (C vs C++ wrapper overhead, `-O2`)

| Operation | Direct C (`ns/op`) | C++ Wrapper (`ns/op`) | Added Overhead |
| --- | ---: | ---: | ---: |
| **Write `FontSize` (`double`)** | 36.3 | **33.7** | **−2.6 ns** |
| **Read `FontSize` (`double`)** | 7.6 | **7.6** | **0.0 ns** |
| **Write `Text` (`string_view`)** | 66.7 | **65.7** | **−1.0 ns** |
| **Raise `Click` (no handler → C++ lambda handler)** | 30.2 | **51.8** | +21.6 ns |

---

## 2. Binary Size Comparison (C++17 vs C11 vs Blood vs Native Rust)

| Binary | Linkage | Unstripped | `strip -x` | Full `strip` | `__TEXT` | `__text` | Ratio vs Rust Quartz (stripped) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| **C++17 `cranpose_bench`** *(header-only `ferroui.hpp`, all 3 screens)* | Direct `libferroui_capi.dylib` | 169,360 B (165.4 KiB) | 157,480 B (153.8 KiB) | **157,464 B (153.8 KiB)** | 114,688 B | **81,536 B (79.6 KiB)** | **139.7× smaller** (app binary) |
| **C++17 `call_overhead`** | Direct `libferroui_capi.dylib` | 37,936 B (37.0 KiB) | 36,504 B (35.6 KiB) | **36,472 B (35.6 KiB)** | 16,384 B | **3,672 B (3.6 KiB)** | **603.1× smaller** (app binary) |
| **C11 `cranpose_bench`** | Direct `libferroui_capi.dylib` | 125,720 B (122.8 KiB) | 103,816 B (101.4 KiB) | 103,800 B (101.4 KiB) | 81,920 B | 59,324 B (57.9 KiB) | 211.9× smaller |
| **Blood `cranpose_bench`** | Blood + C11 shim (`dlopen`) | 405,067 B (395.6 KiB) | 405,120 B (395.6 KiB) | 402,832 B (393.4 KiB) | 360,448 B | 286,244 B (279.5 KiB) | 53.3× smaller |
| **Rust `perf-compare-ferroui` (Quartz)** | Rust static | 33,104,176 B (31.57 MiB) | 24,058,256 B (22.94 MiB) | 21,480,128 B (20.49 MiB) | 18,104,320 B | 16,094,172 B | 1.00× |

Even including the entire 1.16 MiB `bindings/cpp/full/ferroui.hpp` header, C++ inline templates and zero-overhead RAII dead-strip down to **153.8 KiB stripped** (**79.6 KiB** `__text`).

---

## 3. Cranpose End-to-End Benchmarks (`2560 × 1640`, 60 warm-up + 240 frames)

### 3.1 Throughput & Frame-Time Breakdown

| Scenario | Backend / Mode | Setup (ms) | Mutate (ms/f) | Engine (ms/f) | Wall (ms/f) | FPS | p50 (ms) | p95 (ms) | p99 (ms) | Max (ms) | Drift | Spikes |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **wall/14** *(14,910 tiles)* | Quartz CPU (Direct) | 2,207.7 | **0.0021** | 0.5998 | **0.6020** | **1,661.2** | 0.563 | 0.780 | 0.844 | 0.987 | 1.01× | 0.00% |
| **wall/14** *(14,910 tiles)* | Quartz-Metal GPU (`NO_READBACK=1`) | 1,994.9 | 0.0034 | 1.2373 | 1.2407 | 806.0 | 0.959 | 3.551 | 6.672 | 7.231 | 1.88× | 3.75% |
| **wall/20** *(58,696 tiles)* | Quartz CPU (Direct) | 20,482.8 | **0.0024** | 0.7115 | **0.7139** | **1,400.8** | 0.672 | 0.904 | 1.029 | 1.260 | 1.03× | 0.00% |
| **wall/20** *(58,696 tiles)* | Quartz CPU (Signals) | 20,378.2 | **0.0023** | 0.7094 | **0.7117** | **1,405.1** | 0.673 | 0.880 | 0.980 | 1.138 | 0.99× | 0.00% |
| **wall/20** *(58,696 tiles)* | Quartz-Metal GPU (`NO_READBACK=1`) | 19,306.6 | 0.0035 | 1.4626 | 1.4661 | 682.1 | 1.223 | 3.163 | 6.550 | 7.403 | 1.21× | 3.33% |
| **gauntlet/8** *(full viewport)* | Quartz CPU (Direct) | 121.8 | **0.1775** | 45.0297 | **45.2072** | **22.1** | 44.865 | 49.035 | 51.709 | 71.255 | 1.01× | 0.00% |
| **gauntlet/8** *(full viewport)* | Quartz-Metal GPU (`NO_READBACK=1`) | 295.8 | **0.1651** | 16.7084 | **16.8734** | **59.3** | 16.385 | 22.397 | 24.351 | 24.810 | 1.04× | 0.00% |
| **gauntlet/16** *(full viewport)* | Quartz CPU (Direct) | 369.9 | **1.1562** | 125.7051 | **126.8613** | **7.9** | 121.650 | 170.405 | 178.848 | 198.119 | 1.00× | 0.00% |
| **gauntlet/16** *(full viewport)* | Quartz CPU (Signals) | 370.6 | **1.2236** | 126.2660 | 127.4897 | **7.8** | 122.135 | 170.993 | 180.394 | 188.736 | 1.00× | 0.00% |
| **gauntlet/16** *(full viewport)* | Quartz-Metal GPU (`NO_READBACK=1`) | 281.4 | **1.2191** | 70.2575 | **71.4766** | **14.0** | 66.964 | 116.191 | 123.292 | 127.375 | 1.04× | 0.00% |
| **patchwork/12** *(9 patches + Chat)* | Quartz CPU (Direct) | 555.6 | **0.5770** | 15.6778 | **16.2548** | **61.5** | 15.850 | 22.966 | 26.374 | 27.030 | 1.37× | 0.00% |
| **patchwork/12** *(9 patches + Chat)* | Quartz-Metal GPU (`NO_READBACK=1`) | 324.1 | **0.5580** | 9.9061 | **10.4641** | **95.6** | 9.776 | 15.732 | 16.955 | 18.048 | 1.22× | 0.00% |
| **patchwork/17** *(9 patches + Chat)* | Quartz CPU (Direct) | 2,789.2 | **1.1245** | 37.3234 | **38.4479** | **26.0** | 38.489 | 59.159 | 70.752 | 87.829 | 1.70× | 0.42% |
| **patchwork/17** *(9 patches + Chat)* | Quartz CPU (Signals) | 2,772.8 | **1.1411** | 37.5377 | 38.6788 | **25.9** | 38.616 | 61.427 | 66.906 | 72.722 | 1.69× | 0.00% |
| **patchwork/17** *(9 patches + Chat)* | Quartz-Metal GPU (`NO_READBACK=1`) | 1,829.2 | **1.1017** | 22.8947 | **23.9964** | **41.7** | 21.820 | 36.263 | 55.924 | 60.380 | 1.02× | 2.50% |

### 3.2 Stability & Memory Profile

| Scenario | Backend / Mode | Worst-16f (ms) | Post-Scope Live Handles† | OS Max RSS (MiB) | OS Peak Footprint (MiB) |
| --- | --- | ---: | ---: | ---: | ---: |
| **wall/14** | Quartz CPU (Direct) | 0.672 | 53 | 596.3 | 521.5 |
| **wall/20** | Quartz CPU (Direct) | 0.814 | 53 | 2,008.4 | 1,878.4 |
| **gauntlet/8** | Quartz CPU (Direct) | 47.719 | 53 | 142.1 | 118.2 |
| **gauntlet/16** | Quartz CPU (Direct) | 130.810 | 53 | 252.2 | 228.3 |
| **gauntlet/16** | Quartz-Metal GPU | 78.901 | 53 | 274.6 | 580.6 |
| **patchwork/12** | Quartz CPU (Direct) | 22.745 | 3,995 | 255.2 | 225.3 |
| **patchwork/17** | Quartz CPU (Direct) | 61.596 | 15,733 | 637.2 | 592.1 |
| **patchwork/17** | Quartz-Metal GPU | 36.796 | 15,733 | 777.5 | 1,070.7 |

> † Because `WallScreen`/`GauntletScreen`/`PatchworkScreen` use RAII `ferroui::Object` wrappers, destroying `scr` at the end of its branch releases every screen-owned handle automatically (leaving only the 53 handles of `Swatches` + `window` on Wall/Gauntlet, plus active `ScrollPatch` frame-store handles on Patchwork until `window` closes).

---

## 4. Key Takeaways

- **Zero wrapper overhead vs C11**: C++17 matches or beats direct C11 on mutation cost (`gauntlet/16`: **1.156 ms** C++ vs `1.392 ms` C11 because `std::string_view` passes compile-time/known lengths directly without `strlen`; `patchwork/17`: **1.125 ms** C++ vs `1.122 ms` C11).
- **Major speedup from `ferroui.hpp` fixes**: Caching `dlsym` in RAII destructors (`Operation`, `BufferLock`, `SliceView`) and removing `std::vector::resize()` zero-fills in `FrameEncoder` delivered **1.5×–6.0×** faster binding primitives and pushed C++ 100-TextBlock binary frame commit (**2,801.6 ns**) ahead of C11's sequential frame calls (**3,475.7 ns**).
