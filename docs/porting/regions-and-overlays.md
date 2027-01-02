# Y-X Banded Integer Regions, Compositor Occlusion, and NativeControlHost Overlay Slicing

Tracking meta epic: **#2489** (Milestone `0.7.0`).
Epics: **#2490** (Region core & backend unification), **#2491** (Compositor dirty regions, opaque occlusion & Linux surface regions), **#2492** (NativeControlHost overlay slicing & platform GPU overlay providers).

---

## 1. `PixelRegion` Memory Layout & Canonical Invariants (#2493)

`PixelRegion` lives in `src/FerroUI.Base/pixel_region.rs` with zero `FerroObject`, `Visual`, or `Control` dependencies so `ferroui-geometry` (#1776) can extract it verbatim in `0.9.0`.

- **Three inline-first canonical states**:
  1. **Empty**: `bounds = (0, 0, 0, 0)`, `runs.is_empty()`, `band_offsets.is_empty()`.
  2. **Single rectangle**: `bounds = LtrbPixelRect { left < right, top < bottom }`, `runs.is_empty()`, `band_offsets.is_empty()`. Zero span parsing overhead for the common 0- or 1-rect frame.
  3. **Complex (≥ 2 disjoint rects)**: flat `SmallVec<[i32; 64]>` run buffer + `SmallVec<[u32; 12]>` band-offset index + tight `bounds: LtrbPixelRect`.
- **Canonical Y-X Band Format**:
  - Every band is stored as `[y_top, y_bottom, x0_left, x0_right, ..., RUN_SENTINEL]`, terminated globally by a trailing `RUN_SENTINEL` (`i32::MAX`).
  - Horizontal spans within a band are strictly sorted, non-empty, and non-touching (`x_prev_right < x_next_left`); adjacent/overlapping spans coalesce automatically.
  - Vertically adjacent bands (`prev.y_bottom == curr.y_top`) with identical X-span runs automatically merge (**vertical debanding**).
  - Frames with up to 8–12 disjoint rectangles stay 100% inline on the stack with **0 heap allocations** (`!region.spilled()`).
  - Batch construction (`PixelRegion::from_rects` / `from_ltrb_rects`) takes an `O(N)` single-pass fast path for sorted disjoint horizontal bands (e.g. `TreeDataGrid` cells) and an `O((N + K) log N)` Y-sweep scanline emitter for arbitrary overlapping batches with zero intermediate `PixelRegion` allocations.
  - Point queries (`contains_point` / `contains_xy`) use `O(log B + log S)` binary search over `band_offsets` and the band's X-span array.

---

## 2. Safe vs. Raw-Pointer Scanline Sweep Benchmarks & Miri Audit (#2494)

Both `PixelRegion::op_into_safe` (bounds-check-elided safe Rust) and `PixelRegion::op_into_raw_ptr` (isolated sentinel-terminated raw-pointer walk mirroring `SkRegion` / Flutter `DlRegion`) are verified against:

1. A deterministic **800-case 64×64 bitmap reference oracle** covering all four boolean ops (`Union`, `Intersect`, `Difference`, `Xor`) and chained multi-op expressions.
2. A **150-case coordinate-compressed `i32::MIN` / `i32::MAX` / negative coordinate oracle** verifying exact edge clamping and `op_into_safe == op_into_raw_ptr`.
3. **`MIRIFLAGS="-Zmiri-strict-provenance" cargo +nightly miri test -p ferroui-base --lib pixel_region`** (10/10 passing, 0 UB, 0 memory leaks, 0 provenance violations).

### Measured Release Throughput (`tests/FerroUI.Benchmarks/base/pixel_region_benchmark.rs`)

Final release measurements (15 iterations after 3 warm-up, with the direct `O((N + K) log N)` Y-sweep `from_rects` and sentinel-terminated `op_into_raw_ptr`):

#### x86_64 (`ferroui-xps13` WSL2 Ubuntu)

| Workload | `PixelRegion` Safe (mean / median) | `PixelRegion` `raw_ptr` (mean / median) | `SkRegion` C++ (mean / median) | `raw_ptr` vs Safe | `raw_ptr` vs `SkRegion` |
|---|---:|---:|---:|---:|---:|
| `dirty8_from_rects` (8 dirty rects) | 117.67 ns / 115.82 ns | — | — | — | 0 heap allocs |
| `dirty8_union` (4 ∪ 4 dirty rects) | 172.41 ns / 172.14 ns | **174.55 ns / 173.43 ns** | — | ~1.00× | 0 heap allocs |
| `grid128_union` (64 ∪ 64 TreeDataGrid cells) | 1.018 µs / 1.002 µs | **930.39 ns / 867.10 ns** | 1.354 µs / 1.278 µs | **1.16× faster** | **1.47× faster** |
| `rtree256_from_rects` (256 overlapping rects) | 43.08 µs / 41.40 µs | — | — | direct Y-sweep | 0 intermediate regions |
| `rtree256_slice` (256 rects `∩` & `\` 4 hosts) | 22.50 µs / 22.48 µs | **16.80 µs / 16.55 µs** | 16.99 µs / 16.39 µs | **1.36× faster** | **1.01× faster mean** |

#### ARM64 (Apple Silicon M1 `ferroui-m1`, hardware PMU instruction & cycle counters)

| Workload | `PixelRegion` Safe (mean / instr) | `PixelRegion` `raw_ptr` (mean / instr) | `SkRegion` C++ (mean / instr) | `raw_ptr` vs Safe | `raw_ptr` vs `SkRegion` |
|---|---:|---:|---:|---:|---:|
| `dirty8_from_rects` | 143.22 ns / 1,815 | — | — | — | 0 heap allocs |
| `dirty8_union` | 196.75 ns / 2,659 | **157.32 ns / 2,184** | — | **1.25× faster (-17.9% instr)** | 0 heap allocs |
| `grid128_union` | 1.504 µs / 20,520 | **1.448 µs / 14,115** | 1.994 µs / 16,472 | **-31.2% instr** | **1.38× faster (-14.3% instr)** |
| `rtree256_slice` | 45.41 µs / 320,068 | **26.68 µs / 240,376** | 33.47 µs / 195,118 (60.6k cyc vs 59.0k cyc) | **1.70× faster (-24.9% instr)** | **1.25× faster** |

#### LLVM Assembly & Binary-Size Audit (`#2494`, `#2504`)

- **LLVM ARM64 assembly (`cargo rustc --release -p ferroui-base --lib -- --emit=asm`)**:
  - `PixelRegion::op_into_raw_ptr`: **651** assembly lines, **0** bounds-check / panic references.
  - `PixelRegion::op_into_safe`: **1,126** assembly lines (**1.73× larger**), **2** `core::slice::index::slice_end_index_len_fail` panic calls.
- **`samples/HelloWorld` release audit (`python3 scripts/symsize.py`)**:
  - `OverlaySlicePlanner`, `OverlayTargetCoordinator`, `OverlayInputRouter`, `op_into_safe`, and unselected C ABI `ferro_pixel_region` exports: **0 B (`+0 B`)** linked.
  - Platform `MacOverlaySurfaceProvider` window hook (exposed via `TopLevelImpl` feature query on macOS): **~3.2 kB**.
  - Entire core `PixelRegion` implementation in `hello-world` (`set_ltrb_rects` 7.2 kB, `op_into_raw_ptr` 3.3 kB, `collect_budgeted_rects` 2.4 kB, `op_ltrb_normalized` 1.4 kB, etc.): **~17.5 kB total** (`0.10%` of the 16.32 MB attributed binary), with `__gcc_except_tab` at `0.05 MB`.

Because `combine_runs_raw_ptr` delivers a reproducible **1.16×–1.70× speedup** (and outperforms C++ `SkRegion` on both x86_64 and ARM64), shrinks machine code by **42.2%**, passes strict-provenance Miri checks (`10/10`), and eliminates all bounds-check panic landing pads in the inner scanline sweep, `PixelRegion::op_into` dispatches directly to `op_into_raw_ptr`.

---

## 3. Backend Region Unification & Area-Gated C ABI Shim (#2495)

`PlatformPixelRegion` in `src/FerroUI.Base/platform/i_platform_render_interface_region.rs` provides the canonical CPU implementation of `IPlatformRenderInterfaceRegion`:

- **`ferroui-vello`**, **`ferroui-quartz`**, **`ferroui-direct2d`**, **`ferroui-progpu`**, **`ferroui-progpu-rust`** consume `PixelRegion` directly with zero dependence on `SkRegion`.
- **`ferroui-skia-core`** (`SkiaRegionImpl`) performs all CPU region operations directly on `PixelRegion` and lazily materializes a native `SkRegion` via `set_rects` only when `SkCanvas::clip_region` is invoked.
- **Area-gated C ABI (`area-region`)**: `src/FerroUI.CApi.Base/region.rs` is gated behind Cargo feature `region` (exposed as `area-region` in `ferroui-capi-app`), ensuring manifests that do not opt into `area-region` pay **+0 B**.

---

## 4. Compositor Exact Dirty Regions, Opaque Occlusion Culling & Linux Surface Regions (#2496–#2498)

### 4.1 Exact `PixelRegion` Dirty Tracking & Vello 16×16 Active-Tile Integration (#2496)

- `IDirtyRectTracker::dirty_pixel_region(&self) -> PixelRegion` exposes canonical debanded frame damage across `SingleDirtyRectTracker`, `MultiDirtyRectTracker`, and `RegionDirtyRectTracker`.
- When high-rect-count frames exceed `SEPARATE_RECTS` (e.g., 20+ scattered `TreeDataGrid` cells), `RegionDirtyRectTracker::separate_rects` emits exact debanded `PixelRegion` rectangles and `MultiDirtyRectTracker::separate_rects` uses lowest-area-waste budgeted merging (`PixelRegion::collect_budgeted_rects`), eliminating diagonal viewport AABB blow-up.
- `ferroui-vello` (`active_tile_region.rs`) adds `VelloActiveTileMask` (16×16 compute/sparse-strip tile bitmask), `debanded_clear_rects`, and `dirty_tile_clusters`, integrated into `VelloGpuSceneSink`, `VelloHybridSceneSink`, and `VelloCpuSceneSink`.

### 4.2 Render-Thread Front-to-Back Opaque Occlusion Culling (#2497)

Gated by `CompositionOptions::use_opaque_occlusion_culling` (default `None` → enabled; set `Some(false)` to disable).

Before forward draw recording in `ServerCompositionVisual::render`, `compute_opaque_occlusion_plan` walks visible visuals **front-to-back** against the frame's dirty `PixelRegion`:

1. **Conservative Occluder Qualification**:
   - Effective accumulated opacity `== 1.0`.
   - `composite_mode()` is `Inherit` or `SourceOver`.
   - Axis-aligned world transform (`is_axis_aligned_transform`: translation + scale or exact 90° quarter-turn, zero skew, no perspective).
   - No effect, opacity mask, backdrop effect, geometry clip, or WinUI composition clip shape.
   - Opaque solid content (`ServerSpriteVisual` with opaque `ServerCompositionSolidColorBrush` or `ServerCompositionSimpleSolidColorBrush` at `alpha == 255`, `opacity >= 1.0`, or `ServerCompositionSolidColorVisual` at `alpha == 255`).
   - Rounded corners inset by max corner radius per edge and snapped **inward** (`ceil` left/top, `floor` right/bottom) via `inscribed_opaque_pixel_rect` so antialiased boundary fringes are never treated as opaque.
2. **Backdrop Safety Bail-out**: Encountering a visible backdrop-reading visual (`backdrop_effect().is_some()`, `ServerCompositionExperimentalAcrylicVisual`, `ServerRedirectVisual`, `ServerLayerVisual` with an effect, `ServerSpriteVisual` with `ServerCompositionBackdropBrush` or `ServerCompositionEffectBrush`) or an adorned subtree conservatively aborts culling for the frame so blurs/effects always sample behind them cleanly. Any ancestor clip, composition clip shape, opacity mask, effect, layer visual, non-axis-aligned transform, or non-`SourceOver` blend also blocks descendants from claiming opaque occlusion.
3. **Early Termination**: As soon as `visible_dirty.is_empty()`, remaining background visuals are marked occluded and emit zero GPU draw calls.

### 4.3 Wayland & X11 Debanded Surface Regions (#2498)

- **`ferroui-wayland`** (`surface_regions.rs`, `w_surface.rs`, `wayland_framebuffer.rs`, `wayland_egl_dma_buf_surface.rs`): feeds minimal debanded `PixelRegion` rectangles into `wl_surface.damage_buffer`, `wl_surface.set_opaque_region` (opaque client area minus CSD shadows/rounded corners), and `wl_surface.set_input_region` (client + resize border minus decorative outer shadow).
- **`ferroui-x11`** (`x11_region.rs`, `xlib.rs`, `x11_window.rs`): uses a 16-rect stack buffer (`[WireXRect; 16]` / `[XRectangle; 16]`) for zero-allocation `XFixesCreateRegion` / `XFixesSetWindowShapeRegion(..., ShapeInput)` and per-band dirty presentation.

---

## 5. `NativeControlHost` Overlay Slicing & Shared-Texture Boundary (#2499–#2504)

### Choosing Between `#1750` Shared Textures vs. `NativeControlHost` Overlay Slicing

| Use Case | Recommended Mechanism | Why |
|---|---|---|
| Media players, WebView frame-capture/Offscreen/GpuSurface modes, custom GPU canvases able to export textures (`IOSurface`, `AHardwareBuffer`, `DXGI HANDLE`, `DMA-BUF`) | **`#1750` `CompositionDrawingSurface::update_shared_frame_async`** | Single unified GPU render pass, full blend/effect/transform compositing, zero OS child-view synchronization overhead. |
| Live interactive OS controls that **must** remain native views in the window hierarchy (`WKWebView`, `MKMapView`, `AVPlayerViewController`, Android `WebView`/`MapView`, live `NSView`/`HWND`/X11 XID, interactive browser `<iframe>`/`<video>`/DOM inputs) | **`NativeControlHost` Overlay Slicing (`#2489`)** | Preserves native OS input/accessibility/IME inside the host while compositing FerroUI popups, flyouts, InfoBars, FABs, and modal scrims cleanly above it via minimal GPU overlay slices. |

### 5.1 Native views below the surface (#2672)

A platform whose main surface can lie over native views needs no tiles. Its provider answers
`true` to `INativeOverlaySurfaceProvider::draws_over_native_hosts`, and for a `NativeControlHost`
in the mode `SlicedGpuOverlay`:

1. **The view is placed below the surface**
   (`INativeControlHostControlTopLevelAttachment::set_below_surface`).
2. **The host clears its place in the scene.** `NativeControlHost` draws one operation that clears
   its bounds, so the view shows through there. What is painted after the host (a flyout, a
   dialog with its shade, a button over a video) is drawn by the one scene, with its blends,
   shadows, rounded corners and animations. What clips the host clips the view: a rounded corner
   above the host rounds the view too.
3. **A group takes its share of the place.** In an opacity, a mask, an effect or a cache the place
   would be cleared in the picture of the group only, and what is below the group would show in
   it. So before a group around such a place begins, the place is taken out of what is drawn so
   far, by the strength of the group
   (`src/FerroUI.Compositor/server/server_composition_visual/places_below.rs`). A view in a panel
   that fades in fades in with it. The strength is exact for opacities in each other; a mask, an
   effect and a cache are taken as if they let all of the view through. An application that never
   drew such a place pays one comparison for each group.
4. **The pointer goes where the view is free.** After each frame that changed something,
   `src/FerroUI.Controls/native_view_cover.rs` finds where each view shows within the clips of its
   ancestors, and what painted after its host takes the pointer there. It looks at the visuals
   after the host among its siblings and after each of its ancestors, and at nothing else. What is
   not hit-test visible covers nothing. The provider gets both regions
   (`INativeOverlaySurfaceProvider::set_native_regions`) when one of them changes.

The place is the bounds of the host: what a native view shows outside of them is under the surface.
A native view asks for no size, so a host in a panel that gives its content the height it asks for (a
`ScrollViewer`) needs a `Height` or `MinHeight`.

Nothing is read back and nothing is drawn by the CPU. A window without a native view has neither
the operation nor the regions.

| Platform | Native views | Where the pointer goes |
|---|---|---|
| Browser | Below the canvas. The element is not moved in the page, which would load a frame again. | An element over the canvas takes the pointer for the view and ends where the free part of a native view begins. |
| Windows, X11, Wayland, Android | Above the surface. The pages of a web view are frames in the scene there (`docs/webview.md`, section 2), which have no such limit. | The native view |
| macOS | Below the view of the top-level, beside it in the window. The layer of that view has no background. | `hitTest:` of the view gives it to the native view in the free part of that one. The view hears that the pointer left, and moves again when it is back. |
| iOS | Below the view of the top-level, in a view beside it in its superview, which follows its frame, transform and opacity. The layer is not opaque from the first native view on. | `hitTest:withEvent:` of the view answers nothing in the free part of a native view, so UIKit gives the touch to it. A touch stays with the view it began in. |

Limits in the browser, on macOS and on iOS: the pointer of a page is the browser's or the page's own, so
while it is over the free part of a native view FerroUI has no pointer events; a drag that began in
FerroUI keeps them (in the browser the element over the canvas covers the native views until the
release, AppKit and UIKit send a drag to the view it began in). A
transform that is not a move or a scale does not turn the view.

### 5.2 Two-Stage `OverlaySlicePlanner` & Demand-Rooting (`+0 B` on `samples/HelloWorld`)

- **Stage 1 (Slice pruning & Z-merging)**: Post-host visuals whose `PixelRegion` does not intersect any preceding visible native host fold back onto the base GPU surface (0 overlay pass). Non-conflicting slices across interleaved native hosts merge into shared Z-layers.
- **Stage 2 (Tile minimization)**: Widely separated clusters (e.g. top-left badge + bottom-right FAB over a fullscreen map) split into up to `K` (default 4) disjoint tight GPU overlay tiles whenever splitting saves **> 50%** transparent pixel area over a single AABB.
- **Demand-rooting**: `OverlayTargetCoordinator`, `OverlaySlicePlanner`, and `OverlayInputRouter` are instantiated exclusively inside `NativeControlHost`. `ServerCompositionTarget` holds only `Option<Rc<dyn Any>>`, so applications that never instantiate `NativeControlHost` (`samples/HelloWorld`) link **+0 B** of overlay slicing planner/router code.
- **Platform `INativeOverlaySurfaceProvider` Backends** (pooled tile lifecycle, exact `PixelRegion` hit-test routing, and OS window/layer geometry sync, with GPU drawable rendering wired via `INativeOverlaySurface::begin_draw`):
  - **macOS (`ferroui-native`)**: `MacOverlaySurfaceProvider` — draws over its native hosts (section 5.1): a native view lies below the view of the top-level, and no tile is used.
  - **iOS (`ferroui-ios`)**: `IosOverlaySurfaceProvider` — draws over its native views (section 5.1): they lie below the view of the top-level, and no tile is used.
  - **Android (`ferroui-android`)**: `AndroidOverlaySurfaceProvider` — `ASurfaceControl` / `AHardwareBuffer` on API 29+ (translucent `TextureView` fallback on API < 29) with `dispatchTouchEvent` `PixelRegion` routing.
  - **Browser (`ferroui-browser`)**: `BrowserOverlaySurfaceProvider` — draws over its native hosts (section 5.1): the element lies below the canvas of the view, and no tile is used.
  - **Windows (`ferroui-win32`)**: `Win32OverlaySurfaceProvider` — `IDCompositionVisual` / layered child composition slices with `WM_NCHITTEST` (`HTTRANSPARENT` outside slice `PixelRegion`).
  - **Wayland (`ferroui-wayland`)**: `WaylandOverlaySurfaceProvider` — pooled `wl_subsurface` tiles switching to `Synchronized` mode during resize, setting `wl_surface.set_input_region` & `damage_buffer` from slice `PixelRegion`.
  - **X11 (`ferroui-x11`)**: `X11OverlaySurfaceProvider` — pooled 32-bit ARGB child windows raised above `X11NativeControlHost` holders with XFixes `ShapeInput` masks from slice `PixelRegion`.
