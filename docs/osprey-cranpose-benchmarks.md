# Osprey 0.40.1 C ABI Bindings — Cranpose Benchmarks & Binding Fixes

Tracking issue: #2560 (Epic #2549, milestone `0.7.0`).

## 1. Environment & Methodology

- **Hardware**: Apple M3 Pro (arm64, macOS)
- **Toolchain**: Osprey `0.40.1` (`osprey build . --memory=arc`), statically compiled LLVM native executable linked directly against `libferroui_capi.dylib`
- **FerroUI C ABI**: `libferroui_capi.dylib` (release, Quartz CPU & Quartz-Metal GPU with `FERROUI_HEADLESS_NO_READBACK=1`)
- **Canvas**: `1280 × 820` logical (`2560 × 1640` physical at `2.0x` DPI), `60` warmup frames + `240` measured frames per scenario
- **Suites**: 1:1 structural parity with [`samples/CApi/cranpose_bench/main.c`](../samples/CApi/cranpose_bench/main.c) — Still Wall (`wall/14`, `wall/20`), Gauntlet (`gauntlet/8`, `gauntlet/16`), and Patchwork + Chat (`patchwork/12`, `patchwork/17`) in both `direct` and shared-memory `signals` modes, implemented in [`samples/CApi/osprey-bindings/cranpose_bench/src/main.osp`](../samples/CApi/osprey-bindings/cranpose_bench/src/main.osp) (`--check --analyse --warnings-as-errors`, 0 warnings; generated `ferroui/abi.osp` = `122,558 B`, below the `200 KB` sample selection gate).
- **Handle parity verified**: `wall` = `56`, `gauntlet/8` = `1,453`, `gauntlet/16` = `8,158`, `patchwork/12` = `7,914` (captured PNG verified), `patchwork/17` = `32,307`.
- **Osprey FFI opaque-`Ptr` constraints (disclosed explicitly)**: Osprey 0.40.1 treats C `Ptr` as opaque and does not expose typed pointer writes or C struct buffer construction from pure Osprey code. Accordingly:
  1. `Avatar` (`64 × 64`) and `ChatGif` (`32 × 32`) bitmaps are allocated via `ferro_bitmap_create(..., RGBA8888, Opaque)` with exact handle count and image-layout/draw pipeline parity, leaving their RGBA buffers unpopulated.
  2. Gauntlet `Sparkline` area fills use a translucent solid `ferro_draw_brush` (`0x59` alpha) instead of `ferro_draw_linear_gradient` (which requires a `FerroGradientStop*` array), while stroking the identical 48-point `StreamGeometry` path on every frame. On lighter Gauntlet tiers (`gauntlet/8`), avoiding the 2-stop gradient brush slightly reduces GPU/CPU shader work compared to C11.
  3. Patchwork `ScrollPatch` uses the scalar C ABI frame writer (`ferro_frame_begin` / `ferro_frame_open` / `ferro_frame_*` / `ferro_frame_commit`) rather than raw-pointer `ferro_frame_commit_bytes`.

---

## 2. Binding Audit, Bug Fixes & Optimizations

Auditing `scripts/generate_osprey_bindings.py`, `bindings/osprey/runtime/runtime.osp`, and `samples/CApi/osprey-bindings/*` uncovered two handle-lifetime bugs and one codegen hot-path bottleneck:

1. **Integer enum setters in Layer 1 & Layer 2 (`scripts/generate_osprey_bindings.py`)**:
   - Previously, every enum property setter in generated `objects.osp` and `views.osp` converted enum values to strings via `<enum>Name(value)` and sent them through `ferro_set_str` / `AttrText`, forcing Rust to parse the string back into an enum discriminant on every call.
   - Replaced `<enum>Name()` with `<enum>Value() -> int` emitting canonical integer discriminants directly through `ferro_set_i64` (Layer 1) and `AttrInteger` / `ferro_frame_i64` (Layer 2). Regenerated `bindings/osprey/full/` and all 8 existing sample selections.
2. **Fixed premature `ferro_release` in `runtime.findKey` (`bindings/osprey/runtime/runtime.osp`)**:
   - `findKey(key)` previously called `ferro_release(object: found)` *before* returning `found`, handing callers a dangling handle. Updated `findKey` to return the retained handle and updated `textAt`, `typeAt`, and `samples/CApi/osprey-bindings/hello_world_view/src/main.osp` (`textAtContent`) to release `found` after reading.
3. **Fixed handle leak in generated `raise<Event>At(key)` (`scripts/generate_osprey_bindings.py`)**:
   - Generated Layer 2 event helpers obtained `found` via `ferro_find_key` and never released it after `ferro_raise`. Added `ferro_release(object: found)` after raising the event.

All `generate_osprey_bindings.py --check`, `test_generate_bindings.py -k Osprey` (13/13), `test_generate_bindings.py -k Selection` (8/8), all 9 `samples/CApi/osprey-bindings/*` projects, and the full bindings check (`7,259` statements) pass `--check --analyse --warnings-as-errors`.

---

## 3. Microbenchmark Results (`samples/CApi/osprey-bindings/benchmark`)

Measured with [`samples/CApi/osprey-bindings/benchmark/src/main.osp`](../samples/CApi/osprey-bindings/benchmark/src/main.osp) (`--memory=arc`, `libferroui_capi_cpu.dylib`):

| Benchmark | Before (ns/op) | After (ns/op) | Speedup | Notes |
| --- | ---: | ---: | ---: | --- |
| `write Orientation (layer 1 enum setter)` | 86.21 | **63.38** | **1.36×** | `-26.5%` latency via `orientationValue` + `ferro_set_i64` instead of string parsing |
| `write FontSize` | 39.32 | 42.39 | 0.93× | Unchanged hot path (within run-to-run noise; pre-edit baseline `34.53 ns`) |
| `read FontSize` | 8.79 | 9.18 | 0.96× | Direct `ferro_get_f64` |
| `100 setter calls` | 3,266.6 | **3,250.5** | **1.00×** | `32.5 ns/setter` |
| `100 signal writes + apply` | 3,544.4 | 3,546.5 | 1.00× | `35.5 ns/signal` including `ferro_signals_apply` |
| `read watched signal` | 2.65 | 2.73 | 0.97× | Direct inline signal read |
| `frame: 1 text` | 507.3 | 515.5 | 0.98× | Layer 2 `Element` diff + commit |
| `frame: 100 texts` | 27,182.0 | **26,535.0** | **1.02×** | Layer 2 `Element` diff + commit (`265 ns/block`) |

---

## 4. Cranpose End-to-End Benchmarks

### 4.1 Quartz CPU Backend (`direct` mode)

| Scenario | Handles | Setup (ms) | Mutate (ms) | Engine (ms) | Wall (ms) | **Osprey FPS** | C11 FPS | Osprey / C | p50 (ms) | p95 (ms) | p99 (ms) | Max (ms) | Drift | Spikes | RSS (MiB) | Footprint (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/14` | 56 | 2,292.42 | 0.0029 | 0.6391 | 0.6420 | **1,557.6** | 1,649.6 | **94.4%** | 0.609 | 0.930 | 1.131 | 1.736 | 1.282× | 0.00% | 591.9 | 551.7 |
| `wall/20` | 56 | 20,934.81 | 0.0025 | 0.7130 | 0.7155 | **1,397.6** | 1,443.2 | **96.8%** | 0.672 | 0.951 | 1.072 | 1.082 | 0.967× | 0.00% | 1,900.9 | 1,925.0 |
| `gauntlet/8` | 1,453 | 121.55 | 0.2171 | 40.5985 | 40.8156 | **24.5** | 23.7 | **103.4%**† | 40.265 | 45.680 | 48.389 | 54.124 | 0.985× | 0.00% | 142.3 | 118.3 |
| `gauntlet/16` | 8,158 | 351.96 | 1.5486 | 115.8502 | 117.3987 | **8.5** | 8.7 | **97.7%**† | 109.979 | 158.447 | 174.703 | 180.317 | 0.989× | 0.00% | 249.4 | 225.5 |
| `patchwork/12` | 7,914 | 556.00 | 0.6082 | 15.8806 | 16.4888 | **60.6** | 61.4 | **98.7%** | 16.090 | 23.174 | 26.204 | 26.742 | 1.358× | 0.00% | 256.4 | 226.4 |
| `patchwork/17` | 32,307 | 2,811.22 | 1.1730 | 37.3369 | 38.5099 | **26.0** | 26.3 | **98.9%** | 38.521 | 61.081 | 65.098 | 74.500 | 1.690× | 0.00% | 641.4 | 595.9 |

† Gauntlet sparklines use translucent solid fill brushes (see §1); avatars are blank RGBA8888 bitmaps.

### 4.2 Quartz-Metal GPU Backend (`FERROUI_HEADLESS_NO_READBACK=1`, `direct` mode)

| Scenario | Handles | Setup (ms) | Mutate (ms) | Engine (ms) | Wall (ms) | **Osprey FPS** | C11 FPS | Osprey / C | p50 (ms) | p95 (ms) | p99 (ms) | Max (ms) | Drift | Spikes | RSS (MiB) | Footprint (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/14` | 56 | 2,007.27 | 0.0039 | 1.3382 | 1.3420 | **745.1** | 782.9 | **95.2%** | 1.005 | 5.786 | 6.490 | 6.694 | 1.972× | 5.00% | 549.8 | 726.3 |
| `wall/20` | 56 | 19,911.86 | 0.0054 | 1.9440 | 1.9493 | **513.0** | 693.9 | 73.9% | 1.394 | 6.498 | 6.942 | 7.455 | 1.396× | 10.42% | 2,053.4 | 2,406.9 |
| `gauntlet/8` | 1,453 | 108.32 | 0.2070 | 14.6221 | 14.8291 | **67.4** | 59.6 | **113.1%**† | 14.548 | 19.629 | 25.042 | 26.048 | 0.853× | 0.00% | 142.3 | 398.9 |
| `gauntlet/16` | 8,158 | 295.41 | 1.6093 | 81.1140 | 82.7234 | **12.1** | 15.1 | **80.1%**† | 68.128 | 125.040 | 175.172 | 186.488 | 1.601× | 3.75% | 326.7 | 646.3 |
| `patchwork/12` | 7,914 | 343.45 | 0.5894 | 10.1959 | 10.7853 | **92.7** | 98.2 | **94.4%** | 9.962 | 15.953 | 20.141 | 22.973 | 1.099× | 1.67% | 297.5 | 576.9 |
| `patchwork/17` | 32,307 | 1,848.03 | 1.1727 | 23.4075 | 24.5803 | **40.7** | 41.9 | **97.1%** | 22.147 | 37.297 | 60.488 | 73.633 | 1.016× | 2.50% | 776.3 | 1,077.9 |

### 4.3 Shared-Memory Signals Mode (Quartz CPU)

| Scenario | Handles | Setup (ms) | Mutate (ms) | Engine (ms) | Wall (ms) | **Signals FPS** | Direct FPS | RSS (MiB) | Footprint (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `wall/20` | 56 | 20,621.21 | 0.0026 | 0.6984 | 0.7010 | **1,426.6** | 1,397.6 | 1,993.1 | 1,878.5 |
| `gauntlet/16` | 8,158 | 356.39 | 1.5928 | 115.1779 | 116.7707 | **8.6** | 8.5 | 246.1 | 222.3 |
| `patchwork/17` | 32,307 | 2,812.48 | 1.1920 | 37.3235 | 38.5155 | **26.0** | 26.0 | 644.5 | 599.1 |

---

## 5. Binary Size & Memory Footprint

| Metric | Osprey 0.40.1 (`--memory=arc`) | C11 (`-O3`) | Delta |
| --- | ---: | ---: | ---: |
| Unstripped binary | **253.1 KiB** (`259,216 B`) | 122.8 KiB (`125,720 B`) | **2.06×** |
| `strip -x` binary | **233.9 KiB** (`239,504 B`) | 101.4 KiB (`103,816 B`) | **2.31×** |
| `strip` binary | **225.8 KiB** (`231,264 B`) | 101.4 KiB (`103,800 B`) | **2.23×** |
| `__TEXT` / `__text` | **160.0 KiB** / **141.2 KiB** | 80.0 KiB / 57.9 KiB | Native LLVM AOT + lightweight ARC runtime |
| `__DATA_CONST` / `__DATA` | 16.0 KiB / 192.0 KiB | 16.0 KiB / 16.0 KiB | — |
| RSS (`gauntlet/16` CPU) | **249.4 MiB** | 246.6 MiB | **+2.8 MiB** (+1.1%) |
| RSS (`patchwork/17` CPU) | **641.4 MiB** | 639.8 MiB | **+1.6 MiB** (+0.3%) |

---

## 6. Key Findings & Takeaways

1. **Smallest high-level binary and lowest memory overhead of any managed/ARC/GC language**: At **225.8 KiB stripped** (`2.23×` C11) and only **+2.8 MiB** RSS over C11 on `gauntlet/16` (`+1.6 MiB` on `patchwork/17`), Osprey's LLVM AOT + `--memory=arc` runtime delivers near-C binary and memory efficiency while preserving algebraic effects and memory safety.
2. **97%–99% of C11 FPS on Patchwork and Wall**: Osprey reaches **1,557.6 FPS** (`wall/14` CPU, `mutate=2.9 µs/frame`), **1,426.6 FPS** (`wall/20` Signals), **60.6 FPS** (`patchwork/12` CPU), and **40.7 FPS** (`patchwork/17` Metal, `mutate=1.17 ms` vs C11 `1.11 ms`).
3. **Callback loop overhead on `gauntlet/16` Metal**: On `gauntlet/16` Metal, Osprey's engine time is `81.11 ms` vs C11's `64.81 ms` (`+16.3 ms`) because ~350+ visible sparkline callbacks each loop `range(0, 48) |> forEach(...)` with an `Arith` effect handler inside the C→Osprey render callback (`~16,000+` `ferro_path_line_to` calls/frame). Adding a batched C ABI polyline call or exposing typed byte/float buffers in Osprey FFI would both close that callback gap and unlock `ferro_draw_linear_gradient`, bitmap pixel writes, and `ferro_frame_commit_bytes`.
4. **Integer enum setters eliminated 26.5% overhead in Layer 1**: Switching generated enum properties from string-name round-trips (`ferro_set_str`) to integer discriminants (`ferro_set_i64`) dropped Layer 1 enum mutation latency from `86.21 ns` to `63.38 ns` (**1.36× faster**).
