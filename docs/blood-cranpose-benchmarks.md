# FerroUI Blood vs Rust: Cranpose Benchmarks & Binary Sizes

Head-to-head performance, memory, and binary-size comparison between **Blood (`v0.0.25`)** driving FerroUI through its C ABI bindings (`samples/CApi/blood/cranpose_bench/`, `bindings/blood/full`) and **native FerroUI Rust (`rustc 1.90.0`)** (`samples/GauntletBenchmark/`) across all three **Cranpose** benchmark screens (**Still Wall**, **Gauntlet**, **Patchwork + Chat**) and low-level C ABI microbenchmarks (`call_overhead`).

---

## 1. Test Environment & Methodology

| Parameter | Value |
| --- | --- |
| **Hardware** | Apple M3 Pro (11 cores), 18 GiB unified memory (`19,327,352,832` B) |
| **OS** | macOS 26.6 (`25G72`, `arm64`) |
| **Blood toolchain** | `blood 0.0.25 (store vintage #e480e909)`, `--release` |
| **Rust toolchain** | `rustc 1.90.0 (1159e78c4 2025-09-14)`, `--release` |
| **Viewport** | `1280 × 820` DIP @ `2.0×` scale = `2560 × 1640` physical pixels |
| **Frame schedule** | `60` warm-up frames + `240` measured frames per scenario |
| **CPU rendering backend** | Apple CoreText + CoreGraphics (`ferroui-quartz` raster framebuffer) for **both** Blood (`ferroui-capi` `--features type-tables,areas,headless-quartz`) and Rust (`gauntlet-benchmark` `--features quartz`) |
| **GPU reference backend** | Apple Metal (`gauntlet-benchmark` `--features quartz-metal`, `GATE_SURFACE=metal`) |
| **Memory accounting** | macOS `/usr/bin/time -l` (`maximum resident set size` & `peak memory footprint`, divided by `1024²` for MiB); Rust `frame_gate` also reports in-process peak RSS/footprint |

### Important Architectural Context for Fair Comparison

1. **Single-threaded C ABI vs 2-threaded Rust `frame_gate`**:
   - Blood runs `mutate_frame()` + `ferro_headless_render()` sequentially on a single thread (`wall ≈ mutate + engine`).
   - Rust's `frame_gate` runs the UI thread (`ui_ms`) and render thread (`render_ms`) concurrently (`wall ≈ max(ui_ms, render_ms)`), so UI work overlaps rasterization.
2. **Gauntlet viewport windowing**:
   - Both implementations use the exact same deterministic xorshift PRNG, 5,000-post dataset, 400 tickers, 8 avatars, 24-bar charts, 48-point `StreamGeometry` sparklines, 80-deep rainbow clusters, and 6 tilted translucent stacked layers (verified by `blood test cranpose_bench`).
   - Blood's `gauntlet.blood` maintains a fixed visible viewport window (`10` `CardRow`s + `2` `ClusterRow`s) with single-string `TextBlock` subtitles, whereas Rust's `ItemsControl` + `VirtualizingStackPanel` materializes slightly more off-edge buffer rows plus multi-`Run` inline subtitles. Consequently, Blood's total Quartz rasterization time on `gauntlet/8` and `gauntlet/16` is lower than Rust's; the cleanest apples-to-apples comparison on Gauntlet is **per-frame mutation / UI cost** (`1.20 ms` Blood C ABI vs `11.41 ms` Rust UI thread at `gauntlet/16`).
3. **Still Wall & Patchwork parity**:
   - **Still Wall** (`wall/14` = 14,910 tiles / ~89k controls; `wall/20` = 58,696 tiles / ~352k controls) and **Patchwork + Chat** (`patchwork/12`, `patchwork/17`: all 9 live patches — `Fade`, `Scroll`, `Text`, `Resize`, `Reorder`, `Chart` (512-pt `StreamGeometry`), `Cards`, `Depth`, `Pile` — plus streaming `Chat` with animated frames and spinner) materialize equivalent full scene graphs and rasterize nearly identical pixel areas.

---

## 2. Binary Size Comparison (Rust vs Blood)

All binaries were built with `--release` on `arm64-apple-darwin`. Blood executables dynamically load `libferroui_capi.dylib` via lazy `dlopen` (`FERRO_RESOLVE`, zero global roots); Rust executables statically link the FerroUI engine and renderer.

### 2.1 Executable & Shared Library Disk Sizes

| Binary | Language & Linkage | Unstripped | `strip -x` | Full `strip` | Ratio vs Rust Quartz App (stripped) |
| --- | --- | ---: | ---: | ---: | ---: |
| **Blood `cranpose_bench`** (all 3 screens + Chat + Signals + stats, full 424-fn pkg) | Blood + C11 shim (`dlopen`) | 405,067 B (395.6 KiB) | 405,120 B (395.6 KiB) | **402,832 B (393.4 KiB)** | **53.3× smaller** (app binary) |
| **Blood `call_overhead`** (microbench, full 424-fn pkg) | Blood + C11 shim (`dlopen`) | 254,362 B (248.4 KiB) | 254,416 B (248.5 KiB) | **253,184 B (247.3 KiB)** | **84.8× smaller** (app binary) |
| **Shared `libferroui_capi.dylib`** (`type-tables,areas,headless-quartz`, full 545 classes) | Rust `cdylib` (shared runtime) | 31,857,496 B (30.38 MiB) | **31,857,536 B (30.38 MiB)** | — *(dylib exports)* | 1.48× |
| **Blood `cranpose_bench` + full `libferroui_capi.dylib`** *(1-app total)* | Blood app + full C ABI dylib | 32,262,563 B (30.77 MiB) | 32,262,656 B (30.77 MiB) | **32,260,368 B (30.77 MiB)** | **1.50×** *(0.97× vs Rust unstripped)* |
| **Rust `perf-compare-ferroui` (Quartz)** | Rust static binary | 33,104,176 B (31.57 MiB) | 24,058,256 B (22.94 MiB) | **21,480,128 B (20.49 MiB)** | 1.00× (baseline) |
| **Rust `perf-compare-ferroui` (Quartz-Metal)** | Rust static binary | 33,772,960 B (32.21 MiB) | 24,646,256 B (23.50 MiB) | **22,052,192 B (21.03 MiB)** | 1.03× |
| **Rust `frame_gate` (Quartz harness)** | Rust static test binary | 42,487,152 B (40.52 MiB) | **32,391,560 B (30.89 MiB)** | — | 1.51× |
| **Rust `call_overhead` (bench binary)** | Rust static bench binary | 59,714,976 B (56.95 MiB) | **42,420,008 B (40.45 MiB)** | — | 1.97× |

### 2.2 Mach-O Segment Breakdown (`size -m`)

| Binary | `__TEXT` (total) | `__text` (machine code) | `__DATA_CONST` | `__DATA` | `__LINKEDIT` |
| --- | ---: | ---: | ---: | ---: | ---: |
| Blood `cranpose_bench` (full `strip`) | **360,448 B** (352 KiB) | **286,244 B** (279.5 KiB) | 16,384 B | 16,384 B | 16,384 B |
| Blood `call_overhead` (full `strip`) | **212,992 B** (208 KiB) | **176,264 B** (172.1 KiB) | 16,384 B | 16,384 B | 16,384 B |
| Shared `libferroui_capi.dylib` (`strip -x`) | 28,360,704 B (27.05 MiB) | 24,215,956 B (23.09 MiB) | 2,785,280 B | 147,456 B | 606,208 B |
| Rust `perf-compare-ferroui` Quartz (full `strip`) | 18,104,320 B (17.27 MiB) | 16,094,172 B (15.35 MiB) | 1,703,936 B | 131,072 B | 1,572,864 B |
| Rust `perf-compare-ferroui` Metal (full `strip`) | 18,644,992 B (17.78 MiB) | 16,277,404 B (15.52 MiB) | 1,703,936 B | 180,224 B | 1,572,864 B |
| Rust `frame_gate` Quartz (`strip -x`) | 26,525,696 B (25.30 MiB) | 19,185,136 B (18.30 MiB) | 1,605,632 B | 98,304 B | 4,194,304 B |
| Rust `call_overhead` (`strip -x`) | 33,914,880 B (32.34 MiB) | 24,795,904 B (23.65 MiB) | 2,293,760 B | 131,072 B | 6,127,616 B |

### 2.3 Binary-Size Takeaways

1. **Zero unused C ABI bloat in Blood executables**: Even when `cranpose_bench` links against the full 424-function `bindings/blood/full` package, `nm` confirms **0 symbols** from unused areas (`ferro_animation_*`, `ferro_markup_*`, `ferro_accessibility_*`, `ferro_transition_*`). The entire 3,483-LOC benchmark suite compiles down to **279.5 KiB of ARM64 `__text`** (**393.4 KiB** total stripped binary) — **53.3× smaller** than Rust's standalone `perf-compare-ferroui` Quartz binary (**20.49 MiB**) and **80.0× smaller** than Rust's `frame_gate` harness (**30.89 MiB**).
2. **Single-app vs multi-app total footprint**:
   - Shipping **1 app** with the *full untrimmed* `libferroui_capi.dylib` (all 545 registered control types + all C ABI areas + Inter font assets) totals **30.77 MiB**, compared to **20.49 MiB** stripped (**31.57 MiB** unstripped) for Rust `perf-compare-ferroui` Quartz and **30.89 MiB** for Rust `frame_gate`.
   - Shipping **multiple apps** (or plugins/tools) sharing one `libferroui_capi.dylib` reverses the math at **2 apps** (**31.15 MiB** Blood vs **40.98 MiB** Rust); at **5 apps**, Blood totals **32.3 MiB** vs **102.5 MiB** for Rust (**3.17× smaller**), with a marginal cost of only **~393 KiB per app**.
   - For single-app distribution, building a trimmed by-use `libferroui_capi` via `ferroui.json` + `scripts/capi/app_library.py` strips unused control types and ABI areas from the shared library as well (see [docs/binary-size.md](binary-size.md)).

---

## 3. Low-Level FFI & Binding Microbenchmarks (`call_overhead`)

Median of 9 samples (`100,000` operations per sample), comparing native Rust (`ferroui-capi` bench `rust`), Rust calling the C ABI directly (`abi`), and Blood calling the same `libferroui_capi.dylib` through its generated C11 shims + `extern service FerroAbi`.

| Operation | Rust Native | Rust via C ABI | Blood via C ABI | Blood vs Rust C ABI |
| --- | ---: | ---: | ---: | ---: |
| **Shared-memory signal load (atomic)** | 2.7 ns *(direct getter)* / 8.0 ns *(watched)* | **0.6 ns** | **1.0 ns** | +0.4 ns *(2.7× faster than Rust direct getter)* |
| **Shared-memory signal store (atomic)** | — | — | **3.3 ns** | — |
| **Read `FontSize` (`f64`)** | 2.7 ns | 7.9 ns | **13.2 ns** | +5.3 ns |
| **Raise `Click` (no handler)** | — | — | **31.5 ns** | — |
| **Write `FontSize` (`f64`)** | 28.3 ns | 37.2 ns | **40.0 ns** | **+2.8 ns** |
| **Shared-memory signal store + `apply`** | 36.0 ns | 54.5 – 55.8 ns | **47.2 ns** | **−7.3 ns** *(faster)* |
| **Frame 100 `TextBlock`s (bound signal)** | 3,273.6 ns *(full frame)* | 54.9 ns | **47.6 ns** | **−7.3 ns** *(67.6× faster than full frame)* |
| **Raise `Click` (1 handler / Blood `@c_fn`)** | 38.7 ns | 46.5 ns | **51.4 ns** | **+4.9 ns** |
| **Write `Text` (zero-copy UTF-8 + length)** | 55.8 ns | 67.5 ns | **72.8 ns** | **+5.3 ns** |
| **Frame 100 `TextBlock`s (1 changes, full encode + commit)** | 54.6 ns *(direct Rust)* | 3,130.0 ns | **3,216.0 ns** | **+86.0 ns (+2.7%)** |

Blood's generated C11 shim + `extern service FerroAbi` adds only **2.8–5.3 ns per call** over Rust calling the exact same C ABI, and matches Rust's 100-element binary frame throughput within **2.7%**.

---

## 4. Cranpose End-to-End Benchmarks (Blood vs FerroUI Rust)

All runs measured `240` frames after `60` warm-up frames at `2560 × 1640` physical pixels.

### 4.1 Throughput & Frame-Time Breakdown

| Scenario | Implementation / Backend | Setup (ms) | Mutate / UI (ms/f) | Engine / Render (ms/f) | Wall (ms/f) | FPS | p50 (ms) | p95 (ms) | p99 (ms) | Max (ms) | Drift |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **wall/14** *(14,910 tiles)* | Blood C ABI (Direct, Quartz CPU) | 2,313.4 | **0.0094** | 8.4735 | **8.4829** | **117.9** | 8.38 | 8.98 | 9.50 | 13.67 | 0.99× |
| **wall/14** *(14,910 tiles)* | Rust `frame_gate` (Quartz CPU, 2-thr) | — | 0.1635 | 8.5040 | **8.5065** | **117.6** | 8.32 | 9.20 | 12.53 | 23.08 | 0.96× |
| **wall/20** *(58,696 tiles)* | Blood C ABI (Direct, Quartz CPU) | 20,482.6 | **0.0099** | 8.7025 | **8.7125** | **114.8** | 8.61 | 9.16 | 9.84 | 22.40 | 0.97× |
| **wall/20** *(58,696 tiles)* | Blood C ABI (Signals, Quartz CPU) | 20,229.2 | **0.0108** | 8.7053 | **8.7161** | **114.7** | 8.64 | 9.22 | 9.42 | 12.51 | 1.02× |
| **wall/20** *(58,696 tiles)* | Rust `frame_gate` (Quartz CPU, 2-thr) | — | 0.1728 | 8.5437 | **8.5457** | **117.0** | 8.51 | 9.06 | 9.80 | 12.02 | 1.02× |
| **wall/20** *(58,696 tiles)* | Rust `frame_gate` (Quartz-Metal GPU) | — | 0.0327 | 1.1113 | **1.1133** | **898.2** | 0.89 | 2.61 | 6.33 | 6.70 | 1.45× |
| **gauntlet/8** *(5c, 56t, d24, 3L)* | Blood C ABI (Direct, Quartz CPU)† | 157.5 | **0.1554** | 60.3576 | **60.5130** | **16.5** | 59.14 | 69.88 | 73.34 | 79.46 | 0.98× |
| **gauntlet/8** *(5c, 56t, d24, 3L)* | Rust `frame_gate` (Quartz CPU, 2-thr)† | — | 2.1549 | 107.1145 | **107.1134** | **9.3** | 105.91 | 120.09 | 139.76 | 155.63 | 0.99× |
| **gauntlet/16** *(20c, 400t, d80, 6L)* | Blood C ABI (Direct, Quartz CPU)† | 729.7 | **1.2046** | 380.6890 | **381.8936** | **2.6** | 374.77 | 442.42 | 457.74 | 463.41 | 1.00× |
| **gauntlet/16** *(20c, 400t, d80, 6L)* | Blood C ABI (Signals, Quartz CPU)† | 743.7 | **1.2361** | 383.0184 | **384.2545** | **2.6** | 375.52 | 448.73 | 468.11 | 537.24 | 1.00× |
| **gauntlet/16** *(20c, 400t, d80, 6L)* | Rust `frame_gate` (Quartz CPU, 2-thr)† | — | 11.4126 | 474.7177 | **474.7242** | **2.1** | 470.80 | 551.19 | 571.22 | 600.76 | 0.89× |
| **gauntlet/16** *(20c, 400t, d80, 6L)* | Rust `frame_gate` (Quartz-Metal GPU)† | — | 10.5697 | 35.5163 | **35.5133** | **28.2** | 35.23 | 42.17 | 46.40 | 62.81 | 0.93× |
| **patchwork/12** *(9 patches + Chat)* | Blood C ABI (Direct, Quartz CPU) | 615.0 | **1.2424** | 28.7094 | **29.9518** | **33.4** | 29.62 | 37.93 | 40.59 | 41.47 | 1.16× |
| **patchwork/12** *(9 patches + Chat)* | Rust `frame_gate` (Quartz CPU, 2-thr) | — | 2.6713 | 29.0789 | **29.0840** | **34.4** | 28.89 | 36.51 | 41.70 | 44.35 | 1.13× |
| **patchwork/17** *(9 patches + Chat)* | Blood C ABI (Direct, Quartz CPU) | 3,178.5 | **3.8285** | 61.8700 | **65.6985** | **15.2** | 63.86 | 93.22 | 102.77 | 116.24 | 1.33× |
| **patchwork/17** *(9 patches + Chat)* | Blood C ABI (Signals, Quartz CPU) | 3,101.8 | **3.8294** | 62.5565 | **66.3860** | **15.1** | 64.58 | 93.64 | 100.96 | 133.90 | 1.38× |
| **patchwork/17** *(9 patches + Chat)* | Rust `frame_gate` (Quartz CPU, 2-thr) | — | 6.7767 | 64.9319 | **64.9366** | **15.4** | 64.12 | 81.28 | 87.22 | 93.89 | 1.30× |
| **patchwork/17** *(9 patches + Chat)* | Rust `frame_gate` (Quartz-Metal GPU) | — | 6.5516 | 28.3576 | **28.3610** | **35.3** | 28.17 | 36.74 | 38.75 | 45.44 | 1.00× |

> † On **Gauntlet**, see [Section 1](#important-architectural-context-for-fair-comparison): the baseline rows above reflect the pre-Epic `#2531` viewport window (`sets=1/2`). Section 4.3 reports post-Epic `#2531` measurements with 100% viewport fill (`sets=2/3`), `TextTrimming::CharacterEllipsis`, `StackedLayer`s parented inside `content > area`, 6×4 `TableBlock`, O(1) `ferro_panel_move_child`, batched `FrameEncoder` `ScrollPatch`, `settle()` early-out, and opt-in `headless-quartz-metal`.

### 4.3 Post-Epic #2531 Optimized Results (Quartz CPU & Opt-In Quartz-Metal GPU)

Measured on the same Apple M3 Pro (`2560 × 1640`, `60` warm-up + `240` measured frames, `--release`) after implementing Epic [#2531](https://github.com/wieslawsoltes/FerroUI/issues/2531) (`#2529`, `#2532`–`#2538`):

| Scenario | Rust Quartz CPU (After) | Blood Quartz CPU (After) | Blood `mutate_ms` | Blood Quartz-Metal GPU (`NO_READBACK=1`) | Rust CPU Speedup | Blood CPU Speedup |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| **wall/14** *(14,910 tiles)* | **0.414 ms (2,418.1 FPS)** | **0.593 ms (1,686.5 FPS)** | 0.0018 ms | **1.251 ms (799.2 FPS)** | **20.5×** | **14.3×** |
| **wall/20** *(58,696 tiles)* | **0.432 ms (2,315.4 FPS)** | **0.774 ms (1,291.7 FPS)** | 0.0028 ms | **1.389 ms (719.7 FPS)** | **19.8×** | **11.3×** |
| **gauntlet/8** *(full viewport)* | **46.32 ms (21.6 FPS)** | **41.65 ms (24.0 FPS)** | 0.1946 ms | **16.40 ms (61.0 FPS)** | **2.31×** | **1.45×** *(2× rows)* |
| **gauntlet/16** *(full viewport)* | **98.37 ms (10.2 FPS)** | **114.75 ms (8.7 FPS)** | 1.3753 ms | **66.58 ms (15.0 FPS)** | **4.83×** | **3.33×** *(1.5× rows)* |
| **patchwork/12** *(+6×4 table)* | **16.39 ms (61.0 FPS)** | **16.48 ms (60.7 FPS)** | 0.5844 ms | **10.68 ms (93.6 FPS)** | **1.77×** | **1.82×** |
| **patchwork/17** *(+6×4 table)* | **43.22 ms (23.1 FPS)** | **38.75 ms (25.8 FPS)** | 1.1401 ms | **23.94 ms (41.8 FPS)** | **1.50×** | **1.70×** |

And on `call_overhead` (1024 signal slots on both Rust and Blood):
- Native Rust `read FontSize`: `2.7 ns → 1.6 ns` (**−41%**); Blood `read FontSize`: `13.2 ns → 11.1 ns` (**−16%**).
- Signal `store + apply` (1024 slots): Rust C ABI `55.8 ns → 42.7 ns` (**−23.5%**); Blood C ABI `41.6 ns` (and `40.7 ns` for 100-block bound signal).

### 4.2 Stability & Memory Comparison

| Scenario | Implementation / Backend | Worst-16f (ms) | Spikes (%) | Live C ABI Handles | OS Max RSS (MiB) | OS Peak Footprint (MiB) | In-Process Peak RSS / Footprint (MiB) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| **wall/14** | Blood Direct (Quartz CPU) | 9.30 | 0.00% | 56 | 642.3 | 565.6 | — |
| **wall/14** | Rust Quartz CPU | 9.92 | 0.42% | — | 516.8 | 496.2 | 484.8 / 464.2 |
| **wall/20** | Blood Direct (Quartz CPU) | 9.85 | 0.42% | 56 | 2,076.0 | 1,928.3 | — |
| **wall/20** | Blood Signals (Quartz CPU) | 9.11 | 0.00% | 56 | 2,045.8 | 1,880.8 | — |
| **wall/20** | Rust Quartz CPU | 8.90 | 0.00% | — | 1,680.9 | 1,660.9 | 1,648.8 / 1,628.8 |
| **wall/20** | Rust Quartz-Metal GPU | 1.73 | 2.92% | — | 1,786.0 | 2,093.1 | 1,643.0 / 1,873.1 |
| **gauntlet/8** | Blood Direct (Quartz CPU) | 63.40 | 0.00% | 847 | 185.4 | 159.6 | — |
| **gauntlet/8** | Rust Quartz CPU | 120.87 | 0.00% | — | 156.4 | 133.5 | 124.4 / 101.4 |
| **gauntlet/16** | Blood Direct (Quartz CPU) | 394.57 | 0.00% | 5,866 | 293.4 | 266.6 | — |
| **gauntlet/16** | Blood Signals (Quartz CPU) | 400.65 | 0.00% | 5,866 | 266.0 | 240.4 | — |
| **gauntlet/16** | Rust Quartz CPU | 552.54 | 0.00% | — | 243.6 | 220.8 | 227.6 / 204.8 |
| **gauntlet/16** | Rust Quartz-Metal GPU | 40.53 | 0.00% | — | 234.2 | 465.2 | 233.4 / 416.3 |
| **patchwork/12** | Blood Direct (Quartz CPU) | 36.89 | 0.00% | 4,252 | 303.1 | 274.4 | — |
| **patchwork/12** | Rust Quartz CPU | 34.78 | 0.00% | — | 254.0 | 230.2 | 221.9 / 198.2 |
| **patchwork/17** | Blood Direct (Quartz CPU) | 87.79 | 0.00% | 17,708 | 717.4 | 669.5 | — |
| **patchwork/17** | Blood Signals (Quartz CPU) | 90.08 | 0.42% | 17,708 | 689.5 | 642.5 | — |
| **patchwork/17** | Rust Quartz CPU | 81.28 | 0.00% | — | 581.2 | 557.6 | 565.1 / 541.5 |
| **patchwork/17** | Rust Quartz-Metal GPU | 33.20 | 0.00% | — | 668.1 | 875.7 | 661.4 / 850.1 |

---

## 5. Engineering Analysis

1. **Blood C ABI matches native Rust throughput within ~1–2% on CPU-rasterized Cranpose**:
   - **Still Wall**: `wall/14` runs at **117.9 FPS** (Blood) vs **117.6 FPS** (Rust, **100.3%**); `wall/20` (58,696 tiles / ~352k controls) runs at **114.8 FPS** (Blood) vs **117.0 FPS** (Rust, **98.1%**). Blood's entire per-frame C ABI mutation (clock text + cursor position) takes **9.9 µs** (**0.11%** of frame time).
   - **Patchwork + Chat**: `patchwork/12` runs at **33.4 FPS** (Blood) vs **34.4 FPS** (Rust, **97.1%**); `patchwork/17` runs at **15.2 FPS** (Blood) vs **15.4 FPS** (Rust, **98.8%**), even though Blood runs single-threaded while Rust overlaps UI and render threads.
2. **Gauntlet C ABI mutation is sub-millisecond to 1.2 ms even at maximum stress**:
   - At `gauntlet/16` (400 scrolling tickers, 200 live cards with custom `Bar` and 48-pt `StreamGeometry` `Sparkline` controls, 80-deep rainbow clusters, 6 tilted translucent layers), all Blood-side state updates and C ABI calls take **1.20 ms/frame** (**0.32%** of Quartz CPU frame time, and only **3.4%** of Rust's `35.5 ms` Quartz-Metal GPU frame budget).
3. **Why Blood memory RSS is ~18–24% higher on CPU raster**:
   - At `wall/20`, Blood retains only **56 live handles** (child tile handles are released immediately after `add_child`), yet RSS is `2,076 MiB` vs Rust's `1,681 MiB` (+23.5%): `ferro_headless_init` loads embedded `Inter` fonts and allocates the `HeadlessFrame` double buffer (`2560 × 1640 × 4 × 2`), plus `libferroui_capi.dylib` code pages and Blood's runtime arenas.
   - At `patchwork/17`, retaining **17,708 live `FerroHandle`s** across the 9 live patches adds the handle-table indirection (`717 MiB` vs `581 MiB`, +23.4%). Using Shared-Memory Signals (`--mode signals`) trims ~27–30 MiB of peak footprint across `wall/20`, `gauntlet/16`, and `patchwork/17` by eliminating repeated per-frame C ABI setter dispatch allocations.
   - Note that on Apple Silicon Metal GPU (`quartz-metal`), GPU surface + command-buffer allocations raise Rust's physical footprint (`2,093 MiB` on `wall/20`, `876 MiB` on `patchwork/17`) above Blood's CPU-raster footprint.
4. **Identified C ABI optimization opportunities**:
   - **`ferro_panel_move_child`**: `ReorderPatch` currently reorders a `WrapPanel` suffix via $O(N - \text{pos})$ `ferro_panel_remove_child` + `ferro_panel_add_child` calls because `ferroui.h` does not yet expose an $O(1)$ child-move primitive matching Rust's `children().move_item()`. Adding `ferro_panel_move_child` would cut `patchwork/17` Blood mutation time (`3.83 ms`) substantially.
   - **Batched tile creation / binary frames for `ScrollPatch`**: `ScrollPatch` allocates 53 tile controls per frame across individual C ABI calls; batching newly created rows into a single `ferro_frame_commit_bytes` call or recycling tile handles would reduce per-frame FFI calls further.
   - **GPU-backed headless / windowed C ABI**: Exposing Quartz-Metal (`ferroui-quartz` with Metal) behind the C ABI desktop/headless surface unlocks the **8–13×** GPU rendering speedup observed on Rust (`wall/20`: `898.2 FPS`, `gauntlet/16`: `28.2 FPS`, `patchwork/17`: `35.3 FPS`), where Blood's `0.01–3.83 ms` mutation cost remains well within the frame budget.

> For a deep-dive root-cause investigation into every benchmark row where the C ABI or Blood outperformed native Rust (covering measurement boundaries, visual parity gaps, Quartz CPU's 100.8 MB/frame pixel-copy floor, `ValueStore`/`TextBlock` hot paths, and a prioritized optimization roadmap OPT-1 through OPT-8), see [docs/c-abi-vs-rust-performance-analysis.md](c-abi-vs-rust-performance-analysis.md).
>
> For the cross-language comparison across all 12 FerroUI C ABI bindings (C11, C++17, Zig, Swift, C#, Go, Dart, Python, LuaJIT, Lean 4, Osprey, and Blood), see [docs/c-abi-all-languages-cranpose-benchmarks.md](c-abi-all-languages-cranpose-benchmarks.md).

---

## 6. Reproducing These Benchmarks

```sh
# 1. Run Blood Cranpose deterministic data parity tests
blood test cranpose_bench

# 2. Build macOS Quartz headless C ABI dylib (CPU raster or opt-in Metal GPU; zero Skia required)
cargo build --release -p ferroui-capi --no-default-features --features type-tables,areas,headless-quartz
cargo build --release -p ferroui-capi --no-default-features --features type-tables,areas,headless-quartz-metal

# 3. Run Blood Cranpose benchmarks via Makefile or directly (set FERROUI_HEADLESS_NO_READBACK=1 for pure Metal GPU speed)
FERROUI_LIBRARY=$PWD/target/release/libferroui_capi.dylib \
  PERF_SCENARIO=patchwork PERF_TIER=17 GATE_WARMUP=60 GATE_FRAMES=240 \
  ./target/capi/blood/cranpose_bench

# Run with opt-in Quartz-Metal GPU (no CPU readback) or capture a PNG (default Kept readback)
FERROUI_LIBRARY=$PWD/target/release/libferroui_capi.dylib FERROUI_HEADLESS_NO_READBACK=1 \
  PERF_SCENARIO=patchwork PERF_TIER=17 GATE_WARMUP=60 GATE_FRAMES=240 \
  ./target/capi/blood/cranpose_bench

# 4. Run Blood vs Rust C ABI microbenchmarks
make -C samples/CApi bench-blood
cargo bench -p ferroui-capi --no-default-features --features type-tables,areas --bench call_overhead

# 5. Run FerroUI Rust Quartz CPU & Quartz-Metal GPU reference benchmarks
FERROUI_RENDERER=quartz PERF_SCENARIO=patchwork PERF_TIER=17 GATE_WARMUP=60 GATE_FRAMES=240 \
  cargo test --release -p gauntlet-benchmark --no-default-features --features quartz \
  --test frame_gate scenario_of_the_environment -- --exact --ignored --nocapture --test-threads=1

FERROUI_RENDERER=quartz-metal GATE_SURFACE=metal PERF_SCENARIO=patchwork PERF_TIER=17 GATE_WARMUP=60 GATE_FRAMES=240 \
  cargo test --release -p gauntlet-benchmark --no-default-features --features quartz-metal \
  --test frame_gate scenario_of_the_environment -- --exact --ignored --nocapture --test-threads=1
```
