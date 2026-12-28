# FerroUI C11 (Direct C ABI) Cranpose Benchmarks & Binary Sizes

End-to-end performance, memory, binary-size, and low-level FFI microbenchmark report for **direct C11 (`clang 21.0.0 -O3`)** driving FerroUI through `src/FerroUI.CApi/include/ferroui.h` (`samples/CApi/cranpose_bench/`, `samples/CApi/call_overhead.c`), serving as the **zero-wrapper C ABI baseline** across all 12 language bindings (Epic [#2549](https://github.com/wieslawsoltes/FerroUI/issues/2549), Issue [#2550](https://github.com/wieslawsoltes/FerroUI/issues/2550)).

---

## 1. Test Environment & Methodology

| Parameter | Value |
| --- | --- |
| **Hardware** | Apple M3 Pro (11 cores), 18 GiB unified memory |
| **OS** | macOS 26.6 (`arm64`) |
| **Compiler** | Apple `clang 21.0.0`, `-std=c11 -O3 -Wall -Wextra -Werror` (`-O2` for `call_overhead.c`) |
| **Shared C ABI library** | `libferroui_capi.dylib` (`rustc 1.90.0 --release`, `type-tables,areas,headless-quartz` / `headless-quartz-metal`) |
| **Viewport** | `1280 × 820` DIP @ `2.0×` scale = `2560 × 1640` physical pixels |
| **Frame schedule** | `60` warm-up frames + `240` measured frames per scenario |
| **Parity features** | 100% viewport fill (`sets = 2/3`), `TextTrimming::CharacterEllipsis`, `StackedLayer`s parented inside `content > area`, 6×4 `TableBlock`, O(1) `ferro_panel_move_child`, batched `FrameEncoder` (`ferro_frame_commit_bytes`) `ScrollPatch`, `C11` atomic shared-memory signals (`_Atomic uint64_t`) |

---

## 2. Binary Size Comparison (C11 vs Blood vs Native Rust)

| Binary | Linkage | Unstripped | `strip -x` | Full `strip` | `__TEXT` | `__text` | Ratio vs Rust Quartz (stripped) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| **C11 `cranpose_bench`** *(all 3 screens + Chat + Signals)* | Direct `libferroui_capi.dylib` | 125,720 B (122.8 KiB) | 103,816 B (101.4 KiB) | **103,800 B (101.4 KiB)** | 81,920 B | **59,324 B (57.9 KiB)** | **211.9× smaller** (app binary) |
| **C11 `call_overhead`** | Direct `libferroui_capi.dylib` | 36,608 B (35.8 KiB) | 35,768 B (34.9 KiB) | **35,736 B (34.9 KiB)** | 16,384 B | **2,900 B (2.8 KiB)** | **615.5× smaller** (app binary) |
| **Blood `cranpose_bench`** | Blood + C11 shim (`dlopen`) | 405,067 B (395.6 KiB) | 405,120 B (395.6 KiB) | 402,832 B (393.4 KiB) | 360,448 B | 286,244 B (279.5 KiB) | 53.3× smaller |
| **Shared `libferroui_capi.dylib`** *(CPU Quartz)* | Rust `cdylib` | 31,857,496 B (30.38 MiB) | 31,857,536 B (30.38 MiB) | — | 28,360,704 B | 24,215,956 B | 1.48× |
| **Rust `perf-compare-ferroui` (Quartz)** | Rust static | 33,104,176 B (31.57 MiB) | 24,058,256 B (22.94 MiB) | 21,480,128 B (20.49 MiB) | 18,104,320 B | 16,094,172 B | 1.00× |

Direct C11 establishes the lower bound for application binary size at **101.4 KiB stripped** (**57.9 KiB** ARM64 `__text`), **3.88× smaller** than Blood's 393.4 KiB executable and **211.9× smaller** than the statically linked Rust binary.

---

## 3. Low-Level FFI Microbenchmarks (`samples/CApi/call_overhead.c`)

Median of 9 samples (1024 shared-memory signal slots, `libferroui_capi.dylib`):

| Operation | C11 Direct (`ns/op`) | Blood C ABI (`ns/op`) | Native Rust (`ns/op`) |
| --- | ---: | ---: | ---: |
| **Shared-memory signal load (atomic)** | **0.8** | 1.0 | 1.6 *(direct getter)* |
| **Call frame dispatcher** | **4.2** | — | — |
| **`ferro_retain` + `ferro_release`** | **4.6** | — | — |
| **`ferro_retain` + `ferro_release` (table)** | **4.5** | — | — |
| **Read `FontSize` (`ferro_get_f64_or`)** | **8.7** | 11.1 | 1.6 |
| **Write `FontSize` (`ferro_set_f64`)** | **34.2** | 40.0 | 28.3 |
| **Write `FontSize` (function table)** | **47.3** | — | — |
| **Signal store + `ferro_signals_apply`** | **39.7** | 41.6 | 36.0 |
| **Frame: 100 memo text blocks (1 changes)** | **1,789.3** | — | — |
| **Frame: 100 text blocks (1 changes)** | **3,475.7** | 3,216.0 | — |
| **100 writes of `FontSize` (`ferro_set_values` batch)** | **3,730.9** | — | — |
| **100 setter calls (`ferro_set_f64`)** | **3,801.5** | — | — |
| **Signal: 100 stores + 1 `apply`** | **3,986.7** | — | — |

---

## 4. Cranpose End-to-End Benchmarks (Quartz CPU, Quartz-Metal GPU & Signals)

All runs measured `240` frames after `60` warm-up frames at `2560 × 1640` physical pixels.

### 4.1 Throughput & Frame-Time Breakdown

| Scenario | Backend / Mode | Setup (ms) | Mutate (ms/f) | Engine (ms/f) | Wall (ms/f) | FPS | p50 (ms) | p95 (ms) | p99 (ms) | Max (ms) | Drift | Spikes |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **wall/14** *(14,910 tiles)* | Quartz CPU (Direct) | 2,248.1 | **0.0019** | 0.6043 | **0.6062** | **1,649.6** | 0.565 | 0.787 | 0.870 | 0.983 | 1.00× | 0.00% |
| **wall/14** *(14,910 tiles)* | Quartz-Metal GPU (`NO_READBACK=1`) | 1,975.8 | 0.0038 | 1.2735 | 1.2773 | 782.9 | 1.032 | 2.788 | 6.294 | 6.749 | 1.30× | 2.92% |
| **wall/20** *(58,696 tiles)* | Quartz CPU (Direct) | 20,480.6 | **0.0020** | 0.6908 | **0.6929** | **1,443.2** | 0.657 | 0.839 | 1.052 | 1.229 | 1.04× | 0.00% |
| **wall/20** *(58,696 tiles)* | Quartz CPU (Signals) | 20,412.6 | 0.0026 | 0.7288 | 0.7314 | 1,367.3 | 0.705 | 0.917 | 1.083 | 1.287 | 0.93× | 0.00% |
| **wall/20** *(58,696 tiles)* | Quartz-Metal GPU (`NO_READBACK=1`) | 19,301.2 | 0.0036 | 1.4376 | 1.4412 | 693.9 | 1.141 | 3.736 | 6.847 | 7.783 | 2.06× | 3.75% |
| **gauntlet/8** *(full viewport)* | Quartz CPU (Direct) | 117.5 | **0.1897** | 41.9968 | **42.1864** | **23.7** | 41.767 | 46.363 | 48.582 | 50.219 | 1.01× | 0.00% |
| **gauntlet/8** *(full viewport)* | Quartz-Metal GPU (`NO_READBACK=1`) | 112.5 | 0.1774 | 16.6082 | **16.7856** | **59.6** | 16.423 | 21.597 | 25.649 | 26.360 | 1.07× | 0.00% |
| **gauntlet/16** *(full viewport)* | Quartz CPU (Direct) | 345.3 | **1.3915** | 113.6640 | **115.0555** | **8.7** | 108.708 | 154.957 | 159.977 | 160.399 | 1.00× | 0.00% |
| **gauntlet/16** *(full viewport)* | Quartz CPU (Signals) | 344.6 | **1.3596** | 113.9938 | 115.3534 | **8.7** | 109.035 | 154.732 | 160.375 | 187.574 | 1.00× | 0.00% |
| **gauntlet/16** *(full viewport)* | Quartz-Metal GPU (`NO_READBACK=1`) | 291.2 | **1.3592** | 64.8079 | **66.1671** | **15.1** | 60.033 | 107.506 | 112.925 | 118.605 | 1.02× | 0.00% |
| **patchwork/12** *(9 patches + Chat)* | Quartz CPU (Direct) | 558.7 | **0.5786** | 15.7047 | **16.2832** | **61.4** | 15.789 | 23.193 | 26.397 | 27.043 | 1.38× | 0.00% |
| **patchwork/12** *(9 patches + Chat)* | Quartz-Metal GPU (`NO_READBACK=1`) | 416.2 | 0.5604 | 9.6190 | **10.1794** | **98.2** | 9.615 | 15.237 | 17.819 | 20.600 | 1.24× | 0.42% |
| **patchwork/17** *(9 patches + Chat)* | Quartz CPU (Direct) | 2,771.1 | **1.1218** | 36.9267 | **38.0484** | **26.3** | 38.139 | 58.892 | 68.146 | 72.702 | 1.71× | 0.00% |
| **patchwork/17** *(9 patches + Chat)* | Quartz CPU (Signals) | 2,741.5 | **1.1195** | 37.2174 | 38.3368 | **26.1** | 38.006 | 58.844 | 69.906 | 79.874 | 1.71× | 0.42% |
| **patchwork/17** *(9 patches + Chat)* | Quartz-Metal GPU (`NO_READBACK=1`) | 1,809.1 | **1.1127** | 22.7594 | **23.8720** | **41.9** | 21.859 | 36.858 | 55.659 | 62.017 | 1.03× | 2.08% |

### 4.2 Stability & Memory Profile

| Scenario | Backend / Mode | Worst-16f (ms) | Live C ABI Handles | OS Max RSS (MiB) | OS Peak Footprint (MiB) |
| --- | --- | ---: | ---: | ---: | ---: |
| **wall/14** | Quartz CPU (Direct) | 0.668 | 56 | 595.8 | 521.0 |
| **wall/20** | Quartz CPU (Direct) | 0.775 | 56 | 2,011.1 | 1,877.6 |
| **wall/20** | Quartz-Metal GPU | 2.430 | 56 | 2,116.7 | 2,366.7 |
| **gauntlet/8** | Quartz CPU (Direct) | 44.265 | 1,453 | 142.2 | 118.3 |
| **gauntlet/8** | Quartz-Metal GPU | 19.232 | 1,453 | 143.8 | 406.5 |
| **gauntlet/16** | Quartz CPU (Direct) | 121.237 | 8,158 | 246.6 | 222.8 |
| **gauntlet/16** | Quartz-Metal GPU | 72.581 | 8,158 | 268.2 | 506.9 |
| **patchwork/12** | Quartz CPU (Direct) | 22.844 | 7,914 | 255.5 | 225.7 |
| **patchwork/12** | Quartz-Metal GPU | 12.533 | 7,914 | 297.4 | 587.1 |
| **patchwork/17** | Quartz CPU (Direct) | 58.651 | 32,307 | 639.8 | 594.8 |
| **patchwork/17** | Quartz-Metal GPU | 34.839 | 32,307 | 782.8 | 1,079.5 |

---

## 5. Key Findings & Takeaways

1. **Zero-wrapper C ABI floor**: Direct C11 achieves `0.0019–0.0020 ms/f` mutation on `wall/14`–`wall/20` (**1,649.6 / 1,443.2 FPS** on Quartz CPU), `0.190 ms/f` on `gauntlet/8`, `1.39 ms/f` on `gauntlet/16`, and `1.12 ms/f` on `patchwork/17` (**26.3 FPS** CPU / **41.9 FPS** Metal GPU).
2. **Tight parity with Blood & Rust**: After Epic [#2531](https://github.com/wieslawsoltes/FerroUI/issues/2531), C11 and Blood match within **1–2%** on every scenario (`gauntlet/16` CPU: `115.06 ms` C vs `114.75 ms` Blood; `patchwork/17` CPU: `38.05 ms` C vs `38.75 ms` Blood; `patchwork/17` Metal: `23.87 ms` C vs `23.94 ms` Blood), proving that well-designed compiled bindings add negligible overhead above direct C.
3. **Minimal memory overhead**: C11 uses **40–75 MiB less RSS** than Blood on Gauntlet and Patchwork (`142.2 MiB` vs `185.4 MiB` on `gauntlet/8`, `246.6 MiB` vs `293.4 MiB` on `gauntlet/16`, `639.8 MiB` vs `717.4 MiB` on `patchwork/17`) because there is zero managed heap or language runtime overhead above `libferroui_capi.dylib`.
4. **How to run**:
   ```bash
   clang -std=c11 -O3 -Isrc/FerroUI.CApi/include samples/CApi/cranpose_bench/main.c \
     -Ltarget/release -lferroui_capi -Wl,-rpath,target/release -lm -lpthread -o /tmp/cranpose_c
   PERF_SCENARIO=patchwork PERF_TIER=17 /tmp/cranpose_c
   ```
