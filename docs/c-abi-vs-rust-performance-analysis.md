# Root-Cause Investigation: Why Some C ABI and Blood Benchmarks Outperform Native FerroUI Rust (and Proposed Optimizations)

In [docs/blood-cranpose-benchmarks.md](blood-cranpose-benchmarks.md), several microbenchmark and Cranpose results on macOS ARM64 (Apple M3 Pro, `2560 × 1640`, `--release`, Quartz CPU raster) show the **C ABI** or **Blood (`v0.0.25`)** beating **native FerroUI Rust (`rustc 1.90.0`)** — or Blood beating Rust calling the exact same C ABI.

This report audits every one of those anomalies down to exact source files, line numbers, memory traffic, and rendered frames, separating:

- **Bucket A — Measurement-Boundary, Label, and Build-Profile Asymmetries** (not true runtime wins)
- **Bucket B — Benchmark Scene-Graph and Fidelity Differences** (Blood doing less work per frame in specific screens)
- **Bucket C — Genuine FerroUI Rust Engine, `ferroui-quartz`, `ferroui-capi`, and Benchmark Bottlenecks** (real optimization opportunities)

Markers follow [docs/porting/performance/README.md](porting/performance/README.md): **`[M]`** measured directly on Apple M3 Pro (`macOS 26.6`, `arm64`), **`[E]`** estimated from code and measured bounds, **`[H]`** hypothesis requiring before/after measurement when implemented.

---

## 1. Anomaly Matrix

Every benchmark row from [docs/blood-cranpose-benchmarks.md](blood-cranpose-benchmarks.md) where C ABI or Blood was faster than native Rust (or Blood faster than Rust C ABI):

| # | Benchmark & Metric | Blood / C ABI `[M]` | Rust Baseline `[M]` | Delta | Primary Root Causes |
| --- | --- | ---: | ---: | ---: | --- |
| **1** | `call_overhead`: Shared-mem signal load (`FontSize`) | **0.6 ns** (Rust C ABI) / **1.0 ns** (Blood) | **2.7 ns** (Rust `font_size()`) / **8.0 ns** (`call_overhead` `"rust"` col) | **2.7–4.5×** vs Rust (`8–13×` vs col) | **A**: `"rust"` col (`8.0 ns`) is `ferro_get_f64_or`, not Rust. **C**: Rust `ValueStore::get_value` does 2× `RefCell::borrow` + `Vec` scan + `Rc` deref vs 1 flat `AtomicU64` load. |
| **2** | `call_overhead`: 100 `TextBlock`s (bound signal) | **47.6 ns** (Blood) / **54.9 ns** (Rust C ABI) | **3,273.6 ns** (`call_overhead` `"rust"` col) | **60–69×** vs col | **A**: `"rust"` col (`3,273.6 ns`) is full 100-node C ABI frame re-encode (`write_texts + ferro_frame_commit`), NOT native Rust `set_text` (`54.6 ns`). |
| **3** | `call_overhead`: Signal store + `apply` | **47.2 ns** (Blood) | **54.5–55.8 ns** (Rust C ABI) | **1.15–1.18×** Blood over Rust C ABI | **A/C**: Blood allocates `256` slots (**4** dirty words) vs Rust bench `1024` slots (**16** dirty words); `signals.rs:585` linearly scans **all** `capacity/64` words. **A**: Blood links `libferroui_capi` (`panic = "abort"`) vs `cargo bench` (`panic = "unwind"`). |
| **4** | `wall/14` & `wall/20`: Mutate vs UI time & `wall/14` Wall | **0.0094 ms** mutate / **8.4829 ms** wall (`117.9 FPS`) | **0.1635 ms** UI / **8.5065 ms** wall (`117.6 FPS`) | **17.4×** mutate-vs-UI; **+0.3%** wall on `/14` | **A**: Blood `mutate_ms` excludes layout + recording + commit (folded into `engine_ms`). **C**: Quartz CPU wastes **~8.4 ms/frame (~100.8 MB/f)** allocating/swizzling/copying 16.8 MB framebuffers, hiding tile work and inflating Rust `wall/20` `ui_ms` **5.3×** (`0.173 ms` CPU vs `0.033 ms` Metal) via `frame_gate` 1 ms polling + allocator/cache contention. |
| **5** | `gauntlet/8` & `gauntlet/16`: Wall time & Mutate vs UI | **60.5 ms** (`/8`), **381.9 ms** (`/16`); mutate **0.155 / 1.205 ms** | **107.1 ms** (`/8`), **474.7 ms** (`/16`); UI **2.155 / 11.413 ms** | **1.77×** (`/8`), **1.25×** (`/16`) wall | **B**: Visual audit proves Blood under-fills the bottom ~35% (`/8`) and ~20% (`/16`) of the viewport (+30–60% more visible cards in Rust), omits `TextTrimming::CharacterEllipsis`, uses plain `TextBlock` subtitles (no 4-`Run` `InlineCollection`), and places `StackedLayer`s outside oscillating `content`. **C**: Rust `Clock::follow` clones 600+ `Rc`s/f, `TickerTile` sets `Foreground` 400×/f unconditionally, `TextBlock::on_property_changed` string-matches 18+ names, and Quartz CPU ignores `bounds` in `push_opacity`. |
| **6** | `patchwork/12` & `patchwork/17`: Engine vs Render & Total CPU | **61.87 ms** engine (incl. layout+commit+render), **65.70 ms** total CPU | **64.93 ms** render alone, **71.71 ms** total CPU | **1.05×** render alone; **−6.01 ms/f** total CPU | **B/C**: Rust `ChatView::status` shifts a **`LinearGradientBrush`** every frame, forcing Quartz CPU (`drawing.rs:1228`) to convert every glyph to Bezier `run.outlines()` + clip + gradient fill! Plus Rust draws SVG `Path` spinner, ~45 syntax-colored `Run`s (`DeviceMono`), 36-control `TableBlock`, double `VirtualizingStackPanel` (`ScrollPatch` + `Chat`), unbounded `FerroList` (+21.8 MiB RSS growth), `scroll_changed -> scroll_to_end()` double layout, and `TileView::bind` cloning `String` before `set_text`. |

---

## 2. Deep-Dive 1: `call_overhead` Microbenchmarks

### 2.1 Harness Column Labeling (`call_overhead.rs`)

In `src/FerroUI.CApi/benches/call_overhead.rs` (lines 22–25), the benchmark author explicitly reused the `"rust"` output column on `signal:*` rows to print the **C ABI call being replaced**, NOT a native Rust `FerroObject` operation:

- **`signal: a load of a watched value (FontSize)`** (`call_overhead.rs:497-503`):
  - `"rust"` column (`8.0 ns`) = `ferro_get_f64_or(handle, font_size, -1.0)` (a full C ABI call).
  - `"abi"` column (`0.6 ns`) = `f64::from_bits(values[slot].load(Ordering::Acquire))`.
- **`signal: a store and an apply (FontSize)`** (`call_overhead.rs:448-455`):
  - `"rust"` column (`36.0 ns`) = `ferro_set_f64(handle, font_size, size(i))` (whereas native Rust `TextBlock::set_font_size` on line 195 is **`28.3 ns`**).
- **`signal: a frame of 100, one bound value changes`** (`call_overhead.rs:529-551`):
  - `"rust"` column (`3,273.6 ns`) = `write_texts(...) + ferro_frame_commit(root)` (re-encoding and reconciling all 100 `TextBlock`s through the C ABI scalar frame writer), NOT native Rust `TextBlock::set_text` (`54.6 ns`, line 357).

### 2.2 Genuine Native Rust `ValueStore` Read Overhead (`2.7 ns` vs `0.6 ns` / `1.0 ns`)

Even when compared fairly against real native Rust `TextBlock::font_size()` (**`2.7 ns`** `[M]`), the C ABI shared-memory atomic load (**`0.6 ns`** in Rust, **`1.0 ns`** in Blood `[M]`) is still **2.7×–4.5× faster**.

Tracing `TextBlock::font_size()` (`src/FerroUI.Controls/text_block.rs:1274`) -> `ValueStore::get_value` (`src/FerroUI.Base/property_store/value_store.rs:806-819`) -> `EffectiveValue::value` (`src/FerroUI.Base/property_store/effective_value.rs:485-487`):

```rust
// value_store.rs:806-814
pub fn get_value<T: StyledValue>(&self, owner: &FerroObject, property: &'static StyledProperty<T>) -> T {
    {
        let values = self.effective_values.borrow();           // 1st RefCell borrow + guard
        if let Some(index) = Self::find(&values, property.id()) { // linear/binary scan of Vec<(u32, Rc<dyn ...>)>
            return unsafe {
                T::from_storage_trusted(
                    cast_effective_value::<T::Storage>(&*values[index].1).value() // Rc pointer chase + 2nd RefCell::borrow()
                )
            };
        }
    }
    ...
}
```

Every native Rust read of a scalar styled property pays:
1. `RefCell::borrow()` on `ValueStore::effective_values` (`Vec<(u32, EffectiveValueRef)>`).
2. `Self::find` (`value_store.rs:1830-1838`) scanning `values` by `property.id()`.
3. Heap pointer dereference through `Rc<EffectiveValue<T>>`.
4. A **second** `RefCell::borrow()` inside `EffectiveValue<T>::value()` (`effective_value.rs:471,486`), even when `T` is a `Copy` 8-byte scalar like `f64` or `bool`.
5. For `TextBlock::text()` (**`17.1 ns`** `[M]`, `text_block.rs:1256`), `Option<String>::clone()` additionally heap-allocates and copies the string on every read.

By contrast, `FerroSignalTable` (`src/FerroUI.CApi/signals.rs:66-82`) stores scalar values in a flat, process-static `values: &[AtomicU64]` array: reading a slot compiles to a single bounds check + L1-cached `ldar` (`Acquire` load) with zero `RefCell` borrows, zero `Vec` scans, and zero pointer chases.

### 2.3 Why Blood Beat Rust C ABI on `signal store + apply` (`47.2 ns` vs `54.5–55.8 ns`)

Two concrete code differences account for Blood's **7.3–8.6 ns** lead over Rust calling the exact same C ABI:

1. **$O(\text{capacity}/64)$ linear dirty-word scan in `ferro_signals_apply()` (`src/FerroUI.CApi/signals.rs:585`)**:
   ```rust
   for (word_index, word) in shared.dirty.iter().enumerate() {
       if word.load(Ordering::Relaxed) == 0 {
           continue;
       }
       ...
   }
   ```
   - Blood's `samples/CApi/blood/call_overhead/main.blood:66` initializes `ferroui.init_signals(256)` → **4** dirty words (`256 / 64`).
   - Rust's `src/FerroUI.CApi/benches/call_overhead.rs:430` initializes `ferro_signal_table(1024)` → **16** dirty words (`1024 / 64`).
   - Every `ferro_signals_apply()` call in the Rust benchmark scans **12 extra `AtomicU64` words** (~0.5–0.6 ns/word ≈ **~6–7 ns**). At larger table capacities (e.g., `65,536` slots = `1,024` words), every single `apply()` linearly scans 8 KiB even if only 1 slot changed.
   - Additionally, `signals::apply()` (`signals.rs:583-631`) takes two `STATE.with` borrows, `std::mem::take(&mut state.targets)`, clones `binding.object: Ref<FerroObject>`, and restores `state.targets` even when only a single scalar slot is dirty.

2. **Cargo Profile Asymmetry (`panic = "abort"` vs `panic = "unwind"`, `Cargo.toml:733-748`)**:
   - Blood runs against `libferroui_capi.dylib` compiled via `cargo build --release` (`[profile.release]`: `lto = "thin"`, **`panic = "abort"`**).
   - Root `Cargo.toml` defines no `[profile.bench]`; Cargo always forces **`panic = "unwind"`** for `cargo bench` and `cargo test --release` (noted in `Cargo.toml:745` and tracked by `#2425`), adding unwind cleanup paths around `Rc` drops, `RefCell` guards, and `Vec` operations inside `ValueStore` and `signals::apply()`.

---

## 3. Deep-Dive 2: Still Wall (`wall/14` & `wall/20`)

### 3.1 Timing Boundary Difference (`mutate_ms` vs `ui_ms`)

| Pipeline Stage | Blood `cranpose_bench` (`main.blood:104-111`) | Rust `frame_gate` (`frame_gate.rs:40-43,731-737`) |
| --- | --- | --- |
| Property mutations (`on_frame`) | `mutate_ms_per_frame` (**0.0099 ms** on `wall/20`) | `ui_ms_per_frame` (**0.1728 ms** CPU / **0.0327 ms** Metal) |
| Layout (`update_layout`), visual recording, compositor batch commit | Inside `engine_ms_per_frame` (`ferro_headless_render`, **8.7025 ms**) | Inside `ui_ms_per_frame` |
| `ServerCompositor::render()` + Quartz rasterization | Inside `engine_ms_per_frame` (same thread + `4× settle()`) | `render_ms_per_frame` (background `WokenRenderLoop`, **8.5437 ms**) |

Blood's `0.0094–0.0099 ms` `mutate_ms` measures **only** `set_str(clock)` + `set_f64(cursor.X/Y)`, whereas Rust's `ui_ms` measures `on_frame` + CoreText layout + visual recording + `Compositor::commit()` + `Dispatcher` overhead.

### 3.2 The 8.4 ms Quartz CPU Pixel-Shuffling Floor (`src/Quartz/FerroUI.Quartz/lib.rs:367-416`)

Observe a striking fact from the measured Still Wall numbers `[M]`:
- `wall/14` (**14,910 tiles**): Blood `8.48 ms`, Rust `8.51 ms`
- `wall/20` (**58,696 tiles** — **4× more tiles!**): Blood `8.71 ms`, Rust `8.55 ms`

Quadrupling the scene from 14,910 tiles to 58,696 tiles adds only **0.04–0.23 ms**, because `ServerCompositionTarget` retains the rendered scene in an offscreen `self.layer` (`server_composition_target.rs:583-591,729-775`) and repaints only the two tiny dirty rects (the clock text and the 3×3 cursor).

Why, then, does **both** Blood and Rust Still Wall sit on an **~8.4 ms floor** (vs **1.11 ms / 898 FPS** on Quartz-Metal GPU)? Look at `src/Quartz/FerroUI.Quartz/lib.rs:382-409`:

```rust
// src/Quartz/FerroUI.Quartz/lib.rs:382-409 (CPU Quartz, #[cfg(not(feature = "metal"))])
let (frame, props) = self.0.lock(scene);
let bitmap = Bitmap::new(frame.size(), frame.dpi());        // (1) Allocates fresh 16.8 MB CGBitmapContext!
frame.with_data(&mut |data| {
    bitmap.write(&bitmap::convert(                        // (2) Allocates 16.8 MB Vec, swizzles 4.2M RGBA->BGRA,
        data, frame.row_bytes() as usize, frame.size(),   //     memcpy into CGBitmapContext — EVEN WHEN
        frame.format(), frame.alpha_format(),             //     props.previous_frame_is_retained == false!
    ))
});
let output = bitmap.clone();
let done = Box::new(move || {
    let mut bytes = output.pixels();                      // (5) Allocates 16.8 MB Vec + memcpy out of CGBitmapContext!
    if frame.format() == PixelFormat::RGBA8888 {
        for p in bytes.chunks_exact_mut(4) { p.swap(0, 2) } // (5b) Scalar swizzle over 4,198,400 pixels!
    }
    let row = output.pixel_size().width as usize * 4;
    frame.with_data(&mut |data| {
        let stride = frame.row_bytes() as usize;
        for (y, source) in bytes.chunks_exact(row).enumerate() {
            data[y * stride..y * stride + row].copy_from_slice(source) // (6) Row-by-row 16.8 MB copy back!
        }
    });
    frame.dispose();
});
```

And in between steps `(2)` and `(5)`, because Quartz `Bitmap` (`src/Quartz/FerroUI.Quartz/bitmap.rs:456-463`) implements `can_blit() -> true` and `blit()` (via `CGBitmapContextCreateImage` + `CGContextDrawImage`, `native.m:833,1036-1046`) but **does not implement `blit_replacing()`**, `server_composition_target.rs:767-770` additionally runs:
- `(3)` `render_target_context.clear(Colors::TRANSPARENT)` — zeroes all 16.8 MB.
- `(4)` `layer.blit(...)` — alpha-composites 16.8 MB from `self.layer` into `bitmap`.

Every single Quartz CPU frame at `2560 × 1640` therefore performs **3 full 16.8 MB allocations/frees (~50.4 MB/frame)**, **~100.8 MB of memory traffic**, and **8,396,800 scalar RGBA↔BGRA pixel swaps** — costing ~8.4 ms even to move a 3×3 px cursor.

### 3.3 Why Rust `wall/20` `ui_ms` Jumped 5.3× on Quartz CPU (`0.1728 ms`) vs Metal (`0.0327 ms`), and Why Blood Edged `wall/14` (`8.48 ms` vs `8.51 ms`)

1. **`frame_gate.rs` 1 ms polling loop (`samples/GauntletBenchmark/tests/frame_gate.rs:731-764`)**:
   While the render thread spends `8.54 ms` in Quartz CPU pixel shuffling, `self.render_loop.wait_for_progress(Duration::from_millis(1))` times out **8–9 times per frame** (vs 1× on Metal's `1.11 ms` frame). Each timeout re-enters `Dispatcher::ui_thread().run_jobs(None)` (acquiring `DispatcherQueue` mutex + `Instant::now()`) and re-acquires `WokenRenderLoop::state`.
2. **Cross-thread allocator and L2/SLC cache contention**:
   At 117 FPS × ~100.8 MB/frame = **~11.8 GB/s** of `vm_allocate`/`free`/`memcpy` churn on the render thread, the UI thread's tiny per-frame allocations (`WallData::clock`, CoreText `CFAttributedString`, `Compositor::prepare_commit`) contend on allocator zones and run cold from cache — inflating Rust's UI thread from `0.0327 ms` (Metal) to `0.1728 ms` (Quartz CPU).
3. **Why Blood beat Rust by `0.024 ms` on `wall/14` (`8.4829 ms` vs `8.5065 ms`)**:
   Blood runs synchronously on one thread (no 2-thread `WokenRenderLoop` condvar/mutex wakeup or cross-thread `Dispatcher::post` callback), while `wall/14`'s smaller tree keeps `ferro_headless_render`'s `4× settle()` (`src/FerroUI.CApi/headless.rs:749-756`) overhead below `0.03 ms`. On `wall/20` (58,696 tiles), Blood's `4× settle()` + per-frame `vec![0u8; 16.8 MB]` allocation in `HeadlessWindowSurface::lock()` (`headless_window_surface.rs:161`) tips the balance slightly back toward Rust (`8.55 ms` vs `8.71 ms`).
4. **Extra `EffectiveValue` per non-bold `TextBlock`**:
   Rust's `Look::text` (`samples/GauntletBenchmark/gauntlet.rs:152`) calls `text.set_font_weight(FontWeight::Normal)` on every non-bold `TextBlock` (over 100k `TextBlock`s on `wall/20`), whereas Blood (`samples/CApi/blood/cranpose_bench/ui_helpers.blood:163`) skips setting the default `Normal` weight, keeping `ValueStore::effective_values` 1 slot shorter on every non-bold `TextBlock`.

---

## 4. Deep-Dive 3: Gauntlet (`gauntlet/8` & `gauntlet/16`)

Blood finished `gauntlet/8` **1.77× faster** (`60.51 ms` vs `107.11 ms`) and `gauntlet/16` **1.25× faster** (`381.89 ms` vs `474.72 ms`) on Quartz CPU, with `mutate_ms` (`0.155 / 1.205 ms`) **9.5×–13.9× lower** than Rust `ui_ms` (`2.155 / 11.413 ms`).

### 4.1 Scene-Graph & Visual Parity Gaps (Bucket B — Primary Cause of the 1.25×–1.77× Wall Gap)

Visual inspection of rendered Blood frames (`blood_gauntlet.png` and `blood_gauntlet_16.png`) alongside side-by-side code comparison (`samples/GauntletBenchmark/gauntlet.rs` vs `samples/CApi/blood/cranpose_bench/gauntlet.blood`) reveals **five concrete workload reductions** in Blood:

1. **Under-filled viewport (`gauntlet.blood:601`)**:
   - At `gauntlet/8` (`s = 0.35`), Blood materializes `sets = 1` (`5` `CardRow`s = 25 cards + `1` `ClusterRow`), leaving **~35% (~270 dp) of empty grey space** at the bottom of the 820 dp window. Rust's `VirtualizingStackPanel` fills the full viewport (~8 `CardRow`s + 1–2 `ClusterRow`s → **~60% more visible cards**).
   - At `gauntlet/16` (`s = 0.12`), Blood materializes `sets = 2` (`10` `CardRow`s = 200 cards + `2` `ClusterRow`s), leaving **~20% (~150 dp) empty** at the bottom. Rust's `VirtualizingStackPanel` fills that area with **~3–4 additional `CardRow`s (+60–80 cards = +30–40% more cards)** — each measured, CoreText-shaped, shadowed (`CGContextSetShadowWithColor`), sparklined (2× 48-pt `StreamGeometry` + linear gradient), and rasterized every frame.
2. **Missing `TextTrimming::CharacterEllipsis` in Blood (`ui_helpers.blood:169-175` vs `gauntlet.rs:157-164,837`)**:
   - Rust sets `TextTrimming::character_ellipsis()` on every card's `title`, `subtitle`, and `body`. Because `content.set_width(...)` oscillates every frame, FerroUI invokes `TextEllipsisHelper::collapse` (`src/FerroUI.Base/media/text_formatting/text_layout.rs:1121`) — shaping an extra `"…"` run and splitting/re-shaping truncated lines across ~600+ `TextBlock`s every frame.
   - Blood looked up `prop_text_trimming` (`ui_helpers.blood:78`) but never applied it in `make_paragraph` or `subtitle`.
3. **Plain `TextBlock` subtitle vs 4-`Run` `InlineCollection` (`gauntlet.rs:832-844` vs `gauntlet.blood:363`)**:
   - Rust builds an `InlineCollection` of 4 `Run` objects (`"by "`, bold `author`, `" · "`, colored `tag`) per card, taking `TextBlock`'s complex inline shaping path (`has_complex_content() == true`), which also disables `TextBlock`'s foreground-only fast repaint (`text_block.rs:1735`) and resize-no-redraw fast path (`text_block.rs:246`). Blood sets a single flat string (`"by ${post.author} . ${post.tag0}"`).
4. **`StackedLayer` tree placement (`gauntlet.rs:296-303` vs `gauntlet.blood:633-642`)**:
   - Rust places all `tier.layers` (`6` at `/16`, totaling 480 colored cell boxes + 480 `TextBlock`s) inside `content > area`, so oscillating `content.set_width(...)` invalidates and re-arranges `area` and checks layout across all 6 layers every frame.
   - Blood places the 6 `StackedLayer`s as siblings of `content` inside `body`, completely isolating them from `content.set_width(...)` layout invalidation.
5. **Fixed `TranslateTransform` scroll vs `ScrollViewer` + `ItemsControl` + `VirtualizingStackPanel`**:
   - Rust exercises `VirtualizingStackPanel` viewport recalculation, container realization/recycling, and `ScrollViewer` offset invalidation on every frame (`gauntlet.rs:283-289,337`); Blood scrolls a static `StackPanel` with `TranslateTransform.Y` and rebinds only when crossing `row_pitch`.

### 4.2 Genuine Rust & Engine Hotspots on Gauntlet (Bucket C)

Beyond the parity gaps and the `mutate_ms` vs `ui_ms` accounting boundary, our audit found **five real performance bottlenecks** in native Rust Gauntlet and FerroUI core:

1. **`Clock::advance()` borrows `RefCell` and clones `Rc` >600 times per frame (`samples/GauntletBenchmark/gauntlet.rs:62-71`)**:
   ```rust
   while let Some(on_frame) = ADVANCED.with_borrow(|advanced| advanced.get(index).map(|(_, f)| f.clone())) {
       on_frame(frame);
       index += 1;
   }
   ```
   At `gauntlet/16`, `ADVANCED` holds 400 `TickerTile`s + 260+ `CardView`s + 6 `StackedLayer`s (>660 entries). Each frame performs >660 thread-local `RefCell` borrows and `Rc::clone`/`drop` pairs, plus >400 `Swatches::get()` (`SWATCHES.with(Rc::clone)`) calls inside `TickerTile::on_frame` and `Bar::render`.
2. **Unconditional `set_foreground` on all 400 `TickerTile`s every frame (`gauntlet.rs:712-716`)**:
   Rust calls `self.change.set_foreground(Some(swatches.up.clone()))` on every ticker every frame even when the sign did not flip (~95% unchanged), whereas Blood caches `was_up` (`gauntlet.blood:718-721`) and skips unchanged calls.
3. **`TextBlock::on_property_changed` matches 18+ `&str` property names (`src/FerroUI.Controls/text_block.rs:173-219`)**:
   Every `set_text`, `set_foreground`, and `set_font_size` runs 3 property pointer comparisons followed by a string `match change.property().name()` across 18 string literals.
4. **`EffectiveValue::set_and_raise_core` mutates even when unchanged (`src/FerroUI.Base/property_store/effective_value.rs:1050-1059`)**:
   Even when `!value_changed`, lines 1052–1053 unconditionally call `owner.values().advance_value_generation()` and `self.value.replace(value)` (2nd `RefCell` borrow + dropping the replaced `String`/`Rc`), and `TextBlock::set_text` (`text_block.rs:1261`) allocates `value.map(str::to_owned)` *before* checking equality.
5. **Quartz CPU `push_opacity` ignores `bounds` (`src/Quartz/FerroUI.Quartz/drawing.rs:1278-1316`, `native.m:999`) + `draw_rectangle` builds heap `kurbo::BezPath` for every plain rect (`drawing.rs:1020-1048`)**:
   - `drawing.rs:1310` receives `bounds: Option<Rect>` and drops it (even generating 3 compiler warnings: `unused variable: bounds`), calling `CGContextBeginTransparencyLayer(c, NULL)` instead of `CGContextBeginTransparencyLayerWithRect(c, bounds, NULL)` for every translucent `HOT` badge (~40–55 per frame at `gauntlet/16`) — forcing CoreGraphics to allocate oversized transparency offscreen buffers!
   - `drawing.rs:1020` constructs a heap `kurbo::BezPath` and FFI `CGMutablePath` for every rectangle (even unrounded solid tiles, progress bars, and stacked-layer cells!), and `native.m:778,967,1254,1349` allocates/releases a `CGColorSpaceCreateWithName(kCGColorSpaceSRGB)` on every shadow and gradient fill.

---

## 5. Deep-Dive 4: Patchwork + Chat (`patchwork/12` & `patchwork/17`)

On `patchwork/17`, Blood's **combined** `engine_ms` (layout + visual recording + compositor commit + `4× settle()` + Quartz CPU raster) was **`61.87 ms`** `[M]` — **`3.06 ms` faster** than Rust's **render thread alone** (`64.93 ms` `[M]`), and Blood's total CPU time (`65.70 ms`) was **`6.01 ms/frame` lower** than Rust's total CPU time (`6.78 + 64.93 = 71.71 ms`).

### 5.1 Why Blood's Render Time Beat Rust's Render Thread Alone (Bucket B + Quartz CPU Gradient-Text Tax)

Side-by-side audit of `samples/GauntletBenchmark/chat.rs` + `patchwork.rs` vs `samples/CApi/blood/cranpose_bench/patchwork.blood` (confirmed visually in `blood_patchwork_17.png`) identifies **five compounding causes**:

1. **Per-frame animated `LinearGradientBrush` text shimmer → Quartz CPU Bezier outline fallback (`chat.rs:417-425,462-468`, `src/Quartz/FerroUI.Quartz/drawing.rs:1228`)**:
   - Rust shifts `shimmer.set_start_point(...)` / `set_end_point(...)` on `ChatView::status` (`"Writing... (NNNNNN tokens)"`) every frame.
   - In CPU Quartz (`drawing.rs:1132,1228`), any non-solid text brush falls off the fast `q_glyphs` (`CTFontDrawGlyphs`) path to:
     ```rust
     #[cfg(not(feature = "metal"))]
     self.fill(run.outlines(), FillRule::NonZero, brush, run.bounds);
     ```
     This calls `CTFontCreatePathForGlyph` on **every character**, converts every glyph into `kurbo::BezPath` → `CGMutablePath`, clips the `CGContext` to the vector text path, creates a `CGColorSpace` + `CGGradient`, and paints the linear gradient on the CPU every frame. Blood draws solid white text (`q_glyphs`).
2. **SVG `Viewbox` + `Canvas` + 2 stroked curved `Path` spinner (`chat.rs:221-252,412-416`)**:
   Rust rotates a `Viewbox` containing a `Canvas` with 2 curved SVG arc `Path`s every frame; Blood rotates a single rounded `Border`.
3. **Syntax-highlighted `CodeBlock` (`chat.rs:696-766`) & 36-control `TableBlock` (`chat.rs:789-831`)**:
   Rust renders `CodeBlock` with ~45 individually colored `InlineCollection` `Run`s in `DeviceMono` (`DejaVuSansMono.ttf`, triggering secondary font fallback/shaping) and renders `TableBlock` as 6 `Border`s × 4-column `Grid`s × 24 `TextBlock`s; Blood renders both as single plain `TextBlock`s in `Inter`.
4. **Double `VirtualizingStackPanel` (`ScrollPatch` + `ChatView`) + unbounded `FerroList<i32>` + `scroll_changed -> scroll_to_end()` double layout (`chat.rs:58-86,392-409,470-499`, `patchwork.rs:670-800`)**:
   - Rust runs `ScrollViewer` + `ItemsControl` + `VirtualizingStackPanel` in **both** `ScrollPatch` (with `needs_container_override -> (true, None)` — no recycling) and `ChatView` (spawning a background `chat-data` thread over `mpsc::sync_channel`).
   - `ChatView` appends indefinitely to `FerroList<i32>` (`self.blocks.add(...)`), explaining Rust's **`+21.84 MiB` RSS growth** over 240 frames on `patchwork/17`, and its `scroll_changed` handler calls `scroller.scroll_to_end()` whenever text wraps onto a new line, scheduling an extra layout pass.
   - Blood uses a direct `StackPanel` for `ScrollPatch` and 15 pre-created recycled `ChatBlockSlot`s for `ChatView`.
5. **`TileView::bind` clones `String` twice per tile before calling `set_text` (`samples/GauntletBenchmark/wall.rs:133-138`)**:
   ```rust
   let text = WallData::label(index);
   if self.label.text().as_deref() != Some(text.as_str()) { // clones Option<String> from ValueStore!
       self.label.set_text(Some(&text));                    // allocates ANOTHER String via str::to_owned()!
   }
   ```
   On `ScrollPatch` (`patchwork/17`: 53 new tiles/frame) and `CardsPatch` (every 32 frames), Rust allocates and frees redundant `String`s inside `TileView::bind` on every tile.

---

## 6. Prioritized Proposed Optimizations

Ordered by expected performance gain per engineering effort, preserving FerroUI's upstream semantics ([docs/porting/performance/README.md](porting/performance/README.md)).

### Tier 1 — FerroUI Core & `ferroui-quartz` Engine Optimizations

#### OPT-1 `[P0]` — Zero-copy direct `CGBitmapContext` wrapping & `blit_replacing` in `ferroui-quartz` CPU
- **Targets**: `src/Quartz/FerroUI.Quartz/lib.rs:367-416`, `src/Quartz/FerroUI.Quartz/bitmap.rs:456-463`, `src/Quartz/FerroUI.Quartz/native.m:771-825`
- **Problem**: Every Quartz CPU frame allocates/frees ~50.4 MB, copies ~100.8 MB, and scalar-swizzles 8.4M pixels (`RGBA8888 ↔ BGRA8888`), imposing an **~8.4 ms floor** on every `2560 × 1640` frame regardless of dirty area.
- **Proposed change**:
  1. Add `q_surface_wrapping(void *data, size_t w, size_t h, size_t stride, int is_rgba)` using `CGBitmapContextCreate(data, w, h, 8, stride, cached_srgb(), is_rgba ? (kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big) : (kCGImageAlphaPremultipliedFirst | kCGBitmapByteOrder32Little))` so `Target::create_drawing_context` draws directly into `frame.address()` with **0 allocations, 0 copies, and 0 pixel swizzles**.
  2. When `!props.previous_frame_is_retained`, never read back or convert prior pixels from `frame`.
  3. Implement `IDrawingContextLayerImpl::blit_replacing` on `quartz::Bitmap` (using `memcpy` when pixel formats match, or `CGContextSetBlendMode(c, kCGBlendModeCopy)` + `CGContextDrawImage` — or NEON SIMD `vrev32q_u8`/`vtbl` swizzle on `arm64` when converting `BGRA → RGBA`) so `server_composition_target.rs:767` skips `clear(TRANSPARENT)` and alpha blending.
- **Expected impact `[E]`**:
  - `wall/14` & `wall/20` Quartz CPU: **~8.5 ms → ~0.8–1.5 ms** (**~6–10× speedup**), and eliminates cross-thread allocator/cache pressure inflating `wall/20` `ui_ms` (`0.173 ms → ~0.04 ms`).
  - `patchwork/12`: **−20% to −28%**; `patchwork/17`: **−10% to −14%**.
- **Risk**: Low (self-contained inside `#[cfg(not(feature = "metal"))]` in `ferroui-quartz`).

#### OPT-2 `[P0]` — Bounded transparency layers (`CGContextBeginTransparencyLayerWithRect`), `CGContextFillRect` fast path, and cached `CGColorSpaceRef` in `ferroui-quartz` CPU
- **Targets**: `src/Quartz/FerroUI.Quartz/drawing.rs:1018-1048,1278-1319`, `src/Quartz/FerroUI.Quartz/native.m:778,967,999,1254,1349`
- **Problem**: `push_opacity`, `push_layer`, and `try_push_compositing_layer` ignore `bounds` (leaving 3 compiler warnings) and call unbounded `CGContextBeginTransparencyLayer(c, NULL)`; `draw_rectangle` builds a heap `kurbo::BezPath` + `CGMutablePath` for every plain solid rectangle; `native.m` creates/destroys `CGColorSpaceCreateWithName(kCGColorSpaceSRGB)` per shadow/gradient/surface.
- **Proposed change**:
  1. Pass `bounds` to `q_begin_layer_rect(c, opacity, blend, x, y, w, h)` calling `CGContextBeginTransparencyLayerWithRect(c, CGRectMake(x, y, w, h), NULL)` whenever `bounds` is `Some`.
  2. Add a `q_fill_rect` (`CGContextFillRect`) / `q_stroke_rect` (`CGContextStrokeRectWithWidth`) fast path in `draw_rectangle` when `!r.is_rounded()` and `shadows.is_empty()` and brush is solid.
  3. Cache `static CGColorSpaceRef srgb_colorspace(void)` once via `dispatch_once`.
- **Expected impact `[E]`**: Cuts `gauntlet/8` & `gauntlet/16` Quartz CPU raster time by **~20–35%** (40–55 bounded `HOT` badge layers + thousands of solid rects/cells/bars + 200+ gradients/shadows) and speeds up `patchwork` tiles & `DeepPatch` 12-deep nested borders.
- **Risk**: Low (also resolves 3 existing `ferroui-quartz` warnings).

#### OPT-3 `[P1]` — Native Rust Property Store & `TextBlock` Hot-Path Speedups
- **Targets**: `src/FerroUI.Controls/text_block.rs:173-219,1260`, `src/FerroUI.Base/property_store/effective_value.rs:468-491,1047-1059`, `src/FerroUI.Base/property_store/value_store.rs:806-819`
- **Problem**: `TextBlock::font_size()` takes `2.7 ns` (4.5× slower than a `0.6 ns` flat atomic load); `TextBlock::text()` clones a `String` (`17.1 ns`); `TextBlock::set_text` allocates `String` before equality checking (`55.8 ns`); `TextBlock::on_property_changed` string-matches 18+ property names; `EffectiveValue::set_and_raise_core` replaces values and bumps generation even when `!value_changed`.
- **Proposed change**:
  1. **`TextBlock::set_text` zero-alloc no-op check**: compare `self.with_value(Self::text_property(), |cur| cur.as_deref() == value)` before calling `value.map(str::to_owned)`.
  2. **`TextBlock::on_property_changed` ID/pointer dispatch**: replace the 18-literal `&str` match on `change.property().name()` with direct `property.id()` / static pointer or `OnceLock` reaction-kind table dispatch.
  3. **`EffectiveValue::set_and_raise_core` equal-value fast exit**: when `!value_changed && self.state.priority.get() == priority && self.state.base_priority.get() == priority`, return immediately without calling `advance_value_generation()` or `self.value.replace(value)`.
  4. **Copy-scalar `Cell` / inline slot in `ValueStore`**: for `Copy` 8-byte storage types (`f64`, `i32`, `bool`, `EnumValue`), store values in `Cell<T>` inside `EffectiveValue` (removing the 2nd `RefCell::borrow()`), and evaluate an inline small-table `(u32, u64)` fast path on `ValueStore` for hot scalar properties (closing the `2.7 ns` vs `0.6 ns` read gap).
- **Expected impact `[E]`**: **−15% to −30%** on `call_overhead` native Rust `read FontSize` (`2.7 ns → ~1.5 ns`), `write FontSize` (`28.3 ns → ~20–23 ns`), and unchanged `set_text`/`set_foreground` writes; measurable `ui_ms` drop on `gauntlet/16` and `patchwork/17`.
- **Risk**: Low–Medium (preserves exact upstream notification order; `ValueStore` inline scalar cache should be benchmarked against `docs/binary-size.md` and `perf-counters`).

#### OPT-4 `[P1]` — Clip-Mask Gradient Text Rendering in `ferroui-quartz` CPU
- **Targets**: `src/Quartz/FerroUI.Quartz/drawing.rs:1227-1229`, `src/Quartz/FerroUI.Quartz/native.m`
- **Problem**: Non-solid text brushes (such as `ChatView::status` shimmering `LinearGradientBrush`) convert every glyph to `CTFontCreatePathForGlyph` Bezier vector outlines on CPU Quartz.
- **Proposed change**: Use `CGContextSaveGState` → `CGContextSetTextDrawingMode(c, kCGTextClip)` → `CTFontDrawGlyphs` → paint gradient/brush → `CGContextRestoreGState` so CoreText's native glyph rasterizer clips directly without constructing vector paths.
- **Expected impact `[E]`**: Cuts `ChatView::status` gradient rendering cost by **~5–10×** on CPU Quartz (`patchwork/12` & `patchwork/17`).
- **Risk**: Low (standard CoreGraphics pattern; verify against `ferroui-quartz` `parity_tests.rs`).

---

### Tier 2 — C ABI (`ferroui-capi`) Optimizations

#### OPT-5 `[P1]` — Hierarchical Dirty-Word Bitmap & Single-Slot Fast Path in `ferro_signals_apply()`
- **Targets**: `src/FerroUI.CApi/signals.rs:85-100,165-185,575-636`
- **Problem**: `ferro_signals_apply()` linearly scans every word in `shared.dirty` (`0..capacity/64`), causing a **7.3 ns** regression between 256-slot and 1024-slot tables and $O(\text{capacity})$ scaling on large signal tables. It also performs two `STATE.with` borrows and clones `Ref<FerroObject>` into `Vec<Target>` even for 1 dirty scalar slot.
- **Proposed change**:
  1. Track `max_allocated_word: AtomicUsize` (updated lazily in `ferro_signal_new`) so `apply()` only scans `0..=max_allocated_word`, and add an internal `dirty_summary` bitmap (1 `AtomicU64` covers 4,096 slots) set on writes via `ferro_signal_set_*` (or scan bounded by `max_allocated_word` for direct external memory writes).
  2. When a single dirty slot has `binds.len() == 1` and `watches.is_empty()` and no re-entrant handlers are registered, dispatch directly without `Vec<Target>` shuffle (retaining the borrow-released path whenever `watches` or multiple bindings exist).
- **Expected impact `[E]`**: Drops `signal: a store and an apply` at `1024+` slots from **`54.5–55.8 ns` → `~38–44 ns`** and keeps `apply_pending()` $O(1)$ when tables hold thousands of unused slots.

#### OPT-6 `[P1]` — Tracked Follow-Ups in Issue [#2529](https://github.com/wieslawsoltes/FerroUI/issues/2529)
- **`ferro_panel_move_child`**: O(1) child reorder replacing `ReorderPatch`'s $O(N - \text{pos})$ `remove_child`/`add_child` suffix rebuild loop.
- **Batched `ScrollPatch` tile creation**: single zero-copy binary frame commit or pooled tile handles across the C ABI.
- **Quartz-Metal GPU surfaces through `ferroui-capi`**: unlocks Apple Silicon GPU rendering (`wall/20`: **898.2 FPS**, `gauntlet/16`: **28.2 FPS**, `patchwork/17`: **35.3 FPS**) for all C ABI languages.

---

### Tier 3 — Rust Benchmark Hygiene & Apples-to-Apples Parity Fixes

#### OPT-7 `[P1]` — Eliminate Self-Inflicted Rust Overhead in `samples/GauntletBenchmark/` & `frame_gate.rs`
- **Targets**: `samples/GauntletBenchmark/gauntlet.rs:62-71,152,712-716`, `samples/GauntletBenchmark/wall.rs:133-138`, `samples/GauntletBenchmark/tests/frame_gate.rs:731-764`
- **Proposed changes**:
  1. **`Clock::advance()`**: snapshot or iterate followers without 660+ per-frame `RefCell` borrows and `Rc` clones; avoid calling `Swatches::get()` (`Rc::clone`) 400+ times/frame inside `TickerTile::on_frame` and `Bar::render`.
  2. **`TickerTile::on_frame`**: cache `was_up: Cell<bool>` and only call `set_foreground` when the sign flips (eliminates ~390–400 redundant calls/frame).
  3. **`Look::text`**: skip `set_font_weight(FontWeight::Normal)` when `!bold`.
  4. **`TileView::bind`**: replace `self.label.text().as_deref() != Some(...)` (heap `String` clone!) with `self.label.with_value(TextBlock::text_property(), |cur| cur.as_deref() != Some(...))` (or rely on OPT-3's zero-alloc `set_text`).
  5. **`frame_gate.rs:763`**: wake the UI loop on `Dispatcher` job submission / render completion condvar instead of fixed 1 ms `wait_for_progress` timeouts, and support measuring under `--profile dist` (`#2425`) so Rust tests run with `panic = "abort"` and `lto = "fat"` matching shipped binaries.
- **Expected impact `[E]`**: Cuts `gauntlet/16` Rust `ui_ms` by **~1.5–3.0 ms/frame**, removes `wall/20` `ui_ms` polling inflation, and trims `patchwork/17` `ScrollPatch`/`CardsPatch` string churn.

#### OPT-8 `[P2]` — Strict 1:1 Benchmark Parity in `samples/CApi/blood/` and Clearer `call_overhead` Labels
- **Targets**: `samples/CApi/blood/cranpose_bench/{gauntlet.blood,patchwork.blood,ui_helpers.blood,main.blood}`, `samples/CApi/blood/call_overhead/main.blood`, `src/FerroUI.CApi/benches/call_overhead.rs`, `src/FerroUI.CApi/headless.rs:749-756`
- **Proposed changes**:
  1. **`gauntlet.blood`**: size `sets` to fill 100% of the 764 dp viewport (zero empty bottom region at `/8` and `/16`), set `TextTrimming::CharacterEllipsis` in `make_paragraph` & `subtitle`, and place `StackedLayer`s inside `content > area` so width oscillation matches Rust's layout scope.
  2. **`patchwork.blood`**: add parity controls for `TableBlock` (6×4 grid) and `LinearGradientBrush` status shimmer (once exposed via C ABI brush setter) or clearly document intentional C ABI subset differences.
  3. **`src/FerroUI.CApi/headless.rs:749-756` (`settle()`)**: exit early once `dispatcher.run_jobs(None)` executes 0 jobs and `force_render_timer_tick(1)` renders 0 frames instead of always running 4 rounds, and consider exposing layout-vs-render timing split for headless profiling.
  4. **`call_overhead` parity**: match `ferroui.init_signals(1024)` in `samples/CApi/blood/call_overhead/main.blood:66` and clarify `"base"` vs `"rust"` column headers in `src/FerroUI.CApi/benches/call_overhead.rs` for `signal:*` rows so ABI-vs-ABI comparisons are never misread as native-Rust comparisons.

---

## 7. Summary Priority Table

| ID | Issue | Priority | Scope | Target Bottleneck | Expected Impact `[E]` |
| --- | :---: | :---: | --- | --- | --- |
| **OPT-1** | [#2532](https://github.com/wieslawsoltes/FerroUI/issues/2532) | **P0** | `ferroui-quartz` CPU | Zero-copy `CGBitmapContext` wrapping + `blit_replacing` | **6–10×** on `wall/14` & `wall/20` CPU (~8.5 ms → ~0.8–1.5 ms); **−10% to −28%** on `patchwork` |
| **OPT-2** | [#2533](https://github.com/wieslawsoltes/FerroUI/issues/2533) | **P0** | `ferroui-quartz` CPU | Bounded transparency layers (`WithRect`), `CGContextFillRect`, cached `CGColorSpace` | **−20% to −35%** on `gauntlet/8` & `gauntlet/16` CPU raster; fixes 3 warnings |
| **OPT-3** | [#2534](https://github.com/wieslawsoltes/FerroUI/issues/2534) | **P1** | `ferroui-base` / `controls` | Zero-alloc `set_text`, ID-based `TextBlock::on_property_changed`, `EffectiveValue` no-op & scalar `Cell` | **−15% to −30%** on Rust property read/write microbenches & `gauntlet`/`patchwork` UI time |
| **OPT-4** | [#2535](https://github.com/wieslawsoltes/FerroUI/issues/2535) | **P1** | `ferroui-quartz` CPU | `kCGTextClip` gradient text (no `CTFontCreatePathForGlyph` outlines) | **5–10×** faster gradient text (`ChatView::status` in `patchwork`) |
| **OPT-5** | [#2536](https://github.com/wieslawsoltes/FerroUI/issues/2536) | **P1** | `ferroui-capi` | Bounded/hierarchical dirty bitmap in `ferro_signals_apply` | **−15% to −25%** on `signal store + apply` at 1024+ slots; $O(\text{dirty})$ scaling |
| **OPT-6** | [#2529](https://github.com/wieslawsoltes/FerroUI/issues/2529) | **P1** | `ferroui-capi` | `ferro_panel_move_child`, batched `ScrollPatch`, Quartz-Metal GPU C ABI | Unlocks **898 FPS** (`wall/20`), **28 FPS** (`gauntlet/16`), **35 FPS** (`patchwork/17`) via C ABI |
| **OPT-7** | [#2537](https://github.com/wieslawsoltes/FerroUI/issues/2537) | **P1** | `GauntletBenchmark` | `Clock::advance`, `TickerTile::was_up`, `Look::text`, `TileView::bind`, `frame_gate` wakeup & `dist` profile | **−1.5 to −3.0 ms/f** on `gauntlet/16` UI; eliminates `wall/20` 1 ms polling inflation |
| **OPT-8** | [#2538](https://github.com/wieslawsoltes/FerroUI/issues/2538) | **P2** | `cranpose_bench` & `call_overhead` | Viewport fill, `TextTrimming`, `StackedLayer` parenting, `settle()` early-out, 1024-slot & column parity | True 1:1 apples-to-apples Rust vs Blood Cranpose and microbenchmark comparisons |

Tracked in Epic [#2531](https://github.com/wieslawsoltes/FerroUI/issues/2531) (Milestone `0.7.0`).

---

## 8. Measured Before vs After Results (Epic #2531 Implemented)

All post-optimization measurements were collected on the same **Apple M3 Pro (macOS 26.6, `arm64`)** under `--release` (`2560 × 1640`, `60` warm-up + `240` measured frames for Cranpose; median of 9 samples × `100,000` ops for `call_overhead`).

### 8.1 Native Rust (`samples/GauntletBenchmark`, Quartz CPU) — Before vs After (OPT-1, OPT-2, OPT-3, OPT-4, OPT-7)

| Scenario | Before Wall (ms/f) | Before FPS | Before `ui_ms` | After Wall (ms/f) | After FPS | After `ui_ms` | Speedup |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **wall/14** *(14,910 tiles)* | 8.51 | 117.6 | 0.164 | **0.414** | **2,418.1** | **0.025** | **20.5×** |
| **wall/20** *(58,696 tiles)* | 8.55 | 117.0 | 0.173 | **0.432** | **2,315.4** | **0.030** | **19.8×** |
| **gauntlet/8** *(5c, 56t, d24, 3L)* | 107.11 | 9.3 | 2.155 | **46.32** | **21.6** | **1.90** | **2.31×** |
| **gauntlet/16** *(20c, 400t, d80, 6L)* | 474.72 | 2.1 | 11.413 | **98.37** | **10.2** | **9.39** | **4.83×** |
| **patchwork/12** *(9 patches + Chat)* | 29.08 | 34.4 | 2.671 | **16.39** | **61.0** | **2.42** | **1.77×** |
| **patchwork/17** *(9 patches + Chat)* | 64.94 | 15.4 | 6.777 | **43.22** | **23.1** | **6.06** | **1.50×** |

### 8.2 Blood C ABI (`samples/CApi/blood/cranpose_bench`) — Before vs After (Quartz CPU & Opt-In Quartz-Metal GPU)

| Scenario | Before Blood CPU (ms/f / FPS) | After Blood CPU (ms/f / FPS) | After Blood `mutate_ms` | After Blood Metal GPU (ms/f / FPS) | CPU Speedup | Metal vs Before CPU |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| **wall/14** | 8.48 ms (117.9) | **0.593 ms (1,686.5)** | **0.0018 ms** | **1.251 ms (799.2)** | **14.3×** | **6.78×** |
| **wall/20** | 8.71 ms (114.8) | **0.774 ms (1,291.7)** | **0.0028 ms** | **1.389 ms (719.7)** | **11.3×** | **6.27×** |
| **gauntlet/8** *(100% fill, `sets=2`)* | 60.51 ms (16.5) | **41.65 ms (24.0)** | **0.1946 ms** | **16.40 ms (61.0)** | **1.45×** *(2× rows)* | **3.69×** |
| **gauntlet/16** *(100% fill, `sets=3`)* | 381.89 ms (2.6) | **114.75 ms (8.7)** | **1.3753 ms** | **66.58 ms (15.0)** | **3.33×** *(1.5× rows)* | **5.74×** |
| **patchwork/12** *(+6×4 `TableBlock`)* | 29.95 ms (33.4) | **16.48 ms (60.7)** | **0.5844 ms** | **10.68 ms (93.6)** | **1.82×** | **2.80×** |
| **patchwork/17** *(+6×4 `TableBlock`)* | 65.70 ms (15.2) | **38.75 ms (25.8)** | **1.1401 ms** | **23.94 ms (41.8)** | **1.70×** | **2.75×** |

### 8.3 `call_overhead` Microbenchmarks (1024-Slot Parity, Median of 9 Samples)

| Operation | Rust Native (Before → After) | Rust C ABI (Before → After) | Blood C ABI (Before → After) |
| --- | ---: | ---: | ---: |
| **Read `FontSize` (`f64`)** | 2.7 ns → **1.6 ns** *(−41%)* | 7.9 ns → **7.4 ns** | 13.2 ns → **11.1 ns** *(−16%)* |
| **Write `Text` (UTF-8 + length)** | 55.8 ns → **53.0 ns** *(−5%)* | 67.5 ns → **64.1 ns** | 72.8 ns → **71.4 ns** |
| **Signal store + `apply` (1024 slots)** | *base ABI setter: 33.3 ns* | 55.8 ns → **42.7 ns** *(−23.5%)* | 47.2 ns *(256)* → **41.6 ns** *(1024)* |
| **Frame 100 `TextBlock`s (bound signal, 1024 slots)** | *base ABI frame: 3,123.1 ns* | 54.9 ns → **42.7 ns** *(−22.2%)* | 47.6 ns *(256)* → **40.7 ns** *(1024)* |
| **Shared-memory signal load (atomic)** | 1.6 ns *(direct getter)* | **0.7 ns** | **1.0 ns** |

### 8.4 Key Takeaways After Implementation
1. **Zero-copy Quartz CPU broke the 8.4 ms floor**: `wall/14` and `wall/20` jumped **19.8×–20.5×** on Rust (`2,418 / 2,315 FPS`) and **11.3×–14.3×** on Blood (`1,687 / 1,292 FPS`), beating Metal GPU (`720–898 FPS`) on sparse-dirty-rect frames where CPU direct RAM writes avoid GPU command-buffer commit latency.
2. **Bounded transparency layers + fast rects + `kCGTextClip` slashed heavy CPU rasterization**: `gauntlet/16` Rust jumped **4.83×** (`474.7 ms → 98.4 ms`) and now outperforms viewport-filled Blood (`114.8 ms`); `patchwork/12` jumped to **61.0 FPS** (Rust) / **60.7 FPS** (Blood) on CPU.
3. **`ferro_panel_move_child` + batched `FrameEncoder` `ScrollPatch` cut `patchwork/17` Blood mutation 3.36×** (`3.83 ms → 1.14 ms`), and opt-in **`headless-quartz-metal`** (`FERROUI_HEADLESS_NO_READBACK=1`) pushed Blood to **93.6 FPS** on `patchwork/12`, **41.8 FPS** on `patchwork/17`, and **61.0 FPS** on full-viewport `gauntlet/8`.
4. **1024-slot signal parity & bounded dirty-word scan closed the 7.3 ns signal gap**: Rust and Blood both run `store + apply` at **41.6–42.7 ns/op** at 1024 slots, and `call_overhead` now prints a dedicated `base` column for ABI-vs-ABI signal comparisons.
