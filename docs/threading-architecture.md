# Multithreading Architecture and Regression Invariants

This document is the engineering specification of FerroUI's threading architecture across every supported platform and rendering backend, together with the automated regression invariants enforced on every pull request by `scripts/conventions/mt_gate.py` and `scripts/browser/tests/mt_loader_unit.test.mjs`.

## 1. Core Threading Model

FerroUI separates **UI-thread state** from **render-thread composition and GPU execution**:

1. **Single UI thread (`Dispatcher::ui_thread()`):** Controls, styled/direct properties, logical and visual trees, layout, styling, bindings, routed input, and `Rc`/`Ref<T>` object graphs belong to the UI thread. Application code posts cross-thread results back to the UI thread with `Dispatcher::ui_thread().post(...)` or `invoke_async(...)` using `Send` payloads.
2. **Thread-safe batch boundary (`CommittedBatch: Send`):** During a frame tick on the UI thread, dirty visuals record draw lists through `DrawingContext` into immutable, `Send + Sync` render payloads (`Arc`-backed immutable brushes, pens, effects, geometries, glyph runs, bitmaps, and `AnimationInstanceFactory` closures). `src/FerroUI.Compositor/transport/batch.rs` enforces `CommittedBatch: Send` at compile time.
3. **Server compositor on the render thread (`ServerCompositor`):** The server half owns the composed visual tree, computes dirty regions (`PixelRegion`), advances render-thread composition animations and simulations, and submits drawing commands to the selected rendering backend. Server objects remain single-threaded (`Rc`/`RefCell`) inside the render thread; cross-thread leakage is guarded by `ThreadBound<T>`.
4. **Per-thread storage (`ferro_thread_local!`):** Thread-local state across the workspace uses `ferro_thread_local!` (verified on CI by `scripts/android/convert-thread-locals.py --check`) so Android never exhausts Bionic's 128-key `pthread_key_t` limit.

## 2. Three Compositor Threading Modes

`Compositor` (`src/FerroUI.Compositor/compositor.rs`) derives its execution model from two flags: `render_loop.runs_in_background()` and `use_ui_thread_for_synchronous_commits` (`confined = !use_ui_thread_for_synchronous_commits && render_loop.runs_in_background()`). Setting `FERROUI_RENDER_THREAD=0` forces single-threaded UI rendering for diagnostics.

| Mode | Configuration | How Frames & Sync Commits Execute |
| --- | --- | --- |
| **Compositor Lock** | `runs_in_background() == true`, `use_ui_thread_for_synchronous_commits == true` | Regular frames render asynchronously on the background render thread under `CompositorLock`. Synchronous points (first show, live window resize) commit and render on the UI thread under `CompositorLock` for tear-free cooperative live resize. |
| **Strict Confinement** | `runs_in_background() == true`, `use_ui_thread_for_synchronous_commits == false` | Every GPU context creation, draw pass, texture disposal, and swapchain present executes exclusively on the render thread/worker. Synchronous commits request an out-of-turn tick and wait on `BatchCompletion`. |
| **Single-Threaded / Host-Driven** | `runs_in_background() == false` | Rendering runs deterministically on the UI/host thread (used by headless testing, non-threaded browser builds, `should_render_on_ui_thread`, and host-driven C ABI loops). |

## 3. Platform Threading Matrix

Every platform integration registers its render timer and compositor mode explicitly:

| Platform | Platform Crate(s) | Integration Entry | Render Timer (`IRenderTimer`) | `runs_in_background()` | `use_ui_thread_for_synchronous_commits` | Compositor Mode |
| --- | --- | --- | --- | --- | --- | --- |
| **macOS** | `ferroui-native` | `src/FerroUI.Platform.Integration/macos.rs` | `FerroNativeRenderTimer` (`src/FerroUI.Native/ferro_native_render_timer.rs`) | `true` | `true` | Compositor Lock (cooperative Metal live resize) |
| **iOS** | `ferroui-ios` | `src/FerroUI.Platform.Integration/ios.rs` | `DisplayLinkTimer` (`src/iOS/FerroUI.iOS/display_link_timer.rs`) | `true` | `true` | Compositor Lock (`CADisplayLink` background thread) |
| **Windows (Win32)** | `ferroui-win32` | `src/FerroUI.Platform.Integration/win32.rs` | `WinUiCompositorConnection` / `DirectCompositionConnection` / `DxgiConnection` (`src/Windows/FerroUI.Win32/d_composition/direct_composition_connection.rs`) | `true` | `false` | Strict Confinement |
| **Windows (WinUI 3 host)** | `ferroui-winui` | `src/Windows/FerroUI.WinUI/winui_dawn_surface.rs` | Host WinUI 3 `SwapChainPanel` / composition loop | Host-driven | Host-driven | Host-integrated |
| **Linux X11** | `ferroui-x11` | `src/FerroUI.Platform.Integration/x11.rs` | `SleepLoopRenderTimer` or `UiThreadRenderTimer` (`src/FerroUI.X11/x11_platform.rs`) | `true` (default) / `false` | `false` | Strict Confinement (or UI thread if `should_render_on_ui_thread`) |
| **Linux Wayland** | `ferroui-wayland` | `src/FerroUI.Platform.Integration/wayland.rs` | `WaylandWorkerRenderTimer` (`src/FerroUI.Wayland/server/wayland_worker_render_timer.rs`) | `true` | `false` | Strict Confinement (`Compositor::with_render_thread`) |
| **Linux Framebuffer** | `ferroui-linuxframebuffer` | `src/FerroUI.Platform.Integration/linuxframebuffer.rs` | `SleepLoopRenderTimer` or `UiThreadRenderTimer` (`src/Linux/FerroUI.LinuxFramebuffer/linux_framebuffer_platform.rs`) | `true` (default) / `false` | `false` | Strict Confinement (or UI thread if `should_render_on_ui_thread`) |
| **Android** | `ferroui-android` | `src/FerroUI.Platform.Integration/android.rs` | `ChoreographerTimer` (`src/Android/FerroUI.Android/choreographer_timer.rs`) | `true` | `false` | Strict Confinement (`ferro_thread_local!` TLS table) |
| **Browser (plain)** | `ferroui-browser` | `src/FerroUI.Platform.Integration/browser.rs` | `BrowserRenderTimer` (`src/Browser/FerroUI.Browser/rendering/browser_render_timer.rs`) | `false` | `false` | Single-Threaded (main thread `requestAnimationFrame`) |
| **Browser (`--threads` / `--both`)** | `ferroui-browser` | `src/FerroUI.Platform.Integration/browser.rs` | `BrowserRenderTimer` on `RenderWorker` (Emscripten pthread) | `true` | `false` | Strict Confinement (`OffscreenCanvas` on worker, UI on main thread) |
| **Headless / VNC** | `ferroui-headless`, `ferroui-headless-vnc` | `src/FerroUI.Platform.Integration/headless.rs` | `HeadlessRenderTimer` (`src/Headless/FerroUI.Headless/headless_render_timer.rs`) | `false` | `false` | Single-Threaded (deterministic frame stepping) |
| **Host C ABI** | `ferroui-capi`, `ferroui-host-capi` | `src/FerroUI.CApi/host_frames.rs`, `src/FerroUI.Host.CApi/src/lib.rs` | Host-driven render timer / `'FHS1'` command ring | `false` (host-driven) | Platform default | Host-Driven or Platform Render Thread |

## 4. Rendering Backend Multithreading Matrix

Every rendering backend implements `IPlatformRenderInterface` and shares three cross-thread contracts: thread-safe immutable render resources (`Send + Sync`), off-UI-thread async bitmap decoding via `set_backend_bitmap_decoder`, and device-loss recovery.

| Backend | Crate(s) | Async Bitmap Decoder (`set_backend_bitmap_decoder`) | Parallel Band / Worker Features | Browser MT Path |
| --- | --- | --- | --- | --- |
| **Skia** | `ferroui-skia`, `ferroui-skia-core`, `ferroui-skia-ganesh`, `ferroui-skia-graphite`, `ferroui-skia-dawn` | `src/Skia/FerroUI.Skia.Core/platform_render_interface.rs` | Graphite `PipelinedLayer` parallel band rasterization; locked Skia path/image wrappers | WebGL2 / `OffscreenCanvas` on `RenderWorker` (`skia-threads-shim.sh`) |
| **ProGPU** (C++) | `ferroui-progpu` | `src/ProGPU/FerroUI.ProGPU/platform.rs` | `ProGpuPipelinedLayer` (`src/ProGPU/FerroUI.ProGPU/pipelined_layer.rs`); 16 MiB stack native pipeline prewarm worker; `PGPR` & Metal PSO caches | `PGPU` v1 binary JS-WebGPU bridge (`src/Browser/FerroUI.Browser/webapp/modules/ferroui/rendering/progpuWebGpuBridge.ts`) directly on `RenderWorker` (`proxied = 0`); worker-safe `setTimeout` async prewarm; per-thread/per-generation `device_pipeline_store` |
| **ProGPU.Rust** | `ferroui-progpu-rust` | `src/ProGPU/FerroUI.ProGPU.Rust/platform.rs` | `ProGpuPipelinedLayer` (`src/ProGPU/FerroUI.ProGPU.Rust/pipelined_layer.rs`); `PGPR` & Metal PSO caches | Native desktop/mobile pure-Rust WebGPU/WGSL engine |
| **Vello** | `ferroui-vello` | `src/Vello/FerroUI.Vello/platform_render_interface.rs` | `Send + Sync` `VelloWgpuDevice`; non-blocking GPU waits; CPU/Hybrid/GPU compute modes | WebGL2 Hybrid / CPU on `RenderWorker` |
| **Quartz** | `ferroui-quartz` | `src/Quartz/FerroUI.Quartz/lib.rs` | Apple Core Graphics / Metal GPU layers; Core Text shaping; cooperative Metal live resize | macOS / iOS only |
| **Direct2D** | `ferroui-direct2d` | `src/Windows/FerroUI.Direct2D/lib.rs` | Hardware D3D11 + Direct2D + DirectWrite + DirectComposition swapchain | Windows only |

## 5. Browser Multithreading Architecture

In threaded browser builds (`scripts/build-browser.sh <app> --threads` or `--both`), FerroUI keeps the UI thread on the browser main thread (preserving synchronous DOM input handling and `preventDefault` semantics) and moves the server compositor and GPU presentation to a dedicated Emscripten pthread (`RenderWorker`) backed by `OffscreenCanvas`:

1. **Cross-Origin Isolation (COI):** Shared WebAssembly memory (`SharedArrayBuffer`) requires `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp`. On static hosts without custom response headers, `src/Browser/FerroUI.Browser/webapp/modules/ferroui-sw.ts` activated with `?coi=1` injects COOP, COEP, and `Cross-Origin-Resource-Policy: cross-origin`.
2. **Dual-module selection (`scripts/browser/threads/ferroui-loader.js`):** `--both` sites detect shared memory, `Atomics`, `OffscreenCanvas` transfer, and worker `requestAnimationFrame` before choosing `./threads/<app>.js` or `./<app>.js`, ensuring a single page load never downloads both WASM binaries.
3. **Zero-proxy rendering:** Both Skia WebGL2 and ProGPU WebGPU (`PGPU` v1 binary command packets) execute directly inside the `RenderWorker` against the transferred `OffscreenCanvas` (`proxied = 0`), so blocking UI-thread work (such as `Thread.Sleep` demonstrations) does not pause composition animations or GPU presentation.

## 6. Automated Regression Invariants (`MT-1` .. `MT-8`)

The fast CI gate (`scripts/conventions/mt_gate.py`, unit tests `scripts/conventions/test_mt_gate.py`) and fast browser loader unit tests (`scripts/browser/tests/mt_loader_unit.test.mjs`) run on every pull request in the `conventions` job of `.github/workflows/ci.yml`:

| ID | Regression Prevented | Enforced Contract | Verified By |
| --- | --- | --- | --- |
| **MT-1** | COI service-worker downgrade trap & premature reload before `?coi=1` activation; CORP violation on cached brotli `.wasm` | `scripts/browser/threads/ferroui-loader.js` and `scripts/browser/threads/ferroui-threads.js` wait via `waitForServiceWorkerActive` for exact `scriptURL === targetUrl` with `state === "activated"`; `src/Browser/FerroUI.Browser/webapp/modules/ferroui.ts` never downgrades an active `?coi=1` worker or a `--both` site (`meta[name="ferroui-modules"]`); `keep`/`keepBytes` set `cross-origin-resource-policy: cross-origin`; `src/Browser/FerroUI.Browser/webapp/modules/ferroui-sw.ts` injects COOP/COEP/CORP when `coi=1`. | `mt_gate.py`, `mt_loader_unit.test.mjs` |
| **MT-2** | Worker panic or stalled idle prewarm on render worker (which has no UI `Dispatcher`) | `src/ProGPU/FerroUI.ProGPU/targets.rs` (`BrowserWebGpuRenderTarget::schedule_idle_prewarm`) drives prewarm with worker-safe JS `setTimeout`/`clearTimeout` (`schedule_prewarm_token`/`clear_prewarm_token`) and never imports or uses `DispatcherTimer`. | `mt_gate.py` |
| **MT-3** | Chrome DevTools `SharedArrayBuffer` deprecation warning on non-isolated initial load | `hasSharedMemory()` in `scripts/browser/threads/ferroui-loader.js` probes `new WebAssembly.Memory({ initial: 1, maximum: 1, shared: true })` without reading `.buffer`. | `mt_gate.py`, `mt_loader_unit.test.mjs` |
| **MT-4** | Wasted main-thread WebGPU adapter/device acquisition when threaded worker owns WebGPU | `scripts/browser/threads/ferroui-loader.js` defers `startEarlyWebGpu()` until module selection confirms main-thread rendering and discards any early device on threaded paths unless `?RenderThread=false`. | `mt_gate.py`, `mt_loader_unit.test.mjs` |
| **MT-5** | Stale WebGPU device after worker device loss or dead engine created off-worker | `src/ProGPU/FerroUI.ProGPU/targets.rs` propagates `mark_lost()` on JS device loss; `src/ProGPU/FerroUI.ProGPU/bitmap.rs` guards `ProGpuBitmap::create_drawing_context` with `progpu_native_browser_bridge_is_ready() == 0` on `emscripten`. | `mt_gate.py` |
| **MT-6** | Synchronous UI-thread image decoding regression in any rendering backend | Every rendering backend (`FerroUI.Skia.Core`, `FerroUI.ProGPU`, `FerroUI.ProGPU.Rust`, `FerroUI.Vello`, `FerroUI.Quartz`, `FerroUI.Direct2D`) registers `set_backend_bitmap_decoder(...)` in its render interface initialization. | `mt_gate.py`, Rust `decode_async` unit tests |
| **MT-7** | Accidental breakage of `CommittedBatch: Send` or per-platform compositor threading models | `src/FerroUI.Compositor/transport/batch.rs` asserts `CommittedBatch: Send`; `macos.rs`/`ios.rs` keep `use_ui_thread_for_synchronous_commits = true`; `win32.rs`/`x11.rs`/`android.rs`/`linuxframebuffer.rs`/`headless.rs` keep `false`; `browser.rs` and `wayland.rs` use `Compositor::with_render_thread`. | `mt_gate.py`, `render_thread_tests` |
| **MT-8** | Cross-thread/cross-generation `device_pipeline_store` corruption in ProGPU native browser bridge | When `third_party/ProGPU` is checked out, `third_party/ProGPU/src/ProGPU.Native/src/Backend/progpu_native_pipeline_cache.hpp` keeps `PROGPU_NATIVE_BROWSER_BRIDGE` `thread_local` per-generation store isolation and checks `progpu_native_browser_bridge_generation()` before releasing handles on destruction. | `mt_gate.py`, ProGPU `progpu_native_browser_pipeline_store_tests` |

## 7. Related Design Records

- `docs/porting/render-thread.md` — desktop render-thread design and staged rollout.
- `docs/porting/browser-render-worker.md` — browser render worker, `OffscreenCanvas`, and `--both` loader design.
- `docs/porting/progpu-backend.md` — ProGPU desktop and browser WebGPU backend architecture.
- `docs/porting/android-platform.md` — Android `ChoreographerTimer` and `ferro_thread_local!` TLS table.
- `docs/ci.md` — CI job selection and conventions gates.
