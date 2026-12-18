# Browser platform: how to target the browser from FerroUI

Status: design verified by the feasibility spike of 2026-10-05 (section 13); implementation in progress. Upstream reference: Avalonia `main` at `17350180c3` (2026-10-01), `src/Browser/Avalonia.Browser` (86 tracked files, about 7,000 lines of C# and TypeScript) and `samples/ControlCatalog.Browser`. External facts were checked on 2026-10-04; each is tagged **[V]** (verified against the crate, repository or docs), **[M]** (measured on 2026-10-05 in the feasibility spike, see section 13) or **[U]** (not verified, see section 13).

## 1. Recommendation summary

Build the browser backend as `src/Browser/FerroUI.Browser`, a single-threaded backend that mirrors upstream file for file. Ship it first on **`wasm32-unknown-emscripten` with the existing Skia and HarfBuzz backends** (Skia Ganesh on WebGL2, Skia raster to a 2D canvas as fallback). That is the only target where today's mandatory native dependencies build, it is what upstream does, and it gives pixel parity with desktop without waiting for a second renderer. Add **`wasm32-unknown-unknown` with Vello plus a pure-Rust shaper as a second configuration** once the Vello backend exists on desktop; nothing in the browser crate may depend on Emscripten outside one GL-context module. Port upstream's TypeScript modules nearly 1:1 and bind them through a flat, narrow import/export boundary (`wasm-bindgen` extern blocks, no `web-sys` types outside `interop/`). Run everything on the browser main thread: the dispatcher is driven by posted tasks, rendering by `requestAnimationFrame`, and the application start-up function returns instead of running a loop. Do not support WASM threads. Use the single-view lifetime with one top-level per host `<div>` and overlay popups. Ship an embedded default font; fonts are otherwise registered at run time from bytes. Storage, native control host, service worker and accessibility come after the MVP. The core must, starting now, avoid blocking loops, blocking waits, `std::fs`, `std::thread` and `std::time::Instant` on shared paths, and must expose asynchronous platform services as completion callbacks.

## 2. What upstream does (facts that drive the design)

| Area | Upstream behaviour |
|---|---|
| Runtime | .NET on Emscripten. Skia and HarfBuzz come as prebuilt Emscripten static libraries (`SkiaSharp.NativeAssets.WebAssembly`, `HarfBuzzSharp.NativeAssets.WebAssembly`) linked into the app by the .NET WASM native build (`WasmBuildNative=true`). |
| Boundary | 106 `[JSImport]` and 22 `[JSExport]` declarations. JS objects are opaque `JSObject` handles. JS reaches managed code through `getAssemblyExports("Avalonia.Browser.dll")`. |
| JS bundles | esbuild (run through bun) produces three ES modules: `avalonia.js` (main), `storage.js` (lazy, pulls in the `native-file-system-adapter` polyfill), `avalonia-sw.js` (service worker). |
| Bootstrap | `StartBrowserAppAsync("out")`: import the JS module, register the platform, `SetupWithLifetime(BrowserSingleViewLifetime)`, create an `AvaloniaView` on the `<div>`. In single-threaded mode **nothing calls a run loop**; `Main` returns. |
| Windowing | `IWindowingPlatform.CreateWindow` throws. Only `ITopLevelImpl` exists, wrapped in an `EmbeddableControlRoot`. `CreatePopup()` returns `null`, so every popup is an overlay popup inside the same top-level. Several views on one page are supported (one per host element, looked up by integer top-level id). |
| DOM per view | Host `<div>` (`tabIndex=0`, `touch-action:none`, context menu suppressed) containing a canvas (created lazily), a native-control host `<div>`, and a hidden `<input type=text>` for IME. |
| Rendering | Mode list `WebGL2, WebGL1, Software2D` with fallback. WebGL: the JS side creates the context and registers it with Emscripten's `GL` object; Skia then builds its native GL interface. Software: Skia raster into a retained RGBA8888 buffer, blitted with `putImageData` from a view over WASM memory. Canvas pixel size is set at draw time, not in the resize callback. |
| Size/DPI | One shared `ResizeObserver`, using `devicePixelContentBoxSize` when available, reporting device pixels plus `devicePixelRatio`. |
| Dispatcher | `BrowserSingleThreadedDispatcherImpl`: `Signal` posts a task (`scheduler.postTask` "user-blocking", else `MessageChannel`, else `setTimeout(0)`), background processing posts at "user-visible", timers use one `setTimeout`. No pending-input query, no nested loop. |
| Render timer | A perpetual `requestAnimationFrame` loop. One shared render loop and one compositor per surface, running on the UI thread. |
| Threads | Optional (`WasmEnableThreads`): UI thread on a worker with the managed blocking dispatcher, a separate render worker with `OffscreenCanvas`, raw input grouped and queued across threads. |
| Input | Pointer events on the host element, `wheel`, key events, composition events on the hidden input, drag events, `navigator.virtualKeyboard` geometry. |
| Services | Clipboard (async Clipboard API with a paste-event fallback), storage provider (File System Access API or polyfill, bookmarks in IndexedDB), launcher (`window.open`), screens (`window.screen`, `getScreenDetails`), insets (CSS `env(safe-area-inset-*)`, fullscreen), platform settings (`prefers-color-scheme`, `prefers-contrast`, `forced-colors` with the CSS system colours of the page while it is active (#560), `navigator.language`), activation (`visibilitychange`), back navigation (`history.pushState`/`popstate`), CSS cursors, DOM native control host. |
| Not present | No `Avalonia.Browser.Blazor` project in this checkout. No accessibility bridge. No window icon (stub loader). |

## 3. Target triple (question 1)

**Decision: `wasm32-unknown-emscripten` first; `wasm32-unknown-unknown` as a second configuration tied to the Vello backend.**

| Dependency | `wasm32-unknown-emscripten` | `wasm32-unknown-unknown` |
|---|---|---|
| `skia-safe` 0.153.x | Supported; needs emsdk 5.0 or newer, `EMSDK` set, `EMCC_CFLAGS="-s ERROR_ON_UNDEFINED_SYMBOLS=0"`, `MAX_WEBGL_VERSION=2` for WebGL. Listed among targets with prebuilt binaries. **[V]** (rust-skia README). The `gl` feature resolves to the prebuilt binary `wasm32-unknown-emscripten-ganesh-gl-jpegd-jpege-pdf` (`libskia.a` 13.4 MB): Ganesh with the WebGL interface, raster, FreeType with the empty custom font manager, PNG/JPEG/GIF/BMP/ICO decoders, PNG and JPEG encoders, path ops, image filters, SVG; no WebP, no text layout module, no ICU. That covers everything `FerroUI.Skia` uses. It must be linked with `em++`. **[M]** | Explicitly unsupported by rust-skia ("fundamentally incompatible with linking C code"). **[V]** |
| Skia GPU in the browser | Ganesh over WebGL (the `gl` feature). **[V]** that the README documents WebGL; drawing through a WebGL2 context registered with Emscripten's `GL` object works **[M]** (Chrome). Graphite on this target: no prebuilt binary carries it, and the build falls back to compiling Skia from source, which fails at dependency sync **[M]**; unavailable. | n/a |
| `harfbuzz-sys` 0.8 `bundled` | Build script compiles `harfbuzz/src/harfbuzz.cc` with the `cc` crate, with no WASM-specific handling. **[V]** (build.rs). Builds under `em++` and runs (HarfBuzz 8.4.0). **[M]** | No C++ toolchain or libc for this target through `cc`; would need wasi-sdk plus manual sysroot work. Treat as unsupported. **[U]** (not attempted) |
| `wasm-bindgen` / `web-sys` | Supported since 0.2.115 (March 2026) with Emscripten 6.0.10 or newer; binary crate required; documented as "still being smoothed out". **[V]** (wasm-bindgen guide). Works with crate and command-line tool 0.2.129 on Emscripten 6.0.10: `-sWASM_BINDGEN` makes `emcc` run the `wasm-bindgen` executable from `PATH`, whose version must equal the crate's. Module-file imports, strings, byte slices, opaque `JsValue` handles and exports were exercised. `-Cpanic=abort`, which the guide asks for, does **not** build with stable Rust 1.90 on this target (`the crate core requires panic strategy unwind`); the default `unwind` works, including `catch_unwind`. `-sINVOKE_RUN=0` is needed, otherwise `main` runs twice. **[M]** | First-class. **[V]** |
| `wgpu` | Not working today: issue #10274 (open) and PR #10515 (open, 2026-10-02) that routes Emscripten through the web-sys backend. **[V]** In `wgpu` 30.0.1 the WebGPU and the WebGL backend are compiled out on this target and what is left is GLES through Emscripten's EGL, which belongs to the canvas of the module and to the main thread **[V]** (`vello-backend.md`, 11.1) | First-class WebGPU and WebGL2 backends. **[V]** (general knowledge of the crate; versions not re-checked) |
| `vello` (classic) | Blocked on `wgpu` above. | Works on WebGPU only (compute shaders). **[V]** |
| `vello_gpu` (was `vello_hybrid`) / `vello_cpu` | Both compile, link and run: `vello_cpu` as it is, `vello_gpu` with its `webgl` feature (its own WebGL2 renderer over `web-sys`) and without `wgpu`. The Vello backend is in the Emscripten module beside Skia, behind a feature, chosen with `BrowserPlatformOptions::renderer` **[M]** (2026-10-09, `vello-backend.md`, section 12) | `vello_gpu` has a native WebGL2 backend and a wgpu backend without compute shaders; `vello_cpu` is described as the most mature. **[V]** (Vello README). MSRV 1.89. **[V]** |
| `harfrust` 0.14, `skrifa` | Pure Rust, expected to build. **[U]** | Pure Rust. `harfrust` tracks HarfBuzz 14.5.1; `rustybuzz` was archived 2026-07-26 and is flagged by RUSTSEC-2026-0206, so it is not an option. **[V]** |
| `tiny-skia` | Builds, but adds nothing over Skia raster here. | Possible software fallback, but `vello_cpu` covers the same need with one renderer family. Not recommended. |

Reasons for the order:

1. FerroUI's renderer and shaper today are Skia and HarfBuzz. Only Emscripten builds them. Choosing `wasm32-unknown-unknown` first would make the browser port wait for a renderer that does not exist yet, and would give up render-test parity with desktop.
2. `wasm32-unknown-unknown` has the better toolchain (trunk, mature `wasm-bindgen`, `wgpu`). It becomes worthwhile exactly when the Vello backend and a pure-Rust shaper land, and those are useful on desktop too.
3. Both targets can share one browser crate because `wasm-bindgen` now covers both. This was the one new and still-experimental piece of the plan; the spike confirmed it **[M]**, so the fallback of section 5 is not needed.

Toolchain consequences: Emscripten 6.0.10 or newer is the floor (set by `wasm-bindgen`, above rust-skia's 5.0 floor). rust-skia's prebuilt binaries link cleanly under emsdk 6.0.10 **[M]**, so Skia is never built from source: CI downloads a 15 MB archive. The panic strategy stays `unwind` (the only one that builds with the pinned toolchain), so the `catch_unwind` uses of the core keep working in the browser.

Pinned toolchain **[M]**: Emscripten 6.0.10, Rust 1.99.0 with the `wasm32-unknown-emscripten` target (1.90.0 until 2026-10-06, see below), `skia-safe` 0.153.3, `harfbuzz-sys` 0.8.0, `wasm-bindgen` crate and command-line tool 0.2.129. The pins live in `scripts/browser/setup.sh` (Emscripten, Rust) and `Cargo.toml` (`wasm-bindgen`, whose command-line tool `setup.sh` installs at the version of the crate); CI reads them from there (`.github/actions/browser-toolchain`). The desktop builds use the stable toolchain of rustup and do not read them.

### Exception handling (2026-10-06)

The browser build unwinds with **WebAssembly exception handling**, not with JavaScript exceptions. Since #567 the `browser` profile aborts on panic, as `release` and `dist` do: a panic runs the panic hook and the module traps; Rust unwinding applies to `--debug` builds. Skia's decoders keep failing cleanly through `longjmp` on WebAssembly exceptions (`emscripten_sjlj.cpp`), which the damaged-image check of `themed_view.test.mjs` covers in both. With Rust 1.90.0 every call that may unwind went through an `invoke_*` function in JavaScript and back into the module through the function table (sections 18 to 20); that is gone.

What the toolchain does **[V]**:

- Rust 1.93.0 (2026-01-22) changed the unwinding ABI of `wasm32-unknown-emscripten` from JavaScript exceptions to WebAssembly exceptions: the standard library is built for it and rustc links with `-fwasm-exceptions`. Release notes of 1.93.0, compatibility notes: "On Emscripten, the unwinding ABI used when compiling with `panic=unwind` was changed from the JS exception handling ABI to the wasm exception handling ABI. If linking C/C++ object files with Rust objects, `-fwasm-exceptions` must be passed to the linker now." Pull request rust-lang/rust#147224 ("Emscripten: Turn wasm-eh on by default", merged 2025-12-05, milestone 1.93.0), after the accepted major change proposal rust-lang/compiler-team#920 ("Turn emscripten-wasm-eh unwinding ABI on by default").
- Rust 1.98.0 (2026-08-20) removed the way back: "On Emscripten the WASM exception handling ABI is now unconditionally used. The `-Zemscripten-wasm-eh=false` flag to switch back to JS exceptions has been removed." (release notes, rust-lang/rust#156928).
- The pin is the latest stable release, 1.99.0 (2026-10-01). `src/Skia/FerroUI.Skia/build.rs` refuses a release before 1.93 for the browser target with a message that names `setup.sh`.

What the module is now **[M]** (ControlCatalog site, `main` of 2026-10-06, Linux, `browser` profile; imports read from the module and the import map of its script, instructions counted in the `wasm-dis` text of the module):

| | Rust 1.90.0 | Rust 1.99.0 |
|---|---:|---:|
| `invoke_*` imports | 219 | 0 |
| calls of `invoke_*` | 330,140 | 0 |
| calls of `__cxa_find_matching_catch_*` / `__resumeException` | 111,019 / 23,661 | 0 / 0 |
| exception instructions | none | `try` 340,513, `catch_all` 199,251, `delegate` 141,197, `rethrow` 118,793, `catch` 65, `throw` 3 |

**Variant: legacy exception handling.** Emscripten 6.0.10 emits the legacy instructions (`try`, `catch`, `catch_all`, `delegate`, `rethrow`) by default (`WASM_LEGACY_EXCEPTIONS = true` in `src/settings.js`), and the module has only those: no `try_table`, `throw_ref` or `exnref`. That is the variant with the widest support, so the default is kept. First versions with support **[V]** (MDN browser-compat-data 8.1.4, `webassembly.exception-handling` and `webassembly.exceptionsFinal`; the same numbers are in Emscripten 6.0.10's `tools/feature_matrix.py` and in the feature table of webassembly.org):

| Variant | Chrome / Edge | Chrome Android, Android WebView | Firefox (desktop and Android) | Safari (macOS) | Safari on iOS and iPadOS |
|---|---|---|---|---|---|
| Legacy (`try`/`catch`/`delegate`/`rethrow`), **used** | 95 | 95 | 100 | 15.2 | 15.2 |
| exnref (`try_table`/`throw_ref`), standardised | 137 | 137 | 131 | 18.4 | 18.4 |

All browsers on iOS and iPadOS use WebKit, so the Safari line applies to them. Emscripten 6.0.10 targets Chrome 85, Firefox 79 and Safari 15.0 by default (`MIN_*_VERSION` of `src/settings.js`) and raises these to the versions of the legacy variant when the module uses it (`tools/feature_matrix.py`): the floor of the browser build is now Chrome 95, Firefox 100 and Safari 15.2, on iOS too. Switching to exnref (`-sWASM_LEGACY_EXCEPTIONS=0`) would raise it to Chrome 137, Firefox 131 and Safari 18.4 for no gain the measurements of this document could show; the legacy instructions remain implemented by all three engines.

**Skia's prebuilt archive.** rust-skia's binaries for the target (`libskia.a` of skia-bindings 0.153.3) were compiled with Emscripten's script-based setjmp and longjmp: libjpeg-turbo, libpng and FreeType (`SkJpegCodec`, `SkJpegUtility`, `SkJPEGWriteUtility`, `SkJpegEncoderImpl`, `SkPngCodec`, `SkPngEncoderImpl`, `png`, `pngerror`, FreeType's `ftbase` and `sfnt`) import 15 `invoke_*` signatures, `emscripten_longjmp` and `__THREW__` (`llvm-nm -u libskia.a`) **[M]**. Emscripten has no setting that links such objects into a module with WebAssembly exceptions: `emcc` refuses `-sSUPPORT_LONGJMP=emscripten` with `-fwasm-exceptions`, and with `-sSUPPORT_LONGJMP=wasm` it builds its compiler runtime without `emscripten_longjmp` and generates no `invoke_*` functions (`emcc.py`, `tools/emscripten.py` of 6.0.10) **[V]**. Its documentation asks for C code to be compiled with `-sSUPPORT_LONGJMP=wasm` when it is linked with code that uses WebAssembly exceptions, which means a new build of Skia; rust-skia's build of the binaries (`build_support/platform/emscripten.rs`, also on its `master` of 2026-09-30) sets no exception or longjmp option, and Skia is never built from source here. `ferroui-skia` therefore compiles `emscripten/emscripten_sjlj.cpp` for the target: the two parts of the script protocol, inside the module, with the behaviour of Emscripten's own (`emscripten_longjmp` records the target with `setThrew` and throws; the innermost `invoke_*` catches the jump, records it as the script version does and returns to its caller, which reads `__THREW__`). Only the jump is caught; Rust panics and C++ exceptions pass through. It is the bridge until rust-skia publishes binaries compiled with `-sSUPPORT_LONGJMP=wasm`, which the binaries need now that Rust supports no other exception model on the target; then the file and the `cc` build dependency go. A signature that a new Skia version adds fails the link instead of running wrong. `themed_view.test.mjs` decodes damaged PNG and JPEG data, whose decoders give up with `longjmp`, and checks that the decode fails cleanly and the next one works ("a damaged PNG or JPEG fails to decode, and the decoders keep working").

What stays the same: the panic strategy is `unwind`, and `catch_unwind` in the dispatcher, the render loop and the callbacks catches panics as before (`themed_view.test.mjs`, "panics on the dispatcher are caught and passed on as on the desktop"). HarfBuzz and the other C and C++ code compiled for the module need no flag: they neither throw nor use setjmp, and the module imports no `invoke_*` function, which shows that no object of the link was left with the script model.

## 4. Renderer (question 2)

**Decision: both, behind the existing platform render contract; Skia on Emscripten is the first and reference renderer, Vello is second and arrives with the `wasm32-unknown-unknown` configuration.**

| Criterion | Skia on Emscripten (Ganesh/WebGL2, raster fallback) | Vello on WebGPU, `vello_gpu` on WebGL2, `vello_cpu` fallback |
|---|---|---|
| Availability to FerroUI | Backend exists (`FerroUI.Skia`) | Backend planned, not written |
| Coverage of the drawing-context contract | Complete: path ops, stroking and widening, hit testing, image filters, blur and box shadow, blend modes, opacity masks, layers, bitmap decode/encode, render-target bitmaps | Fills, strokes, gradients, images, clips, blends are covered. Path boolean ops, geometry widening and containment tests, blur and filter effects, bitmap codecs and readback need extra crates or own code (`kurbo`, `image`). Per-feature status **[U]** |
| Text quality | Same rasteriser as desktop, hinting and LCD/greyscale options | Outline rendering, no hinting by default; small UI text is visibly softer. **[U]** for the current release |
| Binary size | Large. Skia (Ganesh and raster) with HarfBuzz and one embedded font links to 4.6 MB of WASM, 1.9 MB with gzip, before any framework code **[M]** | Smaller, pure Rust, benefits from LTO and `wasm-opt`. **[U]**, measure |
| Start-up | Synchronous context creation | WebGPU adapter and device requests are asynchronous; start-up needs a continuation |
| Reach | WebGL2 is available everywhere; raster fallback always works | WebGPU: Chrome/Edge desktop, Safari 26, Firefox 141+ on Windows and 145+ on Apple Silicon; Firefox on Linux and Android not shipped, Chrome on Linux limited. **[U]** (secondary sources). So the WebGL2 path is not optional |
| API stability | Stable | Churning: `vello_hybrid` was renamed `vello_gpu` in August 2026 **[U]** (secondary source); README says it is "intended to become the primary renderer" |

Constraints this puts on `FerroUI.Skia`:

- The browser needs **Ganesh on GL**. Desktop enables only `graphite` and `metal`. The GPU abstraction in `FerroUI.Skia` (upstream `ISkiaGpu`, `GlSkiaGpu`, `IGlPlatformSurface`) stays generic over Ganesh and Graphite, and the Skia features are selected per target in the manifest of `FerroUI.Skia`. No published Skia binary carries Graphite and Ganesh together (checked for macOS: the `graphite`+`metal`+`gl` combination does not exist **[M]**), so the Ganesh files of `FerroUI.Skia` compile only where the build has Ganesh (the browser); the OpenGL contracts (`FerroUI.OpenGL`) are free of such conditions and are tested on desktop.
- A framebuffer surface path (upstream `IFramebufferPlatformSurface`, `RetainedFramebuffer`) is required for the raster fallback.
- A "graphics not ready yet" state is required (upstream `IPlatformGraphicsReadyStateFeature`): the compositor may exist before the render target does.

Browser rendering modes mirror upstream: `BrowserRenderingMode { Software2D = 1, WebGL1, WebGL2 }`, default order WebGL2, WebGL1, Software2D, with `failIfMajorPerformanceCaveat: true` so that software GL falls through to the raster path. Add `WebGpu` only with the Vello configuration.

**Update (2026-10-09): the Vello backend did not wait for `wasm32-unknown-unknown`.** Its CPU mode and its hybrid mode run in the Emscripten module (`vello-backend.md`, section 12): a module built with the feature `vello` of the browser crate carries both backends, `BrowserPlatformOptions::renderer` (`?Renderer=Vello`) chooses, and the modes above keep their meaning (WebGL2: Ganesh or the hybrid mode; Software2D: Skia raster or the CPU mode; WebGL1: Skia only). What still needs the second target is the GPU mode (classic `vello` on WebGPU) and a module without Skia and HarfBuzz.

## 5. JS interop shape (question 3)

**Decision: a mix that leans on upstream. Port the TypeScript modules nearly 1:1 and keep the boundary flat and narrow; bind it with `wasm-bindgen`; do not spread `web-sys` through the Rust code.**

Why not `web-sys` everywhere: the upstream TypeScript is about 2,000 lines of debugged browser quirks (caret mirror for IME positioning, clipboard fallbacks, resize rounding, file-picker polyfill, service-worker streaming). Rewriting it in `web-sys` is slower to write, harder to diff against upstream, and larger in generated glue. Why not hand-written `extern "C"` plus an Emscripten JS library: it works only on Emscripten and needs manual string and handle marshalling.

Rules:

1. One Rust file per upstream `Interop/*.cs` under `interop/`, containing only `#[wasm_bindgen(module = ...)] extern` blocks (imports) and `#[wasm_bindgen]` free functions (exports). JS objects are held as opaque `JsValue` (replaces `JSObject`).
2. Boundary types are limited to numbers, booleans, strings, byte slices, number arrays, opaque handles, and for asynchronous calls a request id plus a completion export. No Rust closures passed to JS except through that completion mechanism.
3. No `web-sys` or `js-sys` type appears outside `interop/` and the two render-target files. This is what makes the fallback mechanical.
4. JS-to-Rust calls are synchronous and return their result directly. Upstream returns `Task<bool>` from key handlers and calls `preventDefault` in a `.then`; do not copy that (see section 14).

**Fallback** (not needed: `wasm-bindgen` on Emscripten works, section 13), had `wasm-bindgen` on Emscripten proved unusable: keep the TypeScript unchanged, replace `interop/*.rs` bindings with `extern "C"` imports resolved by an Emscripten `--js-library` and an integer handle table on the JS side. Rule 2 keeps this a contained change.

| Upstream JS module | Purpose | FerroUI counterpart |
|---|---|---|
| `avalonia.ts` | Main entry, re-exports, service-worker registration, module URL helpers | `webapp/modules/ferroui.ts` (URL helpers only if assets are fingerprinted) |
| `avalonia/jsExports.ts` | Resolves managed exports | `ferroui/ferroExports.ts`: imports the `wasm-bindgen` exports; much smaller |
| `avalonia/dom.ts` | Host creation, canvas creation, global DOM events, safe area, dark mode, language, fullscreen | `ferroui/dom.ts`, 1:1 |
| `avalonia/input.ts` | All input subscriptions, clipboard, cursor, IME element helpers, pointer capture | `ferroui/input.ts`, 1:1 with the fixes in section 14 |
| `avalonia/caretHelper.ts` | Caret pixel position inside the hidden input | `ferroui/caretHelper.ts`, 1:1 |
| `avalonia/singleThreadedDispatcher.ts` | `signal`, background request, one-shot timer | `ferroui/singleThreadedDispatcher.ts`, 1:1 |
| `avalonia/timer.ts` | `requestAnimationFrame` loop | `ferroui/timer.ts`, pass the timestamp |
| `avalonia/rendering/canvasSurface.ts`, `resizeHandler.ts`, `webRenderTarget.ts`, `webRenderTargetRegistry.ts`, `renderingMode.ts` | Canvas surface, size observation, target registry | Same names under `ferroui/rendering/`, without the worker branch |
| `avalonia/rendering/webGlRenderTarget.ts` | Creates the WebGL context, registers it with Emscripten `GL` | Same; this is the only Emscripten-specific JS file |
| `avalonia/rendering/softwareRenderTarget.ts` | `putImageData` from WASM memory | Same; memory view comes from the WASM module instead of the .NET runtime |
| `avalonia/screens.ts` | Screens and window-management permission | `ferroui/screens.ts`, 1:1 |
| `avalonia/nativeControlHost.ts` | DOM element attachments | `ferroui/nativeControlHost.ts`, 1:1 |
| `avalonia/navigationHelper.ts` | Back handler, `window.open` | `ferroui/navigationHelper.ts`, 1:1 |
| `avalonia/caniuse.ts` | Mobile/TV detection, native file picker detection | `ferroui/caniuse.ts`, 1:1 |
| `avalonia/generalHelpers.ts` | Reflective property and method access on JS objects | Drop; `js-sys::Reflect` inside `interop/` covers the few uses |
| `avalonia/stream.ts` | Writable stream and blob helpers over runtime memory | `ferroui/stream.ts`, rewritten for a plain WASM memory view |
| `storage.ts`, `storage/storageProvider.ts`, `storage/storageItem.ts`, `storage/indexedDb.ts` | File pickers, storage items, bookmarks | `webapp/modules/storage.ts` and `storage/*`, 1:1, lazily imported |
| `avalonia-sw.ts` | Service worker for the save-picker polyfill | `ferroui-sw.ts`, 1:1 |
| `types/dotnet.d.ts` | .NET runtime typings | Drop |

## 6. Event loop and threading (question 4)

**Decision: single-threaded, browser-driven. No WASM threads.**

| Contract | Browser mapping | Notes |
|---|---|---|
| `IDispatcherImpl.Signal` | Post one task: `scheduler.postTask(cb, {priority: "user-blocking"})` (measured against "user-visible": section 6, "The priority of the dispatcher's signal"), else `MessageChannel`, else `setTimeout(0)`; coalesced with a flag | Not a microtask: the browser must be able to paint and deliver input between jobs |
| `IDispatcherImplWithExplicitBackgroundProcessing` | Same mechanism at "user-visible" | Upstream deliberately does not use `isInputPending`; it starved low-priority jobs |
| `IDispatcherImpl.UpdateTimer` | One `setTimeout`, cleared and re-armed | All dispatcher timers multiplex onto it |
| `IDispatcherImpl.Now` | `performance.now()` | Never `std::time::Instant` on shared paths |
| `IRenderTimer` | `requestAnimationFrame` loop, `RunsInBackground = false`, tick carries the frame timestamp | Compositor commit and render run on the UI thread in the tick |
| Run loop | None. `IControlledDispatcherImpl.RunLoop` is not implemented | Nested frames, modal `ShowDialog`-style waits and any synchronous wait are impossible |
| Asynchronous platform calls (clipboard, pickers, font fetch, screen details, WebGPU device) | Promise on the JS side; completion delivered through an export, then posted through the dispatcher | `wasm-bindgen-futures::spawn_local` may be used inside the browser crate only |

What the core must provide:

- `AppBuilder::setup_with_lifetime(lifetime)` that returns, separate from any `start_with_..._lifetime` that blocks. The browser entry point is `start_browser_app(builder, "host-div-id", options)`; it sets up, creates the view, and returns to the browser.
- Application, lifetime and top-levels must be owned by thread-local or leaked state, never by `main`'s stack frame.
- A compositor mode in which the render side runs on the UI thread, driven by the render timer. If desktop adopts a render thread, this mode must remain.
- Platform services that are asynchronous upstream (`Task`-returning) must be completion-based in FerroUI: a callback, or a small promise type resolved through the dispatcher. No `block_on`, on any platform, in shared code.

Threads: upstream's multithreaded mode moves the UI to a worker with a blocking dispatcher loop and renders on another worker through `OffscreenCanvas`. It requires `SharedArrayBuffer`, hence cross-origin isolation (`Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp` or `credentialless`), which static hosts often cannot set and which breaks third-party iframes and uncredentialed cross-origin resources. On the Rust side it needs a rebuilt standard library with atomics. FerroUI's `Rc`-based, UI-thread-affine object model gains nothing from it. Do not port `RenderWorker`, the worker branch of `WebRenderTargetRegistry`, or the event-grouper queue.

### The priority of the dispatcher's signal (2026-12-11, #2216)

The signal wakes the dispatcher for its foreground jobs, those above `Input`: the UI-thread render pass of the media context (`Render`), data binding, `Loaded` and the continuations of spawned futures and `invoke_async` (`Default`, `Normal`). Jobs at `Input` and below go through the background request at "user-visible", and pointer and key events do not go through the dispatcher at all: the page calls the input exports from its DOM handlers. A signal task runs every foreground job that is queued, so a long burst is one long task whatever its priority; the priority only orders the tasks among the browser's own. "user-blocking" keeps the render passes and continuations ahead of the page's ordinary tasks (timers, network and message callbacks, the protocol of an automation client); "user-visible" puts them level with them.

Measured on one runner of the browser workflow, the same ControlCatalog site (WebGPU on SwiftShader) for both, three alternating runs of the page-switch route of `scripts/browser/navigation-cost.mjs` each (9 switches a run; 6 with the processor slowed down four times), medians of the run medians:

| Signal priority | Shown / ended ms | Worst ended ms | Slowed 4x: shown / ended ms | Slowed 4x: worst ended ms |
|---|---|---|---|---|
| user-blocking (default) | 50 / 56 | 1745 | 227 / 297.5 | 1943 |
| user-visible | 57 / 64 | 875 | 265.5 / 343.5 | 2161 |

The time to the first painted frame (read back through a canvas) varied by seconds between runs of the same priority on SwiftShader and is not compared. No measurement shows a benefit of "user-visible": the median switch was later with it in both conditions, and the worst switches were within the spread of the runs on either side. The default stays "user-blocking". A split by kind of signal would need the dispatcher to tell the page what its queue holds (the signal is raised under the dispatcher's lock, with the highest priority of the queue only), and there is nothing it would fix that was measured. The report of a renderer that stopped answering an automation client did not reproduce here.

To measure again: `node scripts/browser/navigation-cost.mjs <site> --signal-priority user-visible` (or `background`) sets the priority of the signal for that page (`__ferroDispatcherSignalPriority`, read once when `singleThreadedDispatcher.ts` loads), and the run without the option is the default.

## 7. Windowing model (question 5)

- **Lifetime**: `BrowserSingleViewLifetime` implementing the single-view and single-top-level lifetime contracts. `main_view` set and get forward to the view.
- **Top-level**: `FerroView` (upstream `AvaloniaView`) owns an embeddable control root over `BrowserTopLevelImpl`. One per host element; constructing more views on other elements is allowed after `setup_browser_app`. A process-wide id-to-weak-top-level map routes JS callbacks.
- **No windows**: the windowing platform's `create_window` panics, as the upstream method throws. Anything in `FerroUI.Controls` that assumes a `Window` (dialogs, message boxes, window-hosted popups, menus that open native windows) needs an overlay-based path.
- **Popups**: `create_popup()` returns `None`; the overlay popup host and overlay layer in the top-level are used, positioned by the managed popup positioner. Popups are clipped to the canvas. The overlay popup host and the managed positioner must therefore be part of the first usable `FerroUI.Controls`, not a later addition.
- **Size and DPI**: the surface synchronously measures the canvas's CSS content box and device pixel ratio before the top-level's initial layout; `ResizeObserver` then supplies exact device pixels and `devicePixelRatio`. Client size is `pixels / dpr`; `render_scaling` and `desktop_scaling` are both the device pixel ratio. Scaling notifications precede resize notifications, because a resize lays out and immediately paints/commits the view. Starting at `1x1` with scale `1`, or painting before the renderer receives the real scale, exposes an initial tiny or half-size frame on a 2x display. The canvas backing size is set at the start of each draw. `scripts/browser/tests/canvas_size.test.mjs` checks initial sizing against the observer; `startup_size.test.mjs` checks the first frame's size and far-corner coverage on navigation and refresh at 1x, 1.25x and 2x. Zoom and monitor changes arrive as a scaling change.
- **Coordinates**: `point_to_screen` and `point_to_client` are identity upstream. Keep it for the MVP; correct it with `getBoundingClientRect` when screens are ported.
- **Focus**: the host `<div>` is focusable. When the top-level gets focus inside the framework, focus the host; while a text input client is active, focus the hidden input instead and return focus to the host when it is cleared. `lost_focus` is not raised upstream; wire `blur` on the host to it.
- **Activation**: `visibilitychange` maps to activated/deactivated (background kind).
- **Splash**: on the first rendered frame, add the `splash-close` class to the element with class `ferroui-splash` inside the host.

## 8. Input (question 6)

| Feature | Approach (as upstream unless noted) | Phase |
|---|---|---|
| Mouse, touch, pen | Pointer events on the host: `pointerdown/move/up/cancel`. `pointerType` selects the device; one mouse device per `pointerId`. Pressure, tilt, twist forwarded. Button from `event.button`, modifiers from `event.buttons` and key flags. Coalesced points fetched lazily in one call as a flat number array | 1 (mouse), 2 (touch, pen) |
| Pointer capture | `setPointerCapture`/`releasePointerCapture` on the host from the pointer's platform-capture hook | 2 |
| Wheel | `wheel` event, delta scaled to lines. Upstream divides by 50 and ignores `deltaMode`; honour `deltaMode` | 2 |
| Keyboard | `keydown`/`keyup` on the host; DOM `code` maps to physical key, DOM `key` to key and key symbol (port the `KeyInterop` tables). Unhandled `keydown` with a one-character `key` becomes a text-input event | 2 |
| Text input and IME | Hidden `<input>` positioned at the caret. `set_client` shows and focuses it and mirrors surrounding text and selection; `compositionstart/update/end` drive pre-edit text and commit; `beforeinput` supplies deletion ranges; `set_cursor_rect` moves the element using the caret helper Not in the original: a client of the exact-edit connection (today RichEditBox) gets a second hidden element, a `<textarea>`, with a protocol of its own (section 14); every other client keeps the `<input>` | 2 |
| On-screen keyboard | `navigator.virtualKeyboard` `geometrychange` feeds the input pane. Not in the original: without that API (Safari on iOS, Firefox on Android) the visual viewport does, as the strip of the view below its visible part, when it is at least 80 CSS pixels high (lower is the browser's toolbars) and the page is not pinch-zoomed (`inputPaneGeometry.ts`, `webapp/tests/input-pane.test.mjs`) | 3 |
| Clipboard | Async Clipboard API (`read`/`write` with `ClipboardItem`, `readText` fallback, paste-event fallback for old browsers). Formats: `text/plain`, `text/html`, `image/png`, custom as `application/<prefix>.<name>`. Needs the completion-based clipboard contract | 2 (text), 3 (rest) |
| Drag and drop | Incoming only: `dragenter/over/leave/drop` on the host, items wrapped as a data transfer, files as storage items. Drag-out is not implemented upstream | 3 |
| Cursors | Cursor factory producing CSS cursor strings; custom cursors as `url(data:...) x y, fallback`. Set on the host style | 2 |
| Context menu, browser gestures | `oncontextmenu` returns false; `touch-action: none` | 1 |

**Pointer positions.** Not as upstream, which passes `offsetX` and `offsetY` of each event and
takes them for logical units. Those are relative to the padding corner of the target of the event,
which is the canvas while the pointer is free and the element of the view while it is captured,
and they are in CSS pixels, while the view is laid out in `pixels / dpr` units over the canvas.
Every position (pointer down, move, up and cancel, the coalesced points of a move, the wheel and
the drag events) is computed by one helper, `pointerPosition.ts`: the client coordinates of the
event, less the bounding rectangle of the canvas, divided by the scale of a transform or `zoom`
of an ancestor (rectangle size over border-box size), less the canvas's border and padding, times
the logical units per CSS pixel of the content box (backing width over the scaling, over the CSS
content width; per axis). The backing size and the scaling are the ones the framework last got
from the resize observer, so the position follows what is drawn even where the browser's
`devicePixelRatio` and its device-pixel box of the canvas disagree, and it never depends on which
element the browser hit. The rectangle and the style are read at each event, not cached. Where
the two agree, the result equals `offsetX` on the canvas to within the rounding of the backing
size (less than a device pixel across the view). Written for issue #534 (an offset between the
pointer and the view in Firefox under Wayland with fractional scaling), which was not reproduced
on that system; `webapp/tests/pointer-position.test.mjs` checks the conversion at 1x, 1.25x,
1.5x, 1.75x and 2x, at fractional corners, with a border and padding, `border-box`, a transform,
and a scaling that differs from the ratio of the backing size.

## 9. Fonts and text (question 7)

There are no system fonts. Upstream uses the Skia font manager as it exists in the WASM build and returns `SKTypeface.Default.FamilyName` as the default family; applications add fonts as embedded resources through font collections. What the SkiaSharp WASM binary embeds as its default typeface is **[U]**; with `skia-safe` on Emscripten assume **no usable default font**.

Decisions:

- Ship an embedded default UI font in a separate crate mirroring upstream's `Avalonia.Fonts.Inter` (`src/FerroUI.Fonts.Inter`, bytes via `include_bytes!`). The browser start-up registers it and sets it as the default family unless the application supplies font-manager options.
- The browser font manager is **collection-based**: installed families are the registered ones; typefaces are created from bytes; character fallback walks the registered collections in a configured order. On Skia this is a custom font manager fed from data; on the Vello configuration it is `skrifa`/`fontique` over the same byte store.
- Run-time sources, in this order of priority: embedded bytes (Phase 1); `fetch` of a URL to bytes, then register (Phase 3); Local Font Access API (`queryLocalFonts`, Chromium desktop only, permission prompt, **[V]**) as an optional opt-in (Phase 4 or never).
- Implications for the font-manager contract: fonts can be added after start-up, so the font manager needs a change notification that invalidates text layout and measure; no file paths anywhere in the contract (bytes or streams only); the default family name must be configurable rather than queried from the OS.
- Shaping: `FerroUI.HarfBuzz` unchanged on Emscripten. For `wasm32-unknown-unknown`, add a second text-shaper implementation on `harfrust` behind the same shaper contract. Since `harfrust` tracks HarfBuzz closely it could later replace the C++ build on all platforms; that is a separate decision.
- Fallback coverage (CJK, emoji) is the application's problem at first: document that fonts must be registered. Automatic fallback download is out of scope.

## 10. Storage, native control host, accessibility and the rest (question 8)

| Feature | Upstream | FerroUI |
|---|---|---|
| Storage provider | File System Access API where present, otherwise the `native-file-system-adapter` polyfill; bookmarks in IndexedDB; streams over `Blob.slice` and `FileSystemWritableFileStream`; a service worker makes save work in browsers without a native picker (marked unstable upstream) | Later (Phase 3; service worker Phase 4). Needs the completion-based storage contract and no `std::fs` in the storage abstractions |
| Launcher | `window.open(uri, "_blank")`; files unsupported | Phase 3, trivial |
| Native control host | Absolutely positioned DOM elements in a sibling `<div>` over the canvas; platform handle wraps a JS object | Phase 4. The handle type in the core must allow a non-integer handle |
| Screens | `window.screen`; multi-screen through `getScreenDetails` after permission | Phase 3; a single-screen stub in Phase 1 |
| Insets | Safe-area CSS variables, fullscreen as "system bar hidden" | Phase 3 |
| Platform settings | Theme, contrast, language, with change events | Phase 2 (theme), Phase 3 (rest) |
| System navigation | Back button through the history API | Phase 3 |
| Accessibility | None. The canvas is opaque to assistive technology | Later, and not a port: it needs a design (an ARIA mirror tree built from automation peers). Keep the automation-peer layer platform-neutral so this stays possible |
| Tray icon, window icon, z-order | Unsupported or stubbed | Stubs in Phase 1 |

### Browser Back and Forward

Opt in with `ferroui_browser::BrowserNavigationHistory::new(initial_route, on_traversed)` on the page's main thread. Keep the handle with the app's router and call `push(route)` when opening a new route. In the traversal callback, render the destination route directly. The callback receives the signed distance traveled in the app's history, including when the user jumps several entries at once. Navigating to a new route after Back clears the previous Forward entries.

The browser holds route identifiers in `history.state` for this router instance, and the address bar keeps the document URL. The router takes ownership of the current entry's state when initialized. When that entry already holds a route of the page (the page was reloaded on it, or a router was dropped and created again), the app history goes on from it: Back and Forward still reach the routes around it, and the initial route replaces the route of the current entry. Entries outside its history follow normal browser navigation. Choose one history owner for the page. Apps using `BrowserNavigationHistory` opt out of the legacy `add_back_handler` bridge to `TopLevel::BackRequested`: while a router is active `add_back_handler` has no effect, and a router cannot be created once that bridge is installed. The bridge is installed once; a second call has no effect.

## 11. Layout, tooling and phases (question 9)

```
src/Browser/FerroUI.Browser/
  Cargo.toml                 crate ferroui-browser
  lib.rs
  ferro_view.rs, browser_*.rs, cursor.rs, key_interop.rs, windowing_platform.rs, ...
  interop/                   one file per upstream Interop/*.cs
  rendering/                 one file per upstream Rendering/*.cs (no render_worker)
  storage/
  webapp/                    package.json, build.js (esbuild), tsconfig.json
    modules/ferroui.ts, storage.ts, ferroui-sw.ts
    modules/ferroui/..., modules/storage/...
  dist/                      built JS (generated, not committed)
src/FerroUI.Fonts.Inter/     embedded default font
samples/ControlCatalog.Browser/
  Cargo.toml, program.rs     binary crate (required by wasm-bindgen on Emscripten)
  wwwroot/index.html, app.css, main.js, favicon.svg
```

Workspace changes: the crates above as members, plus `src/FerroUI.OpenGL` (the OpenGL contracts, upstream `Avalonia.OpenGL`, which the Ganesh path of `FerroUI.Skia` and the WebGL render target implement); `skia-safe` features per target in the manifest of `FerroUI.Skia` (`graphite`+`metal` on Apple targets, `gl` on Emscripten); `FerroUI.Native` and `FerroUI.Desktop` are never built for the WASM target (the browser build selects its package).

Tooling:

- **Emscripten configuration**: plain `cargo build --target wasm32-unknown-emscripten` plus a repository script (`scripts/build-browser.sh` or an `xtask`) that runs esbuild, builds, and assembles `wwwroot` + `.js` + `.wasm` into a `dist` directory served by any static server. No trunk and no wasm-pack (wasm-pack has an open request for this target; trunk support **[U]**).
- Link settings (in `.cargo/config.toml` for the target) **[M]**: `linker = "em++"` (Skia needs the C++ runtime), `-sWASM_BINDGEN`, `-sMODULARIZE`, `-sEXPORT_ES6`, `-sENVIRONMENT=web` (the script of the module leaves out Node.js and worker support), `-sMAX_WEBGL_VERSION=2`, `-sALLOW_MEMORY_GROWTH=1`, `-sINITIAL_MEMORY=64MB` (the memory the module starts with, section 22, "Memory at the start"), `-sEXPORTED_RUNTIME_METHODS=GL,HEAPU8` (the JS side must reach Emscripten's `GL` object and the module memory), `-sINVOKE_RUN=0` (the host page starts the application; without it `main` also runs twice), `-sSTACK_SIZE=8MB` (the default stack of 64 KB is too small for layout and markup loading), `-sGL_ENABLE_GET_PROC_ADDRESS=1` (the OpenGL entry points of a context are resolved by name), and `EMCC_CFLAGS="-s ERROR_ON_UNDEFINED_SYMBOLS=0"` as rust-skia requires. No `-Cpanic=abort` and no `-Crelocation-model=static`. The backend imports its script module by a relative specifier, so there are no `wasm-bindgen` snippets to copy: `scripts/build-browser.sh <application>` assembles the site from the host page, `ferroui.js` and the `.js`/`.wasm` pair of the application: an example of the browser crate (`target/wasm32-unknown-emscripten/<profile>/examples/`) or a binary package of the workspace with its host page in the `wwwroot/` of the package (`target/wasm32-unknown-emscripten/<profile>/`, where the module of a binary is named after the target with `-` replaced by `_`), built with the `browser` profile of the workspace (section 18), plus the files that build scripts of the application leave in `$OUT_DIR/browser-site/` (asset bundles).
- **Browser scripts** (`scripts/browser/`): `setup.sh` installs the pinned toolchain (locally and, through the composite action `.github/actions/browser-toolchain`, in CI); `harness.mjs` serves a site and drives headless Chrome over the DevTools protocol (real pointer, wheel and key events, resize, screenshots, the console and the error log); the tests under `tests/` use it: `themed_view.test.mjs` (the input matrix and the services of the backend), `storage_view.test.mjs` (the storage provider) and `control_catalog.test.mjs` (the ControlCatalog site: start-up, WebGL2 and 2D-canvas rendering, resize, console errors, no upstream brand asset, and the drawer, navigation, a button click and typing into a text box driven with real events, and at the viewport of a phone a touch drag, a touch flick and a text box focused by touch at scale 1; run by the `browser` job of CI and before every Pages deployment); `capture.mjs` takes a screenshot of a site; `capture-catalog.mjs` captures a tour of pages of the ControlCatalog built with threads on the render thread and on one thread and reports the pixels that differ per page, and `catalog-pages.mjs` holds the tour and the functions that drive the catalog through the exports of its host (`browser-render-worker.md`, "B2.7"); `first-frame.mjs` measures the time from navigation to the first frame of a site (module downloaded, first draw, frame on screen, splash screen closed) over several loads with a fresh profile each, can write a CPU profile, emulate a network (`--throttle <Mbit/s>,<ms>`) and report the phases of a load (`--phases`: every file downloaded, module compiled and instantiated, the performance marks of the page; section 19); `scroll-profile.mjs` opens a page of the ControlCatalog site, scrolls it with wheel events and reports the processor time of the scrolling, with a CPU profile (section 18, "Run-time speed of the framework crates"); `wasm-size-report.py` attributes the bytes of a WebAssembly module to sections, embedded files, crates and generic families (section 18); `module-sizes.mjs` prints the raw, gzip and brotli sizes of the files of a site (and, with `--github-output`, the sizes of its WebAssembly module as step outputs); `combine-site.mjs` composes the site with both modules, the one built without threads and the one built with them, that `scripts/build-browser.sh <application> --both` builds, and `tests/site_loader.test.mjs` tests which module the page of such a site loads (section 21, "The site with both modules"); `render-placeholder-assets.mjs` draws the placeholder artwork of the published catalog.
- **Publication**: `.github/workflows/pages.yml` builds the ControlCatalog site, tests it and deploys it to GitHub Pages on pushes to `main` and on manual runs. Since B2.8 of `browser-render-worker.md` the site is the one with both modules (`scripts/build-browser.sh control-catalog-browser --both`): the workflow tests the module without threads, the module with threads and the page that chooses between them, and the budget below is applied to each of the two modules, of which a visitor downloads one. It deploys only while the WebAssembly module stays within the gzip budget `PUBLISHED_MODULE_GZIP_BUDGET_MB` of the workflow (16 MB; its history is in section 18: 12 MB, 14 MB from stage E4 of the XAML compiler, 16 MB from the WinUI 3 theme, 17 MB from the rich text controls, 16 MB again since 2026-11-18; each budget is the size of the module then with about 15 % headroom, rounded up); above it the size budget step of the deploy job fails before the deployment, and the raw and gzip sizes are in the summaries of the run. Only `main` is deployed (a manual run from another branch builds and tests only), and only the deploy job has `pages: write` and `id-token: write`. Every action of the workflows is pinned to a commit. The toolchain steps are shared with CI through the composite action `.github/actions/browser-toolchain`. GitHub Pages compresses responses itself (gzip, including `application/wasm`; no brotli was offered for `Accept-Encoding: br, gzip` when measured on 2026-10-05) and does not serve precompressed files, so the site carries none.
- **`wasm32-unknown-unknown` configuration**: trunk, with the same `webapp` bundle.
- TypeScript: keep upstream's esbuild script and ESLint configuration; three bundles as upstream. Asset fingerprinting and import maps are not needed initially.

Phases:

| Phase | Content | Exit criterion |
|---|---|---|
| 0 | Core constraints of section 12 applied in ongoing core and desktop work | No new violations; CI job `cargo check --target wasm32-unknown-emscripten` for `FerroUI.Base` and `FerroUI.Controls` |
| 1a | Toolchain spike: `skia-safe` (`gl`) + `harfbuzz-sys` + `wasm-bindgen` linked under emsdk 6.0.10+, drawing one rectangle and one shaped text run with Skia raster into a 2D canvas | Done 2026-10-05 in Chrome (WebGL2 and raster); size and start-up measured; binding approach confirmed. Firefox and Safari are still to be checked |
| 1b | **MVP**: `start_browser_app`, single-view lifetime, `FerroView`, `BrowserTopLevelImpl`, dispatcher, `requestAnimationFrame` render timer, canvas surface with resize and DPR, software and WebGL2 render targets, embedded default font, mouse pointer input, stub services | **A window-equivalent top-level in a `<div>` shows a basic control (a button with text inside a border), laid out and rendered through the normal compositor path, re-rendering correctly on resize and zoom, and reacting to hover and click** |
| 2 | Keyboard, wheel, touch, pen, pointer capture, cursors, text input and IME, text clipboard, theme setting, overlay popups verified (tooltip, flyout, combo box) | A text box is usable including IME; popups work |
| 3 | Rich clipboard, drag and drop, storage provider, launcher, screens, insets, input pane, navigation, activation, font fetch, multiple views, ControlCatalog sample | ControlCatalog runs |
| 4 | Vello backend and `harfrust` shaper on `wasm32-unknown-unknown`; native control host; service worker; accessibility design | Second configuration renders the catalog |

## 12. What to keep in mind now in core and desktop work (question 11)

1. **No blocking loop in the core.** The run loop belongs to the lifetime and platform, behind a separate, optional controlled-dispatcher contract. Setup must be callable without running.
2. **No blocking waits.** No nested dispatcher frames, no synchronous invoke-and-wait, no condition variables or channels with blocking receive, no `block_on`, in `FerroUI.Base` or `FerroUI.Controls`. Modal behaviour must be expressible with completions.
3. **Asynchronous platform services are completion-based** (clipboard, storage, launcher, screen details, font loading, graphics device creation). Decide the one completion type now, without an async-runtime dependency.
4. **Time comes from the platform.** Use the dispatcher's `now` and the render-timer tick timestamp. `std::time::Instant::now()` and `SystemTime::now()` panic on `wasm32-unknown-unknown`; keep them out of shared code even though Emscripten supports them (**[M]**: both work there, `std::fs` works against an in-memory file system, and `std::thread` spawning fails with `Unsupported`).
5. **No threads assumed.** No `std::thread::spawn`, no background render thread requirement, no timers implemented with sleeping threads. The compositor must run with commit and render on one thread. `UiStatic` and `thread_local!` are fine on both targets.
6. **`Rc` is right; do not add `Send`/`Sync` bounds to platform contracts.** JS handles (`JsValue`) are neither. Contracts that upstream documents as callable from any thread (the render-timer tick setter) should not force `Send` in the trait.
7. **No `std::fs`, `std::env`, `std::process`, `std::net` in shared paths.** Assets and fonts are bytes behind the asset-loader contract; file-path overloads belong to desktop-only code. Logging sinks must be pluggable (browser console).
8. **Popups without windows.** Overlay layer, overlay popup host and managed popup positioner are first-class; controls must not require a `Window`.
9. **Top-level without window.** `TopLevel` over `ITopLevelImpl` and the embeddable control root must be complete on their own; platform features are looked up with a `try_get_feature`-style query that may return nothing.
10. **Platform handles are not always integers.** The handle abstraction must be able to carry an opaque platform object.
11. **Renderer abstraction stays Ganesh-capable** and keeps a framebuffer path and a not-ready state (section 4). Do not let Graphite-only assumptions leak above `FerroUI.Skia`.
12. **Font manager is dynamic and path-free** (section 9).
13. **No reliance on unwinding for control flow.** The Emscripten configuration builds with `unwind` (the only strategy the pinned toolchain supports there, section 3) and `catch_unwind` works, but `wasm32-unknown-unknown` configurations are commonly built with `abort`: no `catch_unwind` for control flow; destructors must not be the only place where essential state is restored after a panic.
14. **32-bit `usize`.** Collection indices, hashes and pointer-sized casts must not assume 64 bits; keep 64-bit timestamps and ids explicitly `u64`/`i64`.
15. **Dependency hygiene.** Crates used by `FerroUI.Base` and `FerroUI.Controls` must build on both WASM targets; platform-specific crates are added under `cfg(target_...)`. Anything using `getrandom` needs its browser backend selected in the application crate.
16. **Size discipline.** Avoid large generic instantiations and `std::fmt`-heavy paths in hot generic code; WASM size is a product feature.

## 13. Verification status

### Verified by the feasibility spike (2026-10-05)

Measured on macOS arm64 with Emscripten 6.0.10, Rust 1.90.0, `skia-safe` 0.153.3, `harfbuzz-sys` 0.8.0, `wasm-bindgen` 0.2.129. Browser evidence is from **headless Google Chrome 154 only** (ANGLE on Metal).

- `skia-safe` with the `gl` feature builds for `wasm32-unknown-emscripten` from rust-skia's prebuilt binary (first build 1.5 minutes including the download); feature set as listed in section 3.
- `harfbuzz-sys` `bundled` builds under `em++` and shapes text.
- `wasm-bindgen` works on the target with the corrections of section 3: panic strategy `unwind`, `-sINVOKE_RUN=0`, matching command-line tool on `PATH`, linker `em++`.
- `skia-safe`, `harfbuzz-sys` and `wasm-bindgen` link into one module with the settings of section 11. A page that creates a WebGL2 context, registers it with the module's `GL` object and has Skia (Ganesh) draw shapes and a HarfBuzz-shaped glyph run renders correctly; so does the raster path blitted with `putImageData` from a view over the module memory. The module is 4.6 MB (1.9 MB with gzip) and instantiates in about 36 ms from a local server.
- A typeface can be created from bytes with Skia's font manager on the target; there is no default typeface, as section 9 assumes.
- The core crates (`FerroUI.Base`, `FerroUI.Controls`, the markup crates and the run-time loader, both themes, `FerroUI.HarfBuzz`, the ControlCatalog library) compile for the target unchanged. `FerroUI.Skia` needs its Skia features per target.
- No published Skia binary combines Graphite and Ganesh; with unsupported feature combinations the build of `skia-bindings` silently falls back to compiling Skia from source (and currently fails there). Feature resolution must be checked with `cargo tree -e features` before building for a new target.

### Verified with the backend skeleton (2026-10-05)

- Rust imports the script module by a plain relative specifier (`#[wasm_bindgen(raw_module = "./ferroui.js")]`), so the crate checks and tests without the bundle; the site places `ferroui.js` next to the script of the WebAssembly module. Exports of a library crate reach the page; properties of script objects are read with typed getters, without `js-sys`.
- The application does not start when the module is instantiated: the host page creates the module, hands it to the script side (`FerroExports.attach(runtime)`) and then calls the exported entry point. Every export is therefore resolved before the first callback fires.
- The `themed_view` example of `FerroUI.Browser` (Fluent theme, embedded Inter font, run-time XAML loader) renders correctly in headless Chrome 154 through WebGL2 (Skia Ganesh), through the 2D-canvas path (`?RenderingMode=Software2D`), with the dark variant at a device scale factor of 2, and re-lays out when its host element is resized. The page is up within a few seconds from a local server.
- Additional link settings: `-sSTACK_SIZE=8MB` (the default 64 KB stack is too small) and `-sGL_ENABLE_GET_PROC_ADDRESS=1` (the OpenGL entry points of the context are resolved by name).
- Size of that example, release profile of the workspace, not optimised for size: 48.7 MB of WASM, 10.2 MB with gzip. Section 18 reduces it to 25.9 MB, 8.3 MB with gzip (`main` of 2026-10-06).

### Verified with the ControlCatalog host (2026-10-05)

Measured on Linux x86_64 with Emscripten 6.0.10, Rust 1.90.0 and `wasm-bindgen` 0.2.129; browser evidence from headless Chromium 141 (the Playwright build of the cloud image) with WebGL through SwiftShader.

- `samples/ControlCatalog.Browser` (crate `control-catalog-browser`) starts the catalog with the Fluent theme in the single-view lifetime; `scripts/browser/tests/control_catalog.test.mjs` passes for `?RenderingMode=WebGL2` (the canvas has a WebGL2 context) and `?RenderingMode=Software2D` (a 2D context): the application is up 8 to 9 s after navigation from a local server, the main view is drawn, it is laid out again when the page grows from 1024x700 to 1440x900 and shrinks to 800x600, and nothing is logged as an error (`images/control_catalog_browser.png`). SwiftShader satisfies `failIfMajorPerformanceCaveat` when Chrome runs with `--use-angle=swiftshader --enable-unsafe-swiftshader`, which the harness passes.
- Input in the catalog, with real pointer and key events (`control_catalog.test.mjs`): the toggle button opens the drawer of the main view at 600 pixels (overlay mode); the drawer reaches the pages Basic Input, Buttons, CheckBox, Text and TextBox, each showing its content; a click on the first button of the Buttons page raises its `Click`; text typed into the text box of the TextBox "First Look" sample, and Backspace, change its text and the caption bound to it. The host exports `catalogState()` (JSON: the drawer, the current page, whether the navigation page is navigating, the focus, and the visible text blocks, text boxes and buttons with their bounds and whether the pointer reaches them), and the host page exposes the module as `globalThis.controlCatalog`. The navigation page ignores a navigation while it runs one (as upstream), so the test waits for a navigation to end before the next click.
- The catalog logs the binding warnings of the gap the desktop host shows too (`$parent[MainView].ViewModel`, plain properties of a class through a base handle; see `CRITICAL-PATH.md`, item 23a); they go to the console log, as the console trace listener of the managed original writes them.
- Size, release profile of the workspace, not optimised for size: 84.8 MB of WASM, 32.2 MB with gzip at level 9, 26.4 MB with brotli at quality 11; the script of the module 195 kB (39 kB gzip). A Pages deployment needs the module within 12 MB with gzip; section 18 reduces it to 31.9 MB, 9.5 MB with gzip.

### On a phone (2026-10-17)

Reported from a phone: a swipe moved the content only a little. Reproduced in headless Chrome 154 with the viewport of a mobile browser (`Emulation.setDeviceMetricsOverride` with `mobile: true`, 400x800 CSS pixels) and touch input (`Emulation.setTouchEmulationEnabled`, `Input.dispatchTouchEvent`); `control_catalog.test.mjs` opens such a page with `start({ phone: true })`.

- **Touch scrolling.** The input path was sound: the host element has `touch-action: none` (as upstream), so the browser takes no gesture over and sends no `pointercancel`; the pointers are touch pointers in CSS pixels, captured on `pointerdown`; the scroll gesture recognizer of the scroll viewer moves the content with the finger (a drag of 200 px scrolled the home page by 195 px, 200 less the start distance of 5 px, at device scale factors 1 and 3). What was missing was the inertia after the release: the recognizer started the clock of the inertia with its first frame, so that frame scrolled by nothing, and the scroll content presenter, which chains scrolling by default, left that event unhandled, which ends the gesture. The content therefore stopped with the finger on every touch platform. The recognizer now times the inertia from the release with a stopwatch, as upstream (`DEVIATIONS.md`, "Corrected divergences"). Measured, a flick of 200 px (the finger lifted while it moves, about 1100 px/s): 195 px before, more than 630 px after, the content slowing down to a stop; a drag of 300 px over a second, released while moving: 295 px before, 445 px after. Tests: `the_first_frame_of_scroll_inertia_scrolls` (`FerroUI.Base`), `touch_flick_scrolls_on_with_inertia` (`FerroUI.Controls`) and the check "a touch swipe scrolls the content with the finger and a flick scrolls it on after the release" of `control_catalog.test.mjs`, which failed before the fix.
- **The on-screen keyboard.** Also reported: when the keyboard shows the page zooms in, and when it hides the page cannot be zoomed out. The text input method focuses a hidden input element of the view, which had the default font of an input (13.33 px); a mobile browser zooms into a focused input with text under 16 px (Safari on iOS always, Chrome on Android to a legible size), and the view, which takes every touch, leaves no way to pinch back. Upstream's element is the same, and neither its webapp nor its sample page handle the visual viewport. Fixed (section 14): the element has text of 16 px, the host page and the pages of the examples ask for `interactive-widget=resizes-content` (Chrome on Android lays the view out in what the keyboard leaves), and an offset the browser leaves the document at after the keyboard is undone when the document has nothing to scroll. Measured in the emulation: the focused element had text of 13.33 px before and 16 px after; the page stays at scale 1 with no offset when a text box is touched (headless Chrome shows no keyboard and does not zoom by itself). Test: "a text box focused by touch on a phone leaves the page at scale 1" of `control_catalog.test.mjs`. Not verified on a device.
- **Pointer time stamps.** On the Linux runner of CI (no GPU, the page drawing with SwiftShader on its own thread) the flick still stopped with the finger: a frame took longer than the 40 ms after which the velocity tracker takes a pointer for stopped, and the handler stamped each event with the time it got to it, so the release came more than 40 ms after the last move. A pointer event is now stamped with the time the browser raised it (`DEVIATIONS.md`, "Browser backend"); the check gives its touch events the times of a touch screen (`Input.dispatchTouchEvent` with `timestamp`, a move every 16 ms) and, with the processor of the page throttled twenty times (`Emulation.setCPUThrottlingRate`), scrolls by more than 630 px, where the stamps of handling stopped the content with the finger (195 px, as on the runner).
- The device scale factor of the emulation must come from the browser's command line (`open(.., { scale })`), as the harness does: with `deviceScaleFactor` in the override, `ResizeObserver` reports CSS pixels as device pixels and the view is laid out at a third of its size at a factor of 3.

### Still not verified

- Firefox, Safari and mobile browsers on real devices; WebGL1; the `failIfMajorPerformanceCaveat` fallback to the raster path.
- Whether all of `web-sys`, `js-sys` and `wasm-bindgen-futures` are usable on the Emscripten target (the boundary rules of section 5 keep them out of the port).
- Whether a newer Rust toolchain or a rebuilt standard library allows `-Cpanic=abort` on the target, and what it would save.
- Run-time speed (layout, rendering, input) of the size-optimised module after start-up; start-up and size are measured in section 18.
- `vello_gpu` and `vello_cpu` behaviour on Emscripten; the `vello_hybrid` to `vello_gpu` rename date and versions (secondary source; only the existence and description of `vello_gpu` were confirmed in the README).
- Vello feature gaps against the drawing-context contract and its current text-rendering quality.
- WebGPU availability per browser and OS (secondary sources, not vendor documentation).
- What default typeface, if any, the SkiaSharp WASM binary embeds, and how upstream apps get text without registering a font.
- trunk support for `wasm32-unknown-emscripten`.
- Rust standard-library requirements for WASM threads on either target (not investigated further because threads are rejected).
- The textarea of a connection client (section 14, R10 of #243) with real input methods and on-screen keyboards: Japanese, Chinese and Korean IMEs on desktop browsers, autocorrect and the `inputmode` keyboards of Chrome on Android and Safari on iOS. Its protocol is tested with node doubles and a RichEditBox in a test application; the headless Chrome job does not type into a RichEditBox.

## 14. Upstream quirks: do not copy as is

| Location | Observation | FerroUI action |
|---|---|---|
| `timer.ts` / `TimerHelper.cs` | The animation-frame callback calls the export without the timestamp although the managed side takes a `double` | Pass the timestamp |
| `input.ts` key handlers | Handlers return a promise and call `preventDefault` in `.then`; `keydown` prevents default unless the event was handled while a clipboard read is pending, `keyup` prevents default when **not** handled. In effect almost every key's default action is suppressed while the host has focus | Fixed: the exports answer synchronously and `shouldPreventDefault` decides while the event is dispatched. Keys of a composition and dead keys are the browser's; a handled key is prevented; an unhandled key keeps its default action when it is a Ctrl/Meta/Alt combination, a function key or Tab, and is prevented otherwise (characters, Space, arrows, paging keys, Backspace). `scripts/browser/tests/themed_view.test.mjs` holds the test matrix |
| `input.ts` pointer unsubscription | Removes `pointerover` instead of `pointermove`; the `beforeinput` listener is never removed | Fixed; the subscription is ended when the top-level is disposed |
| `BrowserInputHandler.OnWheel` | Fixed divisor 50, `deltaMode` ignored | Fixed: `deltaMode` is passed. Pixels are divided by 50 (the scroll presenter scrolls 50 units per delta of 1); lines by 3 (a delta of 1 is one wheel notch in the Windows and X11 backends, and a notch is three lines); a page is the size of the view divided by 50 |
| `softwareRenderTarget.ts` | A premultiplied framebuffer is passed to `putImageData`, which expects straight alpha; translucent pixels over page content come out wrong | Fixed: the frame is converted to straight alpha into a retained buffer before it is put on the canvas (opaque and transparent pixels are copied unchanged); `webapp/tests/software-blit.test.mjs` checks the composited pixels in headless Chrome |
| `BrowserTopLevelImpl` | `PointToScreen` is the identity; `LostFocus` is never raised; `Dispose` does not unsubscribe input | `LostFocus` is raised and input is unsubscribed (below). `point_to_screen` stays the identity: a page knows where its window is on the screen (`screenX`) but not where the viewport is inside the window (the browser's own bars), so a corrected value would still be wrong by an unknown offset |
| `input.ts` `getModifiers` | The barrel button of a pen is detected by comparing the **event type** (`"pointerdown"`, ...) with `"pen"`, so it is never reported and the button counts as the right mouse button | Fixed: the pointer type decides; tested with synthetic pen and mouse events |
| Focus leaving the view (not in the original) | The framework is never told that the page moved the keyboard focus away | The host reports `focusout` when another element of the same document takes the focus, or nothing does while the document still has the focus (a click on the page). A plain `focusout`/`blur` is not used: it also fires when the window or the tab is deactivated, and the browser restores the focused element afterwards without telling anyone, so the view keeps its focused control then. While the loss is reported the text input method does not give the focus back to the host, and the hidden input element is not a tab stop (`tabIndex = -1`), so Tab leaves the view in one step |
| `BrowserInputHandler.OnKeyDown` | Every unhandled key whose `key` is one character is raised as text, whatever the modifiers: Ctrl+R types "r" (and counts as handled) | Fixed: with Meta, or Control without Alt, the key is a command and no text; Shift, Alt and AltGr (Control with Alt) still produce characters |
| `BrowserTextInputMethod` focus calls | `SetCursorRect` and showing the input element focus the hidden input element unconditionally | Not while the page reports that the focus left the view: a text box that moves its cursor as it loses the focus would take the focus back from the element the user went to |
| Key events without `code` or `key` | The exports take non-null strings | `code` and `key` are optional across the boundary (some virtual keyboards and autofill send such events): an unknown key, no text |
| `BrowserInputHandler.OnPointerMove` | The coalesced-points loop steps the index by the item size while bounding by point count | Fixed: every coalesced point but the last (the event itself) becomes an intermediate point |
| Promise-based imports (`Task` returned by `[JSImport]`) | The runtime marshals a promise into a task | One completion mechanism: an asynchronous import returns its promise, `interop/completion_helper.rs` gives it a request id and hands both to `CompletionHelper.track`, and the page answers through `CompletionHelper_OnResolved`/`CompletionHelper_OnRejected`; the future of the request is woken and polled by the dispatcher. Dropping the future forgets the request. Tested natively behind a private tracker trait |
| `BrowserDataTransferHelper.GetReadableItemFormats` | `hasSupportedImage = formatString is "image/png"` is assigned in the loop, so the bitmap format is offered only when the PNG is the last format of the item | Fixed: accumulated |
| `input.ts` `tryGetReadableDataItemValue` | Reads a string item of a drag operation with `getAsString`, whose callback runs after the event: the value is always empty | Fixed: the items of a drag event carry its data transfer, and `getData` reads the value while the drop is dispatched (in the other drag events the browser answers `""`, as for every page) |
| `dom.ts` `getSafeAreaPadding` | Returns left, top, bottom, right; `BrowserInsetsManager` reads left, top, right, bottom, so bottom and right are swapped | Fixed: returns left, top, right, bottom |
| `input.ts` paste fallback | `keydown` keeps its default action while a clipboard read waits for the paste event; `keyup` rejects the read without a reason; the read resolves with the items of the paste event, whose values are read after the event, when `getAsString` no longer calls back, so the read never completes | Kept within the synchronous key policy: a handled `keydown` that started such a read is not prevented (the paste is its default action). Fixed: the paste listener reads the string values with `getData` while the event is dispatched (a `string` readable item with its format); files stay items of the event. The rejection carries an error message, reported as a clipboard error of kind `Other` |
| `navigationHelper.ts` `addBackHandler` | After a handled request it goes `history.forward()` to the entry it pushed; that navigation fires `popstate` too, which it takes for a second back request, so every back navigation is reported twice | Fixed: the `popstate` of its own forward navigation is skipped |
| `Interop/NavigationHelper.AddBackHandler` | Not called anywhere since upstream #15849: the back navigation of the browser never reaches `BrowserSystemNavigationManagerImpl` | Kept: the navigation manager is registered, and `interop::navigation_helper::add_back_handler` is public for an application that wants the back button (it pushes a history entry). The callback is the export `NavigationHelper_OnBackRequested` instead of a function passed to the page |
| `ClipboardImpl`, `BrowserDataTransferHelper.TryGetValue` | Tell string formats from byte formats by the data type of the requested format (`DataFormat<string>`, `DataFormat<byte[]>`) | The formats of the framework carry no data type: when writing, the type of the value decides; when reading, formats whose name on the page is a `text/*` media type are strings and the others bytes, the rule the formats of an item are created with. So a string application format (`create_string_application_format`, `application/frn-fmt.*` on the page) is read as bytes, where the original returns its text; the application gets the UTF-8 bytes of the text instead |
| `BrowserInputHandler.OnDragEvent` | Writes `DragDropEffects.ToString()` in lower case to `dropEffect`: a combination (`"copy, move"`) is not a value the page accepts | Kept; documented on `drop_effect_name` |
| `BrowserInsetsManager.IsSystemBarVisible` | The getter answers whether the page is in full screen, while the setter requests full screen when the bars are to be hidden: the getter is the inverse of what its name says | Kept (`is_system_bar_visible` returns `is_fullscreen`) |
| `ScreenHelper.checkPermissions` | `permissions.query({ name: "window-management" })` rejects in browsers that do not know the name (Firefox, Safari), and nothing catches it | Kept: the rejection is reported by the browser as unhandled; the screens work without the details |
| `stream.ts` `write` | The copy fallback writes the original span, not the copy | Fixed: `stream.ts` is rewritten over `FerroExports.runtime.HEAPU8`, fetched per call; a written chunk is copied out of the module memory before the call returns (the writable stream queues it). The storage tests write a 3 MB file while the memory grows |
| `BrowserStorageProvider.cs` | Script exceptions propagate to the caller of `OpenFileBookmarkAsync`, `OpenFolderBookmarkAsync` (`OpenBookmark`), `TryGetWellKnownFolderAsync` (`ImportStorage`), `GetBasicPropertiesAsync` (`GetProperties`), `SaveBookmarkAsync` (`SaveBookmark`), `ReleaseBookmarkAsync` (`DeleteBookmark`), and of `GetFileAsync`/`GetFolderAsync` for messages other than the three suppressed ones; a disposed item throws `ObjectDisposedException` | Contract seam: these contracts have no error channel. The `JSException` becomes `None` (bookmark open and save, well-known folder, `get_file_async`, `get_folder_async`), properties without values, or `()` (bookmark release); a disposed item has an empty name, and its fallible operations fail with an I/O error |
| `WriteableStream.cs` | `Seek` returns the new position without storing it; the `Position` setter seeks to the current position, ignoring the value; writes do not extend `Length`; the initial `Length` is the old size of the file although `openWrite` truncates it (`keepExistingData: false`), so `Seek(.., End)` lands past the content | Fixed: the position is stored, the setter seeks to the value, writes extend the length, and the length starts at 0 |
| `BlobReadableStream.cs`, `WriteableStream.cs` | `Read` and `Write` throw: only `ReadAsync` and `WriteAsync` work, and `WriteAsync` reports the failure of each write. The storage contracts of the port hand out synchronous `Read` and `Write`, and the browser cannot block | Contract seam. Reading: opening a file reads the blob into memory first, and fails with `UnexpectedEof` (upstream's `EndOfStreamException`) when the blob yields fewer bytes than its length; `read_async` keeps the sliced read. Writing: `write` issues the write without waiting; `write` and `flush` report a failure that has already settled, but cannot wait for one (`flush_async` and `write_async` do). Dropping the stream closes it. That close stays registered for its file (matched with `isSameEntry`, whichever item opened it): opening the same file or reading its properties waits for it, and a failed write or close is logged (area `BrowserPlatform`) and reported as an error by the next opening of that file. A close that never settles holds back only its own file. Remaining difference: code that writes through the synchronous stream and never opens the file again sees a failure only in the log |
| `storageItem.ts` `moveAsync` | Passes the storage item instead of its handle to `FileSystemHandle.move`, which rejects it; the move resolves to nothing, so `MoveAsync` returns `null` | Fixed: the destination handle is passed and the moved handle returned; the storage tests move a file |
| `storageItem.ts` `verifyPermissions`, `saveBookmark` | Skip permissions and bookmarks only when the browser has no native picker. With `PreferFileDialogPolyfill` the handles are the polyfill's even where native pickers exist: its save handle reports no write permission, so every save fails, and its handles cannot be stored in IndexedDB | Fixed: both also require a native `FileSystemHandle`; the storage tests save through the polyfill's download |
| `nativeControlHost.ts` `releaseChild` | Forgets the element of the attachment without removing it from the element of the view | Kept: the host detaches the control (`attachTo(null)` removes the element) before it disposes the attachment, so nothing is left behind in the flows of the native control host |
| `BrowserNativeControlHost.CreateNewAttachment` | Disposes the attachment when setting its host throws | The calls into the page do not fail with a Rust error, so there is nothing to dispose; a host of another platform, a handle that is not a `JsObjectControlHandle` and a disposed attachment panic, as the casts and `ObjectDisposedException` of the original throw. The core contract `INativeControlHostImpl` has `as_any` for the cast to the browser host |
| `NativeControlHost` (core, not the backend) | Moves the native control when the bounds or the visibility of an ancestor change, not when a render transform does. A page that a navigation page slides in (`PageSlide` animates a `TranslateTransform`) places its native controls at the start of the slide, a page width to the right, and they stay there until a bound changes (seen on the Native Embed page of the catalog) | Kept, as the core control is ported as is; `control_catalog.test.mjs` resizes the view after the navigation |
| `input.ts` pointer events over native controls | The pointer and wheel handlers of the view also take the events whose target is a native control (an element inside the native host): the coordinates (`offsetX`, `offsetY`) are then relative to that element, and a press is captured implicitly by the framework, so the release and the `click` go to the element of the view and the native control never gets its click (seen with the button of `embed.js`) | Fixed: an event whose target is inside a native control is left to it. While the view captures the pointer the target is the element of the view, so a drag started on the view continues over native controls. Keyboard and focus events are unchanged. A pointer that moves from the view onto a native control without capture gives the view no move or leave, so the pointer-over state of the control under it stays until the pointer comes back (upstream sent those moves, with coordinates relative to the native element) |
| `dom.ts` `createAvaloniaHost`, the input element of the text input method | The hidden input element has the default font of an input, 13.33 CSS pixels. A mobile browser zooms the page into a focused input whose text is smaller than 16 pixels (Safari on iOS always, Chrome on Android to a legible size); the view takes every touch (`touch-action: none`), so the page cannot be pinched back, and once the keyboard hides it stays zoomed in (reported on a phone with the ControlCatalog) | The element has text of 16 pixels; its text is transparent, so nothing shows. `control_catalog.test.mjs` checks at the viewport of a phone that the input element a touched text box focuses has text of at least 16 pixels and that the page stays at scale 1 (headless Chrome shows no keyboard and does not zoom by itself, so the check is the condition the browsers zoom on) |
| `dom.ts`, the host the view creates (the row above), the textarea of a connection client (not in the original; R10 of #243, `docs/porting/winui-rich-text.md`) | The view has one hidden `<input type=text>`, whose `onpaste` returns false. An input of type text has no newlines (its value drops them), so the UTF-16 offsets of a multi-line document cannot be mirrored into it | A second hidden element, `<textarea rows=1 wrap=off>` (`ferroui-text-input-element`), is created beside the input and is the element of a client whose `input_method_connection()` is `Some` (decision D5): `BrowserTextInputMethod` switches the element it shows, focuses and positions when the client changes. The textarea keeps the document's text with LF line ends (CR and CRLF of the model are mapped, `browser_text_input_projection.rs`) and its directed selection in UTF-16 units; it is never replaced, so a running composition survives a change of options. Its paste is not blocked: a paste the framework does not take in its keydown (a context menu, a virtual keyboard) arrives as a checked edit, and a clipboard read awaiting the paste for that input still takes the event. Copy and cut stay blocked, as on the input. Other clients, including TextBox and FerroEdit, use the single-line `<input>` with its own event handlers and blocked native paste (`webapp/tests/text-input.test.mjs`) |
| `input.ts` text events of a connection client (not in the original; R10 of #243) | `beforeinput` reports a deletion range, composition events set the preedit text and commit through a raw text event | For the textarea only (`textInput.ts`, `browser_text_input_dom.rs`): every mirror of the client is a snapshot with an opaque revision. A `beforeinput` against the current revision gets a token, or is prevented; the `input` that follows is turned into one exact edit of that snapshot (`browser_text_input_edit.rs`, anchored on the selection `beforeinput` saw) and applied through `TextInputMethodConnection::apply_edit`, or rejected, and the textarea restored to the last snapshot. A composition gets a token of its own: its updates replace the composed range of the connection's composition session, its end commits (or cancels on Escape, or deletes on an empty accepted end); events with an old token (after a focus change or reset) are dropped. Exact edits outside a composition at a collapsed caret are typing and merge into one undo unit (#243 review M6; `browser_dom_input_one_character_edits_merge_into_one_undo_unit`). Tests: `browser_text_input_dom_tests.rs` (a RichEditBox in a test application), `webapp/tests/text-input-connection.test.mjs` |
| `BrowserTextInputMethod.SetOptions` | Does nothing: the input element gets no hints | A client without the connection (TextBox) gets the keyboard hints of its options as attributes of the input element, written before the element is shown and focused: `inputmode` from the content type, `enterkeyhint`, `autocapitalize` (left to the mask while the input is a password input) and `lang`; never `spellcheck`, `autocorrect` or `writingsuggestions`, since that element has no checked edits for a browser correction (`applyInputElementOptions`). For a connection client the options become attributes of the textarea (`inputOptions.ts`, `browser_text_input_options.rs`): `inputmode` from the first input scope of the owner, read through the connection (decision D8), or else from the content type; `enterkeyhint`, `autocapitalize`, `lang`; `spellcheck`, `autocorrect` and `writingsuggestions` only when suggestions are asked for, the input is not sensitive and the client takes exact edits; `autocomplete=off` always. Only changed attributes are written; the element, its value, selection and composition are kept |
| `BrowserInputHandler.OnKeyDown` while composing | An unhandled key whose `key` is one character is raised as text also while the input method composes; an IME that reports the literal key during a composition then inserts it besides the composed text | Fixed for every client: no text from a key down while the text input method composes (before or after the key event); the composition's end commits the text. Test: `browser_text_input_composing_character_key_does_not_dispatch_an_extra_raw_text_commit`. Recorded in `DEVIATIONS.md` (browser backend) |
| `input.ts` key handlers while composing | The `key` of the event is passed as it is; browsers that report the literal key during a composition (Chrome and Firefox on macOS) raise `KeyDown` of Enter, Space or an arrow for the key that picks or moves through candidates, so a shortcut of the application on Enter runs while a candidate is picked | Fixed: a key event with `isComposing` reaches the framework as `Process` (`Key::ImeProcessed`, the key of the input method; the physical key stays in `code`), on key down and key up. Its default action stays the browser's. Test: `webapp/tests/text-input.test.mjs`, "a key of a running composition reaches the framework as an input method key" |
| `input.ts` pointer events: Safari's trackpad pinch | Not handled: Safari on macOS reports a pinch of the trackpad as WebKit gesture events, not as the wheel events with Control of other browsers; the view does not see it and Safari zooms the page | Fixed: the gesture events of the view are prevented and each change of scale is raised as a wheel event with Control, `deltaY = -100 * ln(scale / previous scale)` pixels (Chromium's step), at the gesture's position. A pinch while touches are down (Safari on iOS) is left to the touch pointers; a change within 100 ms of a Control wheel event is not raised. Test: `webapp/tests/gesture-pinch.test.mjs` |
| `dom.ts` `initGlobalDomEvents`, the document after the on-screen keyboard | Nothing: a mobile browser scrolls the document to bring the focused input element into what the keyboard leaves (Safari on iOS even when the page cannot scroll) and does not always scroll it back when the keyboard hides, which leaves the view shifted | Added: when the visual viewport grows back to the height of the layout viewport and the document has nothing to scroll, an offset it is left at is undone (`scrollTo(0, 0)`); a document that scrolls is left alone. Not verified on a device: headless Chrome has no keyboard to show |
| ControlCatalog host page, the viewport element (host-level difference; also the pages of the examples of `FerroUI.Browser`) | `width=device-width, initial-scale=1.0`: Chrome on Android shows the keyboard over the page (`interactive-widget=resizes-visual`, the default), so the view keeps its size and the part under the keyboard is hidden | `interactive-widget=resizes-content`: Chrome on Android makes the layout viewport smaller while the keyboard is shown, the host element follows it and the view is laid out in what the keyboard leaves (Safari ignores the key) |
| `BrowserStorageProvider.cs` storage items of a data transfer | The import of the storage module started with a drag event is not awaited (`_ = AvaloniaModule.ImportStorage()`), and `JSStorageFile.OpenReadAsync` does not import it, so reading a dropped file right away can call into a module that is not loaded yet (`StorageItem` undefined) | Fixed: every operation of a storage item awaits the import (a no-op once the module is loaded) |
| `JSStorageItem.MoveAsync` / `DeleteAsync` after a write | A writable stream of the file that is still closing locks its handle, so a move or a delete right after a write fails (`NoModificationAllowedError`) | Fixed: a move or a delete first waits for the closes pending on the file, as an opening of the file does |
| `BrowserPlatformOptions.RegisterAvaloniaServiceWorker`, `AvaloniaServiceWorkerScope` | Options of the service worker, marked unstable | `register_ferro_service_worker` and `ferro_service_worker_scope`; the worker is `ferroui-sw.js`, which `scripts/build-browser.sh` places at the root of the site (its scope is its directory, and the polyfill finds it with `getRegistration()` against the address of the document). Registration is not awaited, as the `void` import of the original; a failure is an unhandled rejection of the page |
| `avalonia-sw.ts` `MessagePortSource` | Asks the page for the next chunk (`PULL`) only after it received one, and has no `pull`; the polyfill's writer waits for a first `PULL` before it writes anything, so a save through the worker never sends data and the download never starts (seen in headless Chromium: the frame of the download stays in navigation) | Fixed: `pull` asks for a chunk whenever the stream wants data, the first one included, and a received chunk is only enqueued (what the comment of the original describes). `storage_view.test.mjs` downloads a file through the worker |
| `native-file-system-adapter` `downloader.js` `createWritable`, with `avalonia-sw.ts` | Posts the stream to the service worker and navigates the download frame in the same turn; the two are not ordered, and when the request of the frame reaches the worker first the address is unknown, the server answers 404 and the save is lost without an error | Fixed: the save handle is the port's (`storage/downloadFileHandle.ts`), which navigates the frame when the worker's first request for a chunk arrives; the worker records the address before it makes the stream (`browser-render-worker.md`, "The streamed save that never arrived") |
| `ControlCatalog.Browser` host: the resources of the sample (host-level difference, not a change of the framework) | The runtime downloads every resource of the sample's assembly (the 79 photographs and 5 fonts) with the other boot resources before `Main` runs, and `AssetLoader` opens them synchronously | The asset API and its semantics are unchanged (synchronous `AssetLoader`; assets registered with `register_assets`, the registry's existing entry point, one asset per call; an asset registered later is seen after `invalidate_assembly_cache` of its assembly, as for any newly registered assembly). With the feature `separate-assets` the catalog's build script embeds no picture or font: it copies each asset file, byte for byte, into the site under the path that mirrors its asset path (`assets/ControlCatalog/Assets/delicate-arch-896885_640.jpg` for `ferres://ControlCatalog/Assets/delicate-arch-896885_640.jpg`); there is no container format and no unpacking. `assets/ControlCatalog.json` lists the files by what reaches them, from a scan of the sample (`samples/ControlCatalog/build/page_files.rs`: the documents and Rust files of the sample are scanned for asset paths, font-collection directories, file patterns and run-time joined file names, and for the classes and modules each source reaches from `App.xaml`, the main view and window, the start page, and each entry of the page list): the start-up files (what the start-up reaches, and what no source names, reported as build warnings) and the files of each page by header (what the page reaches beyond the start-up files; a file several pages use is listed for each and fetched once); files only sources nothing reaches name (the demos of `NavigationDemoPage`, whose class is not ported) belong to no page. The host page preloads the list and the start-up files (`index.html`; `tests/asset_files.rs` checks that the preloads are the start-up files), registers each start-up file under its URI (`registerAsset`, `page_assets_browser.rs`) and starts the application; before the catalog creates a page, `MainWindowViewModel.navigate_to_async` awaits the hook `control_catalog::PageAssets` (not in upstream, set only by the browser host; the desktop host sets none and embeds every asset), which fetches and registers the files of the page (`page-assets.js`); of navigations asked for meanwhile the last one wins, and a page one of whose files cannot be fetched is not created. After the first frame the other files are fetched while the page is idle, four at a time, those of pages smallest first and those of no page last (`?PrefetchAssets=false` turns that off). Fonts: `ferres://ControlCatalog/Assets/Fonts#Family` loads every font of the directory into one font collection, created when a page first uses it and kept by the font manager, so every page that names the directory (TextBlock, TextBox) waits for all its files, the CJK font included; nothing at start-up names it, so deferring it changes no other page. The font fallbacks of the browser catalog (`App::font_fallbacks`, since 2026-11-01) are small subsets of their own in `Assets/FallbackFonts` (emoji, Arabic, the CJK characters of the catalog and a few symbols, about 110 KB together), which `app.rs` names, so they are start-up files: the emoji, Arabic and CJK text of the TextBlock, RichTextBlock and RichEditBox pages draws with them instead of missing-glyph boxes. `tests/asset_files.rs` checks that every page of the list, and every sample of its entry, opens only start-up files and files of its own; `control_catalog.test.mjs` checks the downloads (each file once, the preloads, no bundle), the pictures and the CJK glyphs in the browser. Sizes, requests and start-up times: section 19, "Assets on demand" |
| `EmbedSample.Browser.cs` | Imports `embed.js` on first use (`JSHost.ImportAsync`) and adds the button once the import completes | `embed.js` is imported statically with the module (the boundary has no run-time module import) and the button is added while the control is created |
| Threaded mode | Reaches into non-public runtime APIs | Not ported |
| Skia's prebuilt archive in a module with WebAssembly exceptions (host-level difference, not a change of the framework; `src/Skia/FerroUI.Skia/emscripten/emscripten_sjlj.cpp`) | Upstream's browser backend runs on the .NET runtime's own build of SkiaSharp, with no Rust unwinding. Here Rust 1.93 and later unwind with WebAssembly exceptions (section 3), and Emscripten links no object compiled with its script-based setjmp and longjmp into such a module, which rust-skia's `libskia.a` is (libjpeg-turbo, libpng, FreeType) | `ferroui-skia` provides Emscripten's own protocol for those objects inside the module, for the browser target only: `emscripten_longjmp` records the target with `setThrew` and throws; the innermost `invoke_*` catches only that jump, records it with `setThrew(1, 0)` and returns. As in the script version the stack pointer of the `invoke_*` frame is restored: the function saves `__stack_pointer` on entry and its catch writes it back (read from the disassembly of `invoke_vi` in the compiled object, with the relocations to `__stack_pointer`). Rust panics and C++ exceptions pass through. Nothing is observable: a damaged PNG or JPEG fails to decode as before (`themed_view.test.mjs`). **Remove it** (the file, its build in `build.rs` and the `cc` build dependency) when rust-skia publishes binaries for `wasm32-unknown-emscripten` compiled with `-sSUPPORT_LONGJMP=wasm`: then `llvm-nm -u libskia.a` lists no `invoke_*` and no `emscripten_longjmp`, and Emscripten links the archive as it is |
| `BrowserPlatformSettings` (no counterpart: the contract has no motion preference) | The browser reports whether the user wants less motion (`prefers-reduced-motion`), and nothing reads it | `animations_enabled` (`IPlatformSettings`, a FerroUI addition; DEVIATIONS.md, Platform settings) asks the page for each animation (`FerroDOM.getAnimationsEnabled` in `dom.ts`, not kept): `reduce` turns animations off; a page without `matchMedia` lets them play |

## 15. File-level inventory of `src/Browser/Avalonia.Browser` (question 10)

Phase key: 1 = MVP, 2 = input, 3 = services, 4 = late, – = not ported. Rust paths are relative to `src/Browser/FerroUI.Browser/`.

### C#

| Upstream file | Purpose | FerroUI counterpart | Phase |
|---|---|---|---|
| `Avalonia.Browser.csproj` | Project, native asset references, bun/esbuild targets | `Cargo.toml` + build script for `webapp` | 1 |
| `build/Avalonia.Browser.props` | `AvaloniaAllowWebGl2` default | Cargo feature / documented link flag | 1 |
| `build/Avalonia.Browser.targets` | emcc flags, exported runtime methods, static web assets with fingerprinting | `.cargo/config.toml` flags + `scripts/build-browser.sh`; no fingerprinting | 1 |
| `BrowserAppBuilder.cs` | Options, rendering-mode enum, `StartBrowserAppAsync`, `SetupBrowserAppAsync`, `UseBrowser` | `browser_app_builder.rs` (`BrowserPlatformOptions`, `BrowserRenderingMode`, `start_browser_app`, `setup_browser_app`, `use_browser`) | 1 |
| `BrowserSingleViewLifetime.cs` | Single-view lifetime | `browser_single_view_lifetime.rs` | 1 |
| `AvaloniaView.cs` | Host element to embeddable root, splash removal | `ferro_view.rs` | 1 |
| `WindowingPlatform.cs` | Service registration, thread detection, windowing platform that refuses windows | `windowing_platform.rs` (no thread detection) | 1 |
| `BrowserRuntimePlatform.cs` | Runtime info (mobile/desktop/TV), asset loader registration | `browser_runtime_platform.rs` | 1 |
| `BrowserTopLevelImpl.cs` | Top-level implementation, feature lookup, id map | `browser_top_level_impl.rs` | 1 |
| `BrowserSingleThreadedDispatcherImpl.cs` | Dispatcher implementation | `browser_single_threaded_dispatcher_impl.rs` | 1 |
| `BrowserInputHandler.cs` | Raw input event construction and dispatch | `browser_input_handler.rs` (no event grouper) | 1–2 |
| `BrowserMouseDevice.cs` | Mouse device with DOM pointer capture | `browser_mouse_device.rs` | 2 |
| `KeyInterop.cs` | DOM `code`/`key` to key tables | `key_interop.rs` | 2 |
| `Cursor.cs` | CSS cursor implementation and factory | `cursor.rs` | 2 |
| `BrowserTextInputMethod.cs` | Text input method over the hidden input | `browser_text_input_method.rs` | 2 |
| `BrowserInputPane.cs` | Virtual keyboard occlusion | `browser_input_pane.rs` | 3 |
| `BrowserPlatformSettings.cs` | Theme, contrast, language | `browser_platform_settings.rs` | 2–3 |
| `ClipboardImpl.cs` | Clipboard read/write | `clipboard_impl.rs` | 2–3 |
| `BrowserClipboardDataTransfer.cs` | Clipboard data transfer wrapper | `browser_clipboard_data_transfer.rs` | 3 |
| `BrowserClipboardDataTransferItem.cs` | Clipboard item wrapper | `browser_clipboard_data_transfer_item.rs` | 3 |
| `BrowserDragDataTransfer.cs` | Drag data transfer wrapper | `browser_drag_data_transfer.rs` | 3 |
| `BrowserDragDataTransferItem.cs` | Drag item wrapper | `browser_drag_data_transfer_item.rs` | 3 |
| `BrowserDataFormatHelper.cs` | Data format to MIME mapping | `browser_data_format_helper.rs` | 2 |
| `BrowserDataTransferHelper.cs` | Reading values from JS data items | `browser_data_transfer_helper.rs` | 3 |
| `BrowserScreens.cs` | Screens | `browser_screens.rs` (single-screen stub in 1) | 3 |
| `BrowserInsetsManager.cs` | Safe area, fullscreen | `browser_insets_manager.rs` | 3 |
| `BrowserSystemNavigationManager.cs` | Back request | `browser_system_navigation_manager.rs` | 3 |
| `BrowserActivatableLifetime.cs` | Visibility to activation | `browser_activatable_lifetime.rs` | 3 |
| `BrowserNativeControlHost.cs` | DOM native control host | `browser_native_control_host.rs` | 4 |
| `JSObjectControlHandle.cs` | Platform handle wrapping a JS object | `js_object_control_handle.rs` | 1 |
| `WinStubs.cs` | Icon loader stub | `win_stubs.rs` | 1 |
| `Interop/AvaloniaModule.cs` | Module import, asset paths, service-worker registration, mobile/TV detection | `interop/ferro_module.rs` (static imports; no async module loading) | 1 |
| `Interop/DomHelper.cs` | DOM imports, global event exports | `interop/dom_helper.rs` | 1 |
| `Interop/CanvasHelper.cs` | Surface create/destroy, size-changed export | `interop/canvas_helper.rs` | 1 |
| `Interop/TimerHelper.cs` | Animation frame import/export | `interop/timer_helper.rs` | 1 |
| `Interop/InputHelper.cs` | Input imports and exports, clipboard, IME element, capture | `interop/input_helper.rs` | 1–3 |
| `Interop/JsCallbackHelper.cs` | Restores the synchronisation context in callbacks | – (no equivalent concept; a re-entrancy guard on exports instead) | – |
| `Interop/GeneralHelpers.cs` | Reflective JS access | folded into `interop/` helpers | 2 |
| `Interop/NavigationHelper.cs` | Back handler, `window.open` | `interop/navigation_helper.rs` | 3 |
| `Interop/ScreenHelper.cs` | Screen imports | `interop/screen_helper.rs` | 3 |
| `Interop/NativeControlHostHelper.cs` | Native control host imports | `interop/native_control_host_helper.rs` | 4 |
| `Interop/StorageHelper.cs` | Storage imports | `interop/storage_helper.rs` | 3 |
| `Interop/StreamHelper.cs` | Stream imports | `interop/stream_helper.rs` | 3 |
| `Rendering/BrowserSurface.cs` | Surface base: size, scaling, compositor | `rendering/browser_surface.rs` | 1 |
| `Rendering/RenderTargetBrowserSurface.cs` | Surface with platform graphics and ready state | `rendering/render_target_browser_surface.rs` | 1 |
| `Rendering/WebRenderTarget.cs` | Render-target base and factory | `rendering/web_render_target.rs` | 1 |
| `Rendering/BrowserSoftwareRenderTarget.cs` | Framebuffer surface with blit | `rendering/browser_software_render_target.rs` | 1 |
| `Rendering/BrowserWebGlRenderTarget.cs` | GL surface and GL context over Emscripten GL | `rendering/browser_web_gl_render_target.rs` (Emscripten only) | 1 |
| `Rendering/BrowserRenderTimer.cs` | Render timer | `rendering/browser_render_timer.rs` | 1 |
| `Rendering/BrowserSharedRenderLoop.cs` | Shared render loop | `rendering/browser_shared_render_loop.rs` | 1 |
| `Rendering/RenderWorker.cs` | Render web worker (threaded mode) | `rendering/render_worker.rs` (written in stage B2.5 of `browser-render-worker.md`; started by the platform in a module built with threads since B2.6, through `BrowserSharedRenderLoop::start_render_thread`) | B2 |
| `Storage/BrowserStorageProvider.cs` | Storage provider, items, bookmarks | `storage/browser_storage_provider.rs` | 3 |
| `Storage/BlobReadableStream.cs` | Read stream over a Blob | `storage/blob_readable_stream.rs` | 3 |
| `Storage/WriteableStream.cs` | Write stream over a file handle | `storage/writeable_stream.rs` | 3 |
| `Storage/BrowserLauncher.cs` | Launcher | `storage/browser_launcher.rs` | 3 |
| `..\..\Shared\RawEventGrouping.cs` (linked) | Input grouping for threaded mode | – | – |

### TypeScript and web build

| Upstream file | Purpose | FerroUI counterpart (`webapp/`) | Phase |
|---|---|---|---|
| `webapp/package.json`, `bun.lock` | Dev dependencies, file-system polyfill | `package.json` + lock file | 1 |
| `webapp/build.js` | esbuild: three ESM bundles, minified, source maps | `build.js` | 1 |
| `webapp/tsconfig.json`, `.eslintrc.json` | Compiler and lint settings | same | 1 |
| `webapp/types/dotnet.d.ts` | .NET runtime typings | – | – |
| `modules/avalonia.ts` | Main entry | `modules/ferroui.ts` | 1 |
| `modules/avalonia/jsExports.ts` | Export resolution | `modules/ferroui/ferroExports.ts` | 1 |
| `modules/avalonia/dom.ts` | Host, canvas, global events | `modules/ferroui/dom.ts` | 1 |
| `modules/avalonia/timer.ts` | Animation frames | `modules/ferroui/timer.ts` | 1 |
| `modules/avalonia/singleThreadedDispatcher.ts` | Dispatcher scheduling | `modules/ferroui/singleThreadedDispatcher.ts` | 1 |
| `modules/avalonia/rendering/canvasSurface.ts` | Canvas surface | `modules/ferroui/rendering/canvasSurface.ts` | 1 |
| `modules/avalonia/rendering/resizeHandler.ts` | Resize observation | `modules/ferroui/rendering/resizeHandler.ts` | 1 |
| `modules/avalonia/rendering/renderingMode.ts` | Mode enum | `modules/ferroui/rendering/renderingMode.ts` | 1 |
| `modules/avalonia/rendering/webRenderTarget.ts` | Target base | `modules/ferroui/rendering/webRenderTarget.ts` | 1 |
| `modules/avalonia/rendering/webRenderTargetRegistry.ts` | Target registry, worker transfer | `modules/ferroui/rendering/webRenderTargetRegistry.ts` (no worker branch) | 1 |
| `modules/avalonia/rendering/softwareRenderTarget.ts` | 2D blit | `modules/ferroui/rendering/softwareRenderTarget.ts` | 1 |
| `modules/avalonia/rendering/webGlRenderTarget.ts` | WebGL context and Emscripten registration | `modules/ferroui/rendering/webGlRenderTarget.ts` | 1 |
| `modules/avalonia/input.ts` | Input, clipboard, IME helpers | `modules/ferroui/input.ts` | 1–3 |
| `modules/avalonia/caretHelper.ts` | Caret coordinates | `modules/ferroui/caretHelper.ts` | 2 |
| `modules/avalonia/caniuse.ts` | Capability and device detection | `modules/ferroui/caniuse.ts` | 1 |
| `modules/avalonia/generalHelpers.ts` | Reflective helpers | – | – |
| `modules/avalonia/screens.ts` | Screens | `modules/ferroui/screens.ts` | 3 |
| `modules/avalonia/navigationHelper.ts` | Back handler, open URI | `modules/ferroui/navigationHelper.ts` | 3 |
| `modules/avalonia/nativeControlHost.ts` | DOM attachments | `modules/ferroui/nativeControlHost.ts` | 4 |
| `modules/avalonia/stream.ts` | Stream helpers | `modules/ferroui/stream.ts` | 3 |
| `modules/storage.ts` | Storage entry | `modules/storage.ts` | 3 |
| `modules/storage/storageProvider.ts` | Pickers, bookmarks | `modules/storage/storageProvider.ts` | 3 |
| `modules/storage/storageItem.ts` | Storage item operations | `modules/storage/storageItem.ts` | 3 |
| `modules/storage/indexedDb.ts` | IndexedDB wrapper | `modules/storage/indexedDb.ts` | 3 |
| `modules/avalonia-sw.ts` | Service worker | `modules/ferroui-sw.ts` | 4 |

### Sample

| Upstream file | Purpose | FerroUI counterpart (`samples/ControlCatalog.Browser/`) | Phase |
|---|---|---|---|
| `Program.cs` | Entry: build app, parse options from the query string, start on `"out"` | `program.rs` (ported, with `PreferFileDialogPolyfill`) | 3 |
| `ControlCatalog.Browser.csproj` | WASM SDK project, threads off | `Cargo.toml` | 1 |
| `wwwroot/index.html`, `app.css`, `favicon.ico` | Host page with splash | `index.html`, `app.css`, `favicon.svg` (a neutral placeholder mark instead of the upstream logo) | 1 |
| `wwwroot/main.js` | Runtime bootstrap | `main.js` importing the generated module | 1 |
| `EmbedSample.Browser.cs`, `wwwroot/embed.js` | Native control host demo (iframe, DOM button) | `embed_sample_browser.rs`, `embed.js` | 4 |

## 16. State and handover (2026-10-05)

Done and in the repository: the toolchain spike (B0), core enablement (B1), the backend skeleton (B2), input (B3: pointer, wheel, keyboard, text input and IME, input pane, focus, cursors), services (B4: clipboard, drag and drop, screens, insets, system navigation, launcher), storage (B5) and the native control host with the service worker (B6). Also done: the ControlCatalog host (B7) and the Pages workflow (B8). In progress on a branch: the first size pass (B9a).

### Working on the browser platform from a fresh machine

```
scripts/browser/setup.sh                 # emsdk 6.0.10, Rust 1.99.0 + wasm32-unknown-emscripten, wasm-bindgen CLI (pins in the script and Cargo.toml)
source .tools/env.sh
scripts/build-browser.sh themed_view     # npm ci, type check, lint, bundle, release build, site in target/browser/themed_view
node scripts/browser/tests/themed_view.test.mjs                               # behaviour and key matrix, headless Chrome
scripts/build-browser.sh storage_view && node scripts/browser/tests/storage_view.test.mjs   # storage provider, headless Chrome
scripts/build-browser.sh control-catalog-browser
node scripts/browser/tests/control_catalog.test.mjs [--screenshot out.png]    # the ControlCatalog site: rendering, resize, drawer, navigation, click, typing
node scripts/browser/capture.mjs target/browser/themed_view out.png [--query "?RenderingMode=Software2D"] [--scale 2]
(cd src/Browser/FerroUI.Browser/webapp && npm run test:pixels)                # software blit, straight alpha
cargo test -p ferroui-browser            # desktop unit tests of the backend (no browser needed)
cargo check --locked --target wasm32-unknown-emscripten -p ferroui-browser --examples
```

The opt-in threaded build (`setup.sh --threads`, `build-browser.sh <application> --threads`, `thread_spawn.test.mjs`) and the site with both modules (`build-browser.sh <application> --both`, `site_loader.test.mjs`) are described in section 21; the commands above are not affected by them.

The opt-in threaded build (`setup.sh --threads`, `build-browser.sh <application> --threads`, `thread_spawn.test.mjs`) is described in section 21; the commands above are not affected by it. It is the one build that does not link the published Skia binaries as they are: its bindings shim is compiled on the machine (`scripts/browser/skia-threads-shim.sh`), and `node scripts/browser/wasm-features.mjs <archive or module>...` prints what the objects of an archive were compiled with.

`scripts/browser/harness.mjs` is the test library: it serves a site, drives Chrome or Chromium over the DevTools protocol (real mouse, wheel and key events), reads pixels and evaluates expressions. It finds the browser through `CHROME`, the usual install paths and Playwright's directories. The example exports `themedViewState()` (a line of `name=value` pairs) and the host page exposes the module as `globalThis.themedView`; the ControlCatalog host exports `catalogState()` and exposes `globalThis.controlCatalog`; give a new application the same kind of hook rather than testing through pixels alone.

Rules that keep the boundary sound (section 5): imports by `raw_module = "./ferroui.js"` with `js_namespace`/`js_name`, typed getters on `extern` types, flat exports `<Class>_<Method>` listed in `ferroExports.ts` (every name on both sides), no `js-sys`/`web-sys`/closures, synchronous answers. Before building for a new target or feature set run `cargo tree -e features` on `ferroui-skia`: an unpublished Skia feature combination silently starts a source build.

### Debug a browser build

An ordinary `--debug` build uses Cargo’s development profile and preserves function names for WebAssembly stack traces. The link omits DWARF from the served module to reduce the size of each development update. [Emscripten debugging levels](https://emscripten.org/docs/porting/Debugging.html#fast-edit-compile-with-minimal-debug-information)

Use `scripts/build-browser.sh <application> --debug-symbols` to build in Cargo's development profile and retain DWARF in the app's WebAssembly file. The selected binary or example gets full debug information. Its dependencies use the existing development build. Serve the site and attach VS Code with Microsoft's WebAssembly DWARF Debugging extension installed. The same option is available as `build.debugSymbols` in a managed FerroUI browser profile. [Run and Debug Browser App](../designer/vscode/runtime.md#debug-rust-code-in-a-browser-app) · [Emscripten debug symbols](https://emscripten.org/docs/porting/Debugging.html)

### Remaining stages

| Stage | Upstream files | What is known |
|---|---|---|
| B4 services (done) | `ClipboardImpl.cs`, `BrowserClipboardDataTransfer*.cs`, `BrowserDragDataTransfer*.cs`, `BrowserDataFormatHelper.cs`, `BrowserDataTransferHelper.cs`, `BrowserInsetsManager.cs`, `BrowserScreens.cs`, `BrowserSystemNavigationManager.cs`, `Storage/BrowserLauncher.cs`, `Interop/NavigationHelper.cs`, `Interop/ScreenHelper.cs`; `screens.ts`, `navigationHelper.ts`, the clipboard and drag functions of `input.ts` | Asynchronous calls complete through `interop/completion_helper.rs` and `completionHelper.ts` (section 14). The top-level offers the clipboard, the insets manager and the launcher; the platform registers the screens (`DomHelper_ScreensChanged` is back) and the system navigation manager. The paste-event fallback binds a read to the active keyboard paste and the original DOM input. Reads without a paste gesture or with a missing event settle as access denied. String payloads are captured during the event. The file data format and the storage files of a drop or paste came with B5 (see its row). The application prefix of custom formats is `application/frn-fmt.`. `scripts/browser/tests/themed_view.test.mjs` drives copy, cut and paste through a text box (also through the paste event), a denied read, a drop of text, the screen and the safe area, the detailed screens, the launcher and the back navigation |
| B5 storage (done) | `Storage/BrowserStorageProvider.cs`, `BlobReadableStream.cs`, `WriteableStream.cs`, `Interop/StorageHelper.cs`, `Interop/StreamHelper.cs`; `storage.ts`, `storage/*.ts`, `stream.ts` | Done (merged). `storage.js` is a second esbuild entry, imported on first use by `importStorage` of `ferroui.ts` and reached from Rust through `StorageModule.module`; the polyfill is pinned to `d43ad84` (NOTICE). Asynchronous imports return their promise, awaited with `await_promise` of `interop/completion_helper.rs` (B4), the one completion mechanism of the boundary. The sync `Read`/`Write` of the contracts are bridged as section 14 says; `StorageItem.isSameEntry` (not upstream) matches a pending close to its file. `IStorageItem::as_any` lets the provider recognise its items (start locations, move). `scripts/browser/tests/storage_view.test.mjs` (16 checks) stubs the pickers with origin-private handles, drops a file on the view and drives the polyfill's file input and download. The file seams of B4 are closed: the core has the file data format (`DataFormat::file`, `try_get_file(s)` of the data transfers), the page format `Files` maps to it, `input.ts` wraps a `File` into a storage item and a file value is a `JsStorageFile`, and the drag handler imports the storage module. The service worker for polyfill saves came with B6 (see its row). Errors of operations whose contract has no error channel become `None` or `()` (section 14) |
| B6 native control host, service worker (done) | `BrowserNativeControlHost.cs`, `Interop/NativeControlHostHelper.cs`, `nativeControlHost.ts`, `avalonia-sw.ts` with its registration (`Interop/AvaloniaModule.cs`, `registerServiceWorker` of `avalonia.ts`, `WindowingPlatform.Register`), `EmbedSample.Browser.cs` and `wwwroot/embed.js` | `browser_native_control_host.rs` and `interop/native_control_host_helper.rs` over `ferroui/nativeControlHost.ts` (1:1); the top-level offers the host as its `INativeControlHostImpl` feature, over the `nativeHost` element of `createFerroHost`. The service worker is `webapp/modules/ferroui-sw.ts` (1:1), a third esbuild entry, copied by `scripts/build-browser.sh` to the root of the site and registered by `BrowserWindowingPlatform::register` when `register_ferro_service_worker` is set (scope `ferro_service_worker_scope`). The catalog host sets `EmbedSampleWeb` (`samples/ControlCatalog.Browser/embed_sample_browser.rs`) as the implementation of `EmbedSample` after setup, as `Program.cs` does. Tests: `themed_view.test.mjs` attaches, resizes, moves, hides, shows, detaches and re-attaches a native control through `themedViewNativeHost` and reads the element in the DOM; `storage_view.test.mjs` checks that no worker is registered by default (the polyfill saves through a blob link) and that with `?RegisterServiceWorker=true` the worker is active at the root and serves the polyfill's download; `control_catalog.test.mjs` opens the Native Embed page, clicks the button of `embed.js` with real pointer events and hides a sample with its check box. Two upstream defects were fixed on the way (section 14): the service worker never asked for the first chunk, so a save through it never started, and the pointer handlers of the view took the events of native controls, so a native button never got its click. Not done: keyboard events of a focused native control still reach the handlers of the view, as upstream |
| B9b cross-browser | - | Only Chrome 154 (headless, ANGLE on Metal) has run anything. Unverified: Firefox, Safari/WebKit, mobile, WebGL1, the `failIfMajorPerformanceCaveat` fallback to the software path, `ResizeObserver` without `devicePixelContentBoxSize` (Safari), `scheduler.postTask` fallbacks, IME on real input methods, touch and pen hardware. The harness speaks the Chrome DevTools protocol only |

Known gaps inside the finished stages are listed in the stage READMEs of the deliveries and in section 14; the largest are dropped and pasted files (they wait for the storage of B5), and that nothing but headless Chrome has been driven.

## 17. Sources

- rust-skia README (Emscripten support, prebuilt targets): https://github.com/rust-skia/rust-skia
- skia-safe on crates.io (0.153.3, 2026-09-04): https://crates.io/crates/skia-safe
- harfbuzz-sys on crates.io (0.8.0) and build script: https://crates.io/crates/harfbuzz-sys, https://github.com/servo/rust-harfbuzz
- wasm-bindgen guide, Emscripten target: https://wasm-bindgen.github.io/wasm-bindgen/reference/emscripten.html
- wgpu Emscripten issue and PR: https://github.com/gfx-rs/wgpu/issues/10274, https://github.com/gfx-rs/wgpu/pull/10515
- Vello README: https://github.com/linebender/vello
- HarfRust releases; rustybuzz archival: https://github.com/harfbuzz/harfrust/releases, https://github.com/harfbuzz/rustybuzz
- Local Font Access API: https://developer.mozilla.org/en-US/docs/Web/API/Local_Font_Access_API
- WebGPU overview: https://developer.chrome.com/docs/web-platform/webgpu/overview

## 18. Module size (2026-10-05, measured again 2026-10-06)

The ControlCatalog site is published only while its WebAssembly module is within a gzip budget, 12 MB when this section was written, 14 MB since the themes load from compiled markup (stage E4 of the XAML compiler: the catalog module is then 43.85 MB raw and 11.42 MB with gzip, against 31.87 MB and 9.45 MB below), and 16 MB since the catalog carries the WinUI 3 theme as its first theme (2026-10-17: the module without threads 14.94 MB with gzip, the one with threads 14.90 MB; every deploy from the merge of the theme on was refused at 14 MB, so the published site stayed at the build before it), 17 MB from 2026-10-31 (the rich text controls took the module without threads to about 16.3 MB; 16.81 MB at its largest, on 2026-11-03), and 16 MB again since 2026-11-18, when the size work of 0.5 had brought the modules to 13.87 MB and 13.81 MB with gzip (#441; "Size since the WinUI theme" below). This section records what the modules are made of, what was changed to bring them down, and what each change saved. Everything here is **[M]**: measured on Linux with Rust 1.90.0, Emscripten 6.0.10 and wasm-bindgen 0.2.129. Sizes are in MB of 1,000,000 bytes; gzip is level 9 of Node's zlib, as `scripts/browser/module-sizes.mjs` of the Pages budget computes it (GitHub Pages compresses with gzip); the attribution tables use Python's zlib, which differs by less than 1 %. How it was measured: sizes of the files of a site with `scripts/browser/module-sizes.mjs`; the attribution with `scripts/browser/wasm-size-report.py`; start-up with `scripts/browser/first-frame.mjs` (headless Chromium 141 with WebGL on SwiftShader, local server, 4-core container, five loads per rendering mode with a fresh browser profile each; the figure is the time from navigation to the first frame on screen, WebGL2 / Software2D); behaviour with the tests of `scripts/browser/tests/`, which drive the page through `scripts/browser/harness.mjs`. The step-by-step measurements of 2026-10-05 were taken with the end-to-end test of the catalog host as it was then (the time from navigation until the splash screen closed and the view had its canvas, two loads per mode) and with a first-frame CPU profile; they are comparable with each other, not with the figures of 2026-10-06, which come from a different container.

### What the module is made of

`scripts/browser/wasm-size-report.py` attributes a module: section sizes, embedded files in the data section, and, for a module linked with its name section (`-C link-arg=--profiling-funcs`), the code by origin and by generic family. The `themed_view` example before this pass (release profile: thin LTO, 4 code generation units, opt-level 3; 49.41 MB, 10.46 MB gzip):

| Part | MB | MB gzip (alone) |
|---|---:|---:|
| Code section | 44.07 | 8.35 |
| of which Rust `ferroui_base` (property system, bindings, value type registry, metadata) | 24.48 | 2.61 |
| of which Rust `core` (closures `FnOnce::call_once`, iterators, formatting) | 4.96 | 1.29 |
| of which Rust `ferroui_controls` | 3.60 | 0.81 |
| of which drop glue (`drop_in_place`) of all types | 1.85 | 0.15 |
| of which XAML pipeline (`ferroui_markup_xaml_loader`, `xamlx`, `ferroui_markup_xaml`, `roxmltree`) | 2.50 | 0.60 |
| of which Skia (Ganesh, raster, SkSL, FreeType) | 3.17 | 1.20 |
| of which HarfBuzz | 0.50 | 0.15 |
| of which image codecs and zlib (libjpeg-turbo, libpng, wuffs) | 0.32 | 0.09 |
| of which C and C++ runtime (libc, libc++, Emscripten) and other C | 1.07 | 0.36 |
| Data section | 4.99 | 1.77 |
| of which the six Inter fonts | 1.88 | 0.92 |
| of which embedded theme markup (Fluent) | 0.71 | 0.11 |
| of which other constant data (strings, tables, panic locations, vtables) | 2.40 | 0.74 |
| Element section (function table) | 0.26 | 0.21 |

The "alone" column compresses the bytes of one row by themselves, so the rows do not add up to the gzip size of the section; it shows how much of a row is repetition.

Largest generic families (release profile; instances, MB raw):

| Family | Instances | MB | MB gzip (alone) |
|---|---:|---:|---:|
| closures `FnOnce::call_once` (value type registry conversions, markup metadata tables, class vtables) | 12,566 | 3.53 | 0.96 |
| `drop_in_place<_>` | 4,437 | 1.85 | 0.15 |
| `ValueTypes::register_object<T>` | 348 | 1.85 | 0.06 |
| `BindingEntry<T>::set_value` | 257 | 1.01 | 0.11 |
| typed observers `on_next` | 1,827 | 0.87 | 0.06 |
| `StyledProperty<T>::from_untyped` | 257 | 0.75 | 0.07 |
| `route_bind` of `StyledProperty<T>` / `DirectProperty<T>` | 316 | 0.73 | 0.03 |
| `markup_types::register_value_types` of `ferroui_base` (one function: the generated by-name value type table) | 1 | 0.73 | 0.03 |
| `MarkupArguments::next<T>` | 302 | 0.72 | 0.05 |
| `register_class::init` (class registration, metadata) | 342 | 0.51 | 0.10 |

What the measurement says:

- **Monomorphised framework code is the raw size, but not the gzip size.** The property system is instantiated per value type (257 `StyledProperty<T>` routes, 348 handle types in the value type registry); each instance is a near copy of the others, so a family of 1.85 MB compresses to 0.06 MB. Outlining generic code therefore shrinks the raw module (download after decompression, compile time and memory of the browser) much more than the gzip transfer.
- **The by-name metadata tables** (the value type registry with its conversion closures, the markup type tables and argument readers, class and property registration: 6.7 MB raw of code in the release build) are needed by both measured applications: `themed_view` and the catalog load their theme and page markup through the run-time XAML loader, which looks every type and member up by name. Gating them behind the loader saves nothing for these applications; it pays off once markup is compiled ahead of time (`xaml.md`) and an application no longer calls the crate-wide `register_types()`.
- **Skia is 3.2 MB raw, 1.2 MB gzip**, and the linker already drops what the framework does not reference: no code of the PDF or SVG back ends is in the module; the JPEG and PNG encoders (0.13 MB) are, because bitmaps can be saved. Its feature set per target is fixed by the published binaries (section 3); a different feature set means a source build of Skia, which the project does not do.
- **No ICU or similar data is linked.** The Unicode property tables of the text formatting code are the framework's own (`ferroui_base::media::text_formatting::unicode`, generated by `scripts/convert-unicode-tries.py`) and are part of the "other constant data" row.
- **Panics and formatting** are small: the code of `core::fmt` and `alloc::fmt` is 0.08 MB raw and the panic machinery less than 0.01 MB; panic messages and locations are part of the 2.4 MB of other constant data. The cost of unwinding is elsewhere (next item).
- **Exceptions cost speed, not only size.** Rust on the Emscripten target with the pinned toolchain unwinds with JavaScript exceptions: every call that may unwind goes through an `invoke_*` function in JavaScript. A CPU profile of the start-up of `themed_view` at opt-level "z" without the change below spent 6.6 s in `WebAssembly.Table.get`, 2.1 s in the table lookup function, 2.4 s in wasm-to-JavaScript transitions and 1.6 s in JavaScript-to-wasm transitions, against 6.4 s in WebAssembly code. WebAssembly exception handling for Rust on this target is an unstable option of rustc (`-Z emscripten-wasm-eh`) that the pinned stable toolchain does not offer; it was not tried. (Since 2026-10-06 the browser build unwinds with WebAssembly exceptions, section 3.)

### Changes

| Change | Where |
|---|---|
| Type-independent parts of generic functions compiled once: value type registry insertions, binding notification errors, markup value conversion, property registry, the error paths of the typed property routes. These are the patches of the desktop size pass (`desktop-performance.md`), which landed on `main` with it; the step-by-step measurements below include them as a step, the measurements of 2026-10-06 have them on both sides | `ferroui-base` (desktop size pass) |
| Profile `browser`: `lto = "fat"` (thin LTO since stage E4 of the XAML compiler, see "Build memory" below), `codegen-units = 1`, `opt-level = "z"`, with `opt-level = 3` for `xamlx`, `ferroui-markup-xaml-loader`, `ferroui-markup-xaml`, `ferroui-markup` and `roxmltree` (and `opt-level = "s"` for `ferroui-base` and `ferroui-controls` since 2026-10-07, see "Run-time speed of the framework crates" below); `scripts/build-browser.sh` builds with it. rustc passes the optimisation level to `em++`, which runs `wasm-opt -Oz` on the linked module; the module has no name section and no debug information, as before | `Cargo.toml`, `scripts/build-browser.sh` |
| The function table lookup with its cache (`wasm_table_mirror.js`, linked with `--js-library`): Emscripten leaves the cache out of `-Os` and `-Oz` links, and every `invoke_*` looks its callee up. The library applies only to those links (`#if SHRINK_LEVEL > 0`): the dev profile keeps the runtime's own cache with its assertion. It is written against the runtime of the pinned Emscripten 6.0.10, in which the table entries are written only through `setWasmTableEntry` (replaced as well) and the table only grows for dynamic linking, which is not used. **Removed 2026-10-06**: with WebAssembly exceptions (section 3) the module has no `invoke_*` function and its script no longer looks the table up | `src/Browser/FerroUI.Browser/emscripten/`, `.cargo/config.toml` |
| `-sENVIRONMENT=web`: the script of the module is linked for web pages only | `.cargo/config.toml` |
| Assets next to the module: a build script can leave files for the site in `$OUT_DIR/browser-site/`, which `scripts/build-browser.sh` copies into the site. The feature `separate-assets` of `control-catalog` copies its pictures and fonts (everything but the markup documents) there as plain files, one per asset under `assets/ControlCatalog/`, instead of embedding them; the browser host enables it, its page fetches the files the start-up needs while the module compiles, and registers each with the existing `register_assets` of the asset registry (section 14, row `ControlCatalog.Browser` host; until 2026-10-07 the assets were packed into asset bundles, which are removed) | `control-catalog`, the catalog host |

### Before and after on `main` of 2026-10-06

Measured after the pass was rebased onto `main` at `18155e5`, which carries the catalog host (`samples/ControlCatalog.Browser`), the storage, services and dialogs of the browser backend, and the desktop size pass: the outlining patches, and a release profile with fat LTO in one code generation unit at opt-level 3. "Before" is `main` built with that release profile; "after" is this pass: the `browser` profile, and the catalog host with the feature `separate-assets` fetching `control-catalog.assets`. First frame: median and range of five loads with `first-frame.mjs`, WebGL2 / Software2D; for `themed_view` the medians of three such rounds.

| Module | Before MB | Before MB gzip | After MB | After MB gzip | First frame before (s) | First frame after (s) |
|---|---:|---:|---:|---:|---:|---:|
| `themed_view.wasm` | 41.02 | 9.85 | **25.89** | **8.25** | 9.05 to 9.07 / 8.06 to 9.31 | 9.70 to 10.00 / 9.11 to 9.50 |
| `control_catalog_browser.wasm` | 75.29 | 31.63 | **31.87** | **9.45** | 14.9 (13.5 to 16.0) / 13.3 (12.4 to 14.8) | 14.6 (14.2 to 15.7) / 14.2 (13.6 to 15.2) |
| `control-catalog.assets` (new, next to the module) | | | 23.54 | 20.18 | | |
| script of the module (`control-catalog-browser.js`) | 0.22 | 0.04 | 0.22 | 0.04 | | |
| the catalog site as a whole (without source maps) | 75.57 | 31.70 | 55.69 | 29.69 | | |

The catalog module is within the 12 MB budget with 2.55 MB to spare; on this base the `browser` profile takes 15.13 MB raw and 1.60 MB gzip off `themed_view`; of the 22.18 MB gzip the catalog module loses, 20.18 MB move into the asset bundle and about 2.0 MB come from the profile. Against this baseline the first frame of `themed_view` is 0.7 to 0.9 s (8 to 10 %) later: the release profile now has the same fat LTO and one code generation unit, so opt-level "z" outside the XAML pipeline is what remains, and the run-time loader also calls into the property system and the controls. The catalog differs by -0.3 s and +0.9 s, within the spread of its loads. The behaviour tests (`themed_view.test.mjs`, 26 checks; `control_catalog.test.mjs`, 7 checks, including that no file of the site, the bundle included, carries a brand asset that `PlaceholderAssets` replaces) pass on both builds.

### Step by step (`themed_view`, `main` of 2026-10-05)

The contribution of each change was measured on the earlier base (`main` at `58ad3cf`), one build per step:

| Build | MB | MB gzip | Start-up (s) |
|---|---:|---:|---:|
| Before: release profile (thin LTO, 4 units, opt-level 3) | 49.41 | 10.46 | 7.7 to 8.6 / 6.8 to 7.4 |
| Outlining patches, release profile | 44.47 | 10.05 | 7.8 to 8.2 / 6.5 to 7.3 |
| Outlining, fat LTO, 1 unit, opt-level "s" everywhere | 33.74 | 8.41 | 11.5 / 9.9 to 10.3 |
| Outlining, fat LTO, 1 unit, opt-level "z" everywhere | 26.21 | 7.79 | 15.6 to 17.0 / 15.3 to 16.2 |
| the same with the table lookup cache (patched into the script of the module by hand for the measurement) | 26.21 | 7.79 | 11.9 / 10.7 to 11.0 |
| Profile `browser` (opt-level 3 for the XAML pipeline) with the table lookup cache | 24.98 | 7.94 | 7.6 to 7.8 / 6.8 to 7.0 |

What each change saved on this module: the outlining patches 4.94 MB raw and 0.41 MB gzip; the size profile a further 19.49 MB raw and 2.11 MB gzip (keeping the XAML pipeline at opt-level 3 costs 0.15 MB gzip of that and saves 1.23 MB raw); the table lookup cache nothing in size (about 150 bytes of script) and 3.5 to 5 s of start-up at opt-level "z". `-sENVIRONMENT=web` (taken over from an earlier attempt at this pass) changes only the script of the module (about 2 kB less). The rendered pixels are the same in every configuration (the colour counts of the end-to-end test are identical).

### Step by step (ControlCatalog, `main` of 2026-10-05)

| Build | Module MB | Module MB gzip | Other files of the site, MB gzip | Start-up (s) |
|---|---:|---:|---:|---:|
| Before: `browser-catalog` with `main` merged, release profile, assets embedded | 85.83 | 32.39 | 0.05 | 11.8 / 10.6 |
| This pass merged, profile `browser`, assets embedded | 54.44 | 29.34 | 0.05 | not measured |
| This pass merged, profile `browser`, pictures and fonts in `control-catalog.assets` | 30.98 | 9.15 | 20.23 (the bundle: 23.54 MB raw, 20.18 MB gzip) | 11.3 to 11.5 / 10.5 |

What each change saved on this module: the outlining patches and the size profile together 31.39 MB raw and 3.05 MB gzip; the asset bundle moves 23.46 MB raw and 20.19 MB gzip out of the module into a file of its own.

The site as a whole is still 29.7 MB with gzip (32.9 MB before, on `main` of 2026-10-06): the pictures (JPEG, already compressed) and fonts of the sample are 20.2 MB of it, and the bundle moves them out of the module without making them smaller. The page fetches the bundle while the module is compiled, so the start-up did not get longer; the application starts when both are there. The screenshots of the main view before and after are the same, except in the banner picture of the home page, whose pixels differ by up to 6 levels between two runs of the same build.

### Trade-offs

- **Start-up**: against the release profile of `main` of 2026-10-06 (fat LTO, one unit, opt-level 3) the first frame of `themed_view` is 0.7 to 0.9 s (8 to 10 %) later, the catalog's within noise. Against the earlier release profile (thin LTO, four units) no difference was measurable. Opt-level "z" for the whole module doubled the start-up of `themed_view` (7.5 s to 16 s); the table lookup cache and opt-level 3 for the XAML pipeline crates bring most of it back. Opt-level "s" was not adopted: it is larger than "z" and, without the remedies, also slower to start.
- **Run-time speed** after start-up is not measured (no browser benchmark of layout and rendering exists). Code outside the XAML pipeline runs at opt-level "z", which inlines less than the release profile; the desktop measurements (`desktop-performance.md`) put the CPU cost of opt-level "s" at about 19 %.
- **Build time**: fat LTO in one code generation unit serialises code generation (the profile has thin LTO since the themes load from compiled markup; see "Build memory"). Full builds of `themed_view` with the `browser` profile took 11.5 to 17.7 minutes in this container (4 cores), a full build of the catalog 15 minutes, a rebuild of the catalog crate and its link 10 minutes; the release profile used on the desktop is unchanged.
- **Memory of the page**: each asset file the page fetches is copied once into the module memory (24 MB for the catalog once all are fetched; until 2026-10-07 an asset bundle) and stays registered for the life of the page, as embedded assets would.

### Build memory (2026-10-06)

Stage E4 of the XAML compiler added the compiled theme markup (`compiled_xaml.rs` of `ferroui-themes-fluent`, 9.1 MB of Rust, and `ferroui-themes-simple`, 4.9 MB). With fat LTO the release build of the catalog module no longer fitted in the 16 GB of a GitHub runner: it needed about 15.5 GB with swap, and was killed at 13.9 GB in a 15 GB container without swap. **[M]**, measured as the peak resident memory of the build's process tree, sampled every 0.5 s, in a 4-core container. The figures are for the whole catalog build, from a clean state for the workspace crates.

Where the memory went, with fat LTO:

- With LTO, cargo builds the dependencies with `-C linker-plugin-lto`, so their rlibs carry only bitcode. All the machine code of the program is generated in the rustc process of the final crate (`control_catalog_browser`), in one LLVM module. Its memory rose steadily from 5.5 GB to 13 GB over four minutes of code generation, the IR of the whole program plus the generated code collected for the one object file. That rustc process holds the peak. The rustc processes of the crates themselves stay under 4.5 GB: `ferroui-controls` 4.5 GB, `ferroui-base` 2.9 GB, `ferroui-themes-fluent` 1.9 GB, `ferroui-themes-simple` 1.2 GB.
- On top of that come the large generated functions. `ferroui-themes-fluent` compiled by itself to a WebAssembly object takes 6.1 GB and 7 minutes, against 1.9 GB as bitcode. About 3 minutes of that is `populate_fluenttheme_xaml`: 1,371 deferred resources in one function, whose code generation (WebAssembly Fix Irreducible Control Flow, Register and CFG Stackify) adds several GB for as long as it runs. The shape of the generated code is a matter for the emitter; the profile does not depend on it.
- Linking happens after rustc exits, so its peaks do not add up with rustc's: `wasm-ld` 0.8 GB, `wasm-bindgen` (run by `emcc` for `-sWASM_BINDGEN`) 4.2 to 5.9 GB, `wasm-opt` 1.6 to 1.8 GB, `wasm-metadce` 0.9 GB.
- No debug information is generated. The profile has `debug = 0`, cargo passes `-C strip=debuginfo`, and rustc then passes `-g0` to `em++`. `debug`/`strip` settings change nothing here.

The catalog module with each setting of the `browser` profile (opt-level "z", the XAML crates at 3, everything else unchanged):

| `lto`, `codegen-units` | Peak memory of the build | Wall time | Module MB | Module MB gzip |
|---|---:|---:|---:|---:|
| fat, 1 (before) | over 13.9 GB, killed (about 15.5 GB with swap) | — | 43.85 | 11.42 |
| thin, 16 (the default) | 6.2 GB | 14.2 min | 47.60 | 12.28 |
| **thin, 1 (adopted)** | **8.0 GB** (final rustc 6.4 GB) | 17.0 min | 44.63 | 11.58 |

Thin LTO keeps one module per code generation unit, generates their code separately (four at a time on four cores) and writes one object each, so no single module holds the whole program. Fat LTO merges everything into one module however the crates are split, so `codegen-units` or `opt-level` for the theme crates do not change its code generation. With one unit per crate, thin LTO costs 0.78 MB raw and 0.16 MB gzip (1.4 %) against fat LTO and leaves 2.4 MB of the 14 MB Pages budget. Sixteen units save 1.8 GB more but cost 0.86 MB gzip. The peak of 8.0 GB is reached while `ferroui-controls` and other crates compile in parallel, which leaves about 8 GB of headroom on a 16 GB runner. `themed_view` with the same profile peaks at 6.1 GB (34.34 MB, 9.64 MB gzip). Both sites pass their browser tests (`control_catalog.test.mjs`, 8 checks; `themed_view.test.mjs`, 28 checks). The desktop `release` profile keeps fat LTO.

### Run-time speed of the framework crates (2026-10-07)

A trace of the published site while the TableView page was scrolled by its scroll bar showed tasks of 20 to 34 ms, one per pointer event, all of it inside the module: a jump of the offset by a viewport re-realises every visible row. The work is that of the upstream design, which the port follows statement by statement: `VirtualizingStackPanel` clears a recycled row and removes it from the panel (the logical and the visual tree, with the inherited values and the styles that follow), and prepares and adds it again for its new item; `TableView` clears the column of every cell of a cleared row, which empties the content presenter of the cell, and sets it again, which builds a new text block that is styled, measured and shaped. None of that is changed.

The profile of the same scrolling with the names of the functions (`scripts/browser/scroll-profile.mjs` on a module linked with `--profiling-funcs`) is flat: no function has more than 3 % of the time, the measure pass of the virtualizing panel has 45 % (re-attaching rows 12 %, clearing cells 8 %, measuring rows with new text blocks 14 %), the compositor and Skia 25 %. A flat profile of small functions is what `opt-level = "z"` produces, since it inlines next to nothing, so the level of the crates that run this code was measured:

| `browser` profile | Module MB | Module MB gzip | Scrolling, ms of processor time | Change |
|---|---:|---:|---:|---:|
| as before: "z", level 3 for the markup crates | 33.30 | 10.10 | 612 | |
| **`ferroui-base` and `ferroui-controls` at "s"** | **36.34** | **10.86** | **492** | **-20 %** |
| `ferroui-base` and `ferroui-controls` at 3 | 43.06 | 11.39 | 435 | -17 % |
| every crate at 3 | 60.02 | 12.62 | 412 | -26 % |

Scrolling is `scripts/browser/scroll-profile.mjs`: 60 wheel events of 120 pixels on the TableView page, 30 down and 30 up, headless Chrome 154 with WebGL on SwiftShader, Apple M3 Pro, the machine shared with other work; the first two rows are medians of five runs of the sites as `scripts/build-browser.sh` writes them, measured alternately, the last two medians of four runs of modules linked with their name section against 527 and 557 ms for the module as before linked the same way (their sizes are without the name section; gzip is level 9 of Python's zlib). The time to the first frame is unchanged (2.85 s against 2.91 s, medians of five loads). The module stays within the gzip budget of the Pages workflow (14 MB).

Level "s" for the two crates is what the profile has now: most of what level 3 gives for a third of its growth with gzip. Level 3 everywhere is the upper bound of what the build settings can give, about a quarter; what is left is the cost of the work itself.

### Size since the WinUI theme (2026-11-18, #441)

The module of the catalog without threads, as the Pages workflow measured it before each deploy
(`module-sizes.mjs`, gzip -9 of Node's zlib; the run of `pages.yml` in parentheses). The budget
went to 17 MB on 2026-10-31 and back to 16 MB with #441.

| `main` at | Raw | gzip | Brotli | What changed |
|---|---:|---:|---:|---|
| 7cb3eea09, 2026-10-30 (41071664115) | | 15.86 MB | | the last deploy within 16 MB (figure of #441) |
| 6a5cd95bf, 2026-11-01 (41303798376) | 58.38 MB | 16.55 MB | 10.17 MB | the rich text controls, LiveCharts2 |
| 00ce74acc, 2026-11-03 (41600286347) | 59.26 MB | 16.81 MB | 10.33 MB | the largest module |
| 53c16bf13, 2026-11-06 (42175089252) | 53.86 MB | 16.65 MB | 10.39 MB | property core (#571) and the merges before it |
| 5779caf32, 2026-11-06 (42293399787) | 51.34 MB | 16.23 MB | 10.24 MB | handle conversions derived, class vtables constant (#584, #587) |
| 0c0ea2a72, 2026-11-07 (42408421940) | 47.92 MB | 15.98 MB | 10.51 MB | theme trimming and its roots (#596 to #616), after a spike to 29.51 MB on be6f642af |
| acadf51ed, 2026-11-08 (42433989501) | 39.46 MB | 13.78 MB | 9.17 MB | `panic = "abort"` in `release` and so in `browser` (#627) |
| 6e8907d00, 2026-11-08 (42463195794) | 39.15 MB | 13.69 MB | 9.12 MB | registrations rooted on demand (#635) |
| 87c21343c, 2026-11-18 (44297405816) | 39.63 MB | 13.87 MB | 9.25 MB | ten days of features: +0.48 MB raw, +0.18 MB gzip |

The module with threads follows within 0.1 MB (13.81 MB on 87c21343c). The step that took most
off the transfer is the end of unwinding: without landing pads and their cleanup code the module
lost 8.5 MB raw and 2.2 MB with gzip. What the module is made of now is in the next section.

### What the module is made of (2026-11-18, #441)

Run 44320313956 of `browser.yml` with the input `size-report`, on `main` at eb4bfd6b5 with the
tooling of #441: the published module is 39.65 MB raw, 13.88 MB with gzip -9 and 9.26 MB with
Brotli -11 (`module-sizes.mjs` on the site of the run). The attribution is of the same build
linked again with its function names (`--profiling-funcs`, no change of code) and the link map of
wasm-ld, by `wasm-size-report.py --map` on the artifact of the run; its gzip columns are Python's
zlib, and "saved" is how much smaller the gzip of the whole code section is without the row.

| Section of the module | MB | MB gzip |
|---|---:|---:|
| code | 30.70 | 9.24 |
| data (constants and embedded files) | 8.50 | 3.43 |
| function table (element section) | 0.30 | 0.24 |

Code by origin (the crate of the name of a function; a generic function instantiated for a type of
another crate counts for the crate that defines it):

| Origin | MB | MB gzip (alone) | MB gzip saved |
|---|---:|---:|---:|
| `ferroui_base` | 9.63 | 2.51 | 2.52 |
| `control_catalog` (the compiled pages and the code of the sample) | 4.56 | 1.15 | 1.15 |
| Skia with FreeType (C++) | 3.37 | 1.27 | 1.28 |
| `ferroui_controls` | 3.08 | 1.11 | 1.13 |
| `ferroui_themes_winui` | 1.28 | 0.31 | 0.31 |
| `core`, `alloc`, `std`, `hashbrown` | 1.46 | 0.45 | 0.48 |
| `ferroui_treedatagrid_core`, `ferroui_controls_treedatagrid`, `treedatagrid_demo` | 1.25 | 0.31 | 0.32 |
| `ferroui_markup_xaml` (the runtime library of compiled markup) | 0.55 | 0.13 | 0.15 |
| `ferroboard_core`, `ferroboard_core_ferro`, `ferroboard_controls` | 0.83 | 0.27 | 0.28 |
| `ferroui_controls_color_picker` | 0.37 | 0.09 | 0.09 |
| HarfBuzz, the image codecs of Skia and zlib, the C and C++ runtime | 0.79 | 0.27 | 0.28 |

The largest mechanisms: closures (`FnOnce::call_once`, 14,424 functions, 5.60 MB, 1.45 MB saved
with gzip), of which the 203 build closures of the compiled pages of the catalog are 3.29 MB
(0.79 MB with gzip alone), the type and markup metadata closures 0.49 MB and the class vtables
0.29 MB; the deferred control themes of the WinUI theme 1.03 MB; drop glue 0.45 MB; the property
code per value type (`set_and_raise_core`, `update_source`, the routes of `StyledProperty<T>`,
`any_value_*`) a few tenths of a MB per family, as in `binary-size.md`, section 5.5.

Constant data by crate, from the link map (8.90 MB, sizes of the link before wasm-opt):

| Origin | MB | What |
|---|---:|---|
| `ferroui_fonts_inter` | 1.88 | the six Inter fonts (0.93 MB with gzip), the default family of the browser |
| `ferroboard_core` | 1.51 | the 206 resources of the keyboard: JSON layouts (0.60 MB, 0.05 MB with gzip) and gzip files, the English dictionary and the emoji lists of seven languages (0.63 MB, incompressible) |
| `control_catalog` | 0.84 | strings and tables of the pages |
| `ferroui_base` | 0.78 | the Unicode tries of text formatting (0.29 MB), strings, tables |
| `ferroui_themes_winui` | 0.75 | the rows of the compiled theme |
| `ferroui_controls` | 0.65 | strings and tables |
| `ferroui_livecharts`, `ferroui_dialogs` | 0.37 | the world map of the GeoMap page (0.18 MB) and the font of the About dialog (0.17 MB) |

What else the attribution found, each measured as the gzip of the code section without it:

| Candidate | MB raw | MB gzip saved | Why it is not changed here |
|---|---:|---:|---|
| The Inter fonts as files of the site, fetched with the start-up files as the catalog's own fonts are | 1.88 | 0.93 | Moves bytes out of the module without making the site smaller; needs a start-up file list in the script of the platform for a crate other than the application |
| The gzip resources of the keyboard fetched on demand | 0.63 | 0.63 | A change of how FerroBoard loads its resources |
| The Simple theme of the colour picker (`ferroui_controls_color_picker::compiled_xaml::*simple*`), which the catalog does not use | 0.16 | 0.04 | Its document is public, and the loader table of the crate answers its URI, which keeps it linked (`xaml-themes.md`, section 4.1); a document loaded at run time can include it by URI (the tests of the catalog do) |
| `image`, `png`, `fdeflate` and `miniz_oxide` 0.8, a second PNG decoder for the bundled QR image of the QR page | 0.08 | 0.04 | Small; the framework's decoder needs the render interface on the thread of the page and in the unit test of the sample |
| `ferroui-markup-xaml` at `opt-level = "s"` instead of 3 | at most 0.55 | at most 0.15 for the whole crate | It runs at the construction of the theme and of every page |
| `unicode-normalization` replaced by the NFKD of `icu_normalizer`, which `url` already links | 0.10 | less than 0.05 | Small; the NFKD data of ICU would be added |

The `browser` profile already has every cold crate at `opt-level = "z"`: only the property system
and the controls (`"s"`, scrolling) and the markup crates (3, start-up) are faster.

### Not done, and why

- `panic = "abort"`: the framework relies on unwinding (`catch_unwind` in the render loop and the dispatcher, panics of dispatcher operations re-raised in their awaiters; see `desktop-performance.md`, P2 item 6), and the pinned toolchain builds the target only with `unwind` (section 3).
- Splitting Skia features: forbidden by the binary-only Skia rule (section 3); the linker already drops the unused parts.
- Compressing embedded resources inside the module: the fonts and markup are compressed by the transfer encoding already, and the pictures are JPEG and PNG; a second compression would cost a decompressor and start-up time for no transfer gain.
- Further outlining of the property store (`BindingEntry<T>::set_value`, `EffectiveValue<T>`, `StyledProperty<T>::from_untyped`, about 4 MB raw): hot paths of a port of generic upstream code, each split needs the property system tests and keeps the borrow and re-entrancy order; it would shrink the raw module, while its gzip effect is small (the families compress to a few percent). Proposed as a follow-up together with one shared instantiation for reference-like value types (`desktop-performance.md`, items 10 and 11).

## 19. Start-up time of the ControlCatalog site (2026-10-06)

Measured **[M]** on the published site (`https://wieslawsoltes.github.io/FerroUI/`, deployed 2026-10-06 11:15 UTC from `main`), whose files were downloaded and served locally with `first-frame.mjs --encoding gzip` (the bytes GitHub Pages transfers), in headless Chromium 141 with WebGL on SwiftShader, 4-core container. Another build was running on the machine during most measurements, so absolute CPU times vary by about ±0.5 s between loads; the comparisons below were interleaved load by load.

### What GitHub Pages serves

| File | Raw MB | Transferred (gzip) MB | Headers |
|---|---:|---:|---|
| `control_catalog_browser.wasm` | 31.88 | 9.53 | `application/wasm`, `cache-control: max-age=600`, ETag |
| `control-catalog.assets` | 23.54 | 20.20 | `application/octet-stream`, same caching |
| scripts, page, styles | 0.29 | 0.07 | same caching |

The media type of the module is right, and the script of the module compiles it with `WebAssembly.instantiateStreaming`; the compilation overlaps the download and is done 30 to 50 ms after the last byte (V8 compiles lazily, function by function, as they are first called). The module has no name section. Repeat visits within ten minutes come from the HTTP cache; after that each file is revalidated (a `304` for an unchanged file). Pages does not let the site set its own cache headers.

### Where the time goes (before)

Medians of three loads, milliseconds from the start of navigation:

| Phase | Unthrottled | 50 Mbit/s, 40 ms |
|---|---:|---:|
| page, `main.js`, `ferroui.js`, script of the module downloaded | 52 | 176 |
| module downloaded (streaming compilation running alongside) | 328 | 3,577 |
| module compiled | 375 | 3,610 |
| module instantiated | 419 | 3,649 |
| asset bundle downloaded (the application waits for it) | 251 | 5,489 |
| `runMain` (set-up, application initialisation, main view): about 7,700 ms | 428 to 8,129 | 5,500 to 13,200 |
| first layout and render, first draw | 8,356 | 13,283 |
| first frame on screen | **8,475** | **13,388** |

The splash screen of the host page is part of the HTML and is painted before any script runs, as upstream's; it stays until the first frame.

The 7.7 s inside `runMain`, from a CPU profile of the start-up (samples inside the window of `runMain`; `scripts/browser/first-frame.mjs --cpu-profile`):

| Category | ms | Share |
|---|---:|---:|
| WebAssembly code | 3,017 | 39 % |
| wasm-to-JavaScript and JavaScript-to-wasm transitions | 3,124 | 41 % |
| the `invoke_*` functions of the runtime, the table lookup, `stackSave`/`stackRestore` | 1,457 | 19 % |
| other (JavaScript, garbage collection, WebGL glue) | 103 | 1 % |

The transitions and the `invoke_*` glue (4.58 s, 60 %) are the cost of unwinding with JavaScript exceptions (section 18): with Rust 1.90, the pinned toolchain, every call that may unwind out of a function with clean-up code leaves the module for an `invoke_*` function in JavaScript, which calls back into the module through the function table. The work itself is 3.0 s.

By phase, from a CPU profile of the same code linked with its name section (`cargo rustc --profile browser -p control-catalog-browser --bin control-catalog-browser --target wasm32-unknown-emscripten -- -Clink-arg=--profiling-funcs`: the code section differs from the published one by 172 bytes), unthrottled, the module and the bundle served locally; wall clock from the start of navigation:

| Phase | From (ms) | To (ms) | Wall ms |
|---|---:|---:|---:|
| module and bundle downloaded, module compiled and instantiated | 0 | 579 | 579 |
| platform set-up and type registration | 585 | 641 | 56 |
| `App.xaml` with `CustomThemes.xaml` (run-time loader) | 641 | 1,257 | 616 |
| **`FluentTheme` (`App::resource("FluentTheme")`, a deferred resource, built through the run-time loader)** | 1,259 | 5,777 | **4,518** |
| **`SimpleTheme` (`App::resource("SimpleTheme")`, likewise)** | 5,779 | 8,371 | **2,592** |
| the rest of `runMain`, with the main view and the home page (`App::create_main_view_host`, 133 ms) | 8,371 | 8,628 | 257 |
| first layout and render (0.2 s of it compiling WebGL shaders on SwiftShader) | 8,628 | 9,361 | 733 |
| first frame on screen | | 9,476 | |

So **loading the two themes at run time is 7.1 s of the 9.5 s to the first frame** on a fast network (75 %), and of the 8.0 s of `runMain` (88 %). Upstream builds both as well (`App.Initialize` reads both resources), but from compiled XAML. Inside the two loads, the samples split as follows:

| Stage of the run-time loader | `FluentTheme` | `SimpleTheme` |
|---|---:|---:|
| parse | 2 % | 2 % |
| transform (the XamlX transformer passes; mostly the tree walk of the visitors, `visit_node`, `visit`, `ContextXamlAstVisitor::visit`) | 89 % | 93 % |
| build and populate the objects (`run_build`, `run_populate`) | 9 % | 4 % |

Compiled themes (stage E4, `xaml.md`) do the parse and transform at build time, so they should remove about 90 % of these 7.1 s. The rest, building the style objects, remains as compiled code. The transform does not show a quadratic or redundant step: it is upstream's design of one pass over the tree per transformer, and each recursive visit pays the unwinding overhead above.

### Changes

| Change | Saved |
|---|---|
| The host page preloads `main.js`, the scripts it imports, the module and the asset bundle (`<link rel="modulepreload">`, `<link rel="preload" as="fetch" crossorigin>`), as upstream's page preloads the boot resources of its runtime. The downloads start with the page instead of after its scripts have been fetched and evaluated. `control_catalog.test.mjs` checks that each file is downloaded once, through its preload. (Since B2.8 of `browser-render-worker.md` the script of the module is imported by the loader of the page, still from its preload; the site with both modules has no preload of either module in its page, and its loader adds the one of the module it chose: section 21) | 50 Mbit/s, 40 ms: the application starts 180 ms earlier (`runMain` start, median of three interleaved pairs: 5,485 to 5,305 ms); unthrottled: within noise |
| `first-frame.mjs --throttle --phases`, and performance marks in `main.js` (module instantiated, asset bundle downloaded, `runMain` start and end) | measurement only |

### What remains, and what to do about it

- **Unwinding with JavaScript exceptions, about 60 % of the CPU time of the start-up.** Done 2026-10-06: the browser build is on Rust 1.99.0 and unwinds with WebAssembly exceptions (section 3; measured in section 20, "The plan, ranked", item 1). As written before: Rust 1.93.0 switched `wasm32-unknown-emscripten` to WebAssembly exception handling by default (and 1.98.0 removes the JavaScript variant). Recommended next step: move the browser toolchain from 1.90.0 to a release from 1.93 on, link with `-fwasm-exceptions` and compile the C and C++ code of the module (HarfBuzz through `EMCC_CFLAGS`) with it as well. Check the prebuilt Skia library links with it, since Skia is never built from source. This removes the `invoke_*` functions, their transitions and the table lookup library of section 18, and probably makes the module smaller. Expected effect, not measured: most of the 4.6 s.
- **Run-time theme loading, 7.1 s, about 90 % of it the run-time compilation.** Stage E4 (compiled themes). The theme loads also shrink with the exception change above, and so does the run-time loading of the catalog's own documents (`App.xaml` 0.6 s, the pages), which stays until the documents of the sample are compiled as well.
- **The asset bundle, 20.2 MB transferred, is on the critical path.** At 50 Mbit/s it arrives 1.9 s after the module, and the application waits for it. It is not split into a start-up part and a deferred part, because the asset loader is synchronous, as upstream's is: a page created before a deferred part arrived would not find its pictures, and making the pages wait would change the catalog. Upstream does not defer them either: they are embedded resources of the sample's assembly, which the .NET runtime downloads with all other boot resources before `Main` runs. The start-up itself needs only `icon.ico` (from `App.xaml`) and the six PNG files of the home page; the 79 photographs (18.1 MB) and the fonts (5.3 MB, 4.5 MB of it one CJK font) belong to other pages. Reducing the bundle is part of the size work that follows.
  Since done in the host of the sample, without changing the asset loader: see "Assets on demand" below.
- **Not adopted:** a service worker cache of the module and the bundle. Within ten minutes the HTTP cache already serves repeat visits, and after that a revalidation costs one round trip per file. A service worker would save only those round trips, not the CPU time that dominates, and would add a second cache that has to be versioned against deployments.
- **Not measured:** the first frame in the WebGL2 path spends about 0.2 s compiling shaders on SwiftShader; on a real GPU this differs.

### Assets on demand (2026-10-06, plain files since 2026-10-07)

The catalog's browser host fetches the asset files of a page before the catalog creates the page (section 14, row `ControlCatalog.Browser` host). Each picture and font is a plain file of the site, copied byte for byte by the build script to `assets/ControlCatalog/<asset path>`, fetched on its own and registered under its own URI; `assets/ControlCatalog.json` lists the start-up files and the files of each page. Until 2026-10-07 the same split was packed into twelve asset bundles (`*.assets` files in a format of the port, unpacked by the module); the owner did not want asset packages, and the bundles, their format and their exports are removed. The asset files as written by `scripts/build-browser.sh control-catalog-browser` (`node scripts/browser/module-sizes.mjs` prints this table from the manifest; a file several pages use counts for each of them):

| Loaded for | Files | Raw | gzip -9 |
|---|---:|---:|---:|
| start-up | 10 | 0.44 MB | 0.39 MB |
| page TextBlock, page TextBox (each) | 5 | 5.30 MB | 2.41 MB |
| page CarouselPage | 16 | 3.71 MB | 3.65 MB |
| page PipsPager | 10 | 3.52 MB | 3.46 MB |
| page DrawerPage | 18 | 0.98 MB | 0.97 MB |
| page Container Queries | 7 | 0.52 MB | 0.51 MB |
| page Carousel, ContentPage, TabbedPage, TransitioningContentControl (each) | 3 | 0.43 MB | 0.43 MB |
| page ToggleSwitch | 2 | 0.31 MB | 0.31 MB |
| page TabControl | 2 | 0.21 MB | 0.21 MB |
| page Border | 1 | 0.11 MB | 0.11 MB |
| page Gestures, HeaderedContentControl, Image, ScrollViewer (each) | 1 | 95.8 kB | 95.7 kB |
| page Cursor | 1 | 0.5 kB | 0.5 kB |
| the files of the pages, each once | 38 | 9.89 MB | 6.93 MB |
| no page (the demos of `NavigationDemoPage`, whose class is not ported; prefetched last) | 46 | 13.20 MB | 12.87 MB |
| all | 94 | 23.53 MB | 20.19 MB |

56 of the 74 pages of the list need no file beyond the start-up files. The build reports the assets no source names, which are kept with the start-up files: `/Pages/teapot.bin`. `/Assets/CurvedHeader/avatar.jpg` was one of them until the curved header page of the NavigationPage samples, whose code names it, was ported; it is no start-up file any more. (Since the catalog shows controls only, that page draws no photograph and the folder `Assets/CurvedHeader` is gone, with the other photographs of the sample applications of the NavigationPage, CarouselPage and DrawerPage galleries.)

Bundles against plain files, both built from `main` at `b3de801` with the toolchain of `scripts/browser/setup.sh` (Rust 1.99.0, Emscripten 6.0.10, `wasm-bindgen` of the workspace); before is `main`, after is this change.

Site sizes (`module-sizes.mjs`):

| | Before (bundles) | After (plain files) |
|---|---:|---:|
| `control_catalog_browser.wasm`, raw / gzip | 34.08 / 10.40 MB | 34.07 / 10.40 MB |
| the assets, raw / gzip / brotli | 23.54 / 20.18 / 19.15 MB in 12 bundles | 23.53 / 20.19 / 19.48 MB in 94 files |
| the list of the assets, raw / gzip | 10.3 / 1.9 kB | 13.0 / 2.5 kB |
| the site, raw / gzip / brotli (without source maps) | 57.87 / 30.65 / 25.83 MB | 57.87 / 30.66 / 26.16 MB |

The files are the bytes the bundles held, without the record headers. Compressed one by one, the assets are 0.01 MB larger with gzip and 0.33 MB larger with brotli than the bundles, which a compressor saw as a whole (sums of the per-file sizes; which files account for the difference was not measured).

Start-up, `first-frame.mjs --encoding gzip --phases --runs 5` (every file of both sites precompressed with `gzip -9`), headless Chromium with WebGL on SwiftShader, 4-core container, nothing else running; two rounds, the sites interleaved; medians of five loads per round:

| | Before (bundles) | After (plain files) |
|---|---:|---:|
| requests before the first frame (document included) | 11 | 20 |
| unthrottled: start-up assets downloaded | 46, 49 ms (one bundle) | 61, 64 ms (the last of 10 files) |
| unthrottled: `runMain` start | 248, 269 ms | 270, 273 ms |
| unthrottled: first frame | 1,489, 1,439 ms | 1,560, 1,517 ms |
| 50 Mbit/s, 40 ms: start-up assets downloaded | 293, 287 ms | 273, 290 ms |
| 50 Mbit/s, 40 ms: module downloaded | 1,992, 1,999 ms | 1,979, 2,014 ms |
| 50 Mbit/s, 40 ms: first frame | 3,265, 3,297 ms | 3,295, 3,393 ms |

The nine extra requests are the start-up files in place of the start-up bundle; the page preloads all of them, so they run in parallel with the module and arrive long before it, unthrottled and throttled alike. The application still starts as soon as the module is instantiated. The first frame came 30 to 100 ms later after the change in both rounds and both network settings, which is within the spread of single loads (1,397 to 1,832 ms unthrottled, 3,177 to 3,660 ms throttled) but has the same sign every time; it is not explained by the downloads, which end earlier than `runMain` in both cases, and was not investigated further. Not measured: the navigation to a page with many files on a slow network (Container Queries fetches 7 files instead of one bundle, DrawerPage 18 instead of 5), where each file costs a request; the files of a page are requested at the same time, so over HTTP/2 (GitHub Pages) they share one connection.

## 20. What the catalog module is made of after E4, and the plan to shrink it (2026-10-06)

The published catalog module, with the themes loaded from compiled markup (stage E4 of the XAML compiler), is 43.84 MB raw and 11.30 MB with gzip -9 (GitHub Pages sends 11.59 MB: its gzip level is lower). This section attributes it, measures what a browser does with it at start-up, and ranks what would make it smaller and cheaper to compile, mobile first. Only the tools changed with it (see "Tools"); nothing in the module changed.

How it was measured. The published module has no name section, and the fat-LTO link of the catalog needs about 15.5 GB of memory (`xaml-compiler/HANDOVER.md`, section 9), more than the 15 GB machine of this pass has without swap. The attribution therefore uses a second link of the same sources (`main` at `666587c`) with thin LTO in one code generation unit, the names kept and a link map: `CARGO_PROFILE_BROWSER_LTO=thin cargo rustc --profile browser --target wasm32-unknown-emscripten -p control-catalog-browser --bin control-catalog-browser -- -C link-arg=--profiling-funcs -C link-arg=-Wl,--Map=<file>`. Its code section is 36.92 MB against 36.36 MB of the published module and its data section 7.22 MB against 7.06 MB, so the shares below carry over within about 2 %. Attribution with `scripts/browser/wasm-size-report.py --map <file> --marginal --functions 50`. Compile times with Node 22.22 (V8 12.4) on the published module, one fresh process per measurement (`--no-wasm-native-module-cache-enabled`); start-up with `scripts/browser/first-frame.mjs` in headless Chromium 141 (SwiftShader WebGL2) on a 4-core container that other builds shared (load average 3 to 5): the absolute times are of this machine, not of a phone, and only their proportions are used. Sizes in MB of 1,000,000 bytes, gzip -9 unless stated. **[M]** marks a measurement, **[E]** an estimate with the reasoning next to it.

### Composition

| Origin (code section, 36.92 MB of the named link) | MB | MB gzip (alone) | MB gzip saved without it | Ran before the first frame |
|---|---:|---:|---:|---:|
| Rust `ferroui_base` | 8.78 | 1.70 | 1.71 | 18 % |
| Rust `ferroui_themes_fluent` (generated `compiled_xaml.rs`) | 7.55 | 1.14 | 1.14 | 38 % |
| Rust `ferroui_themes_simple` (generated `compiled_xaml.rs`) | 4.25 | 0.69 | 0.69 | 7 % |
| C++ Skia with FreeType (`libskia_bindings` of the link map) | 3.38 | 1.27 | 1.29 | 33 % |
| Rust `core` (closures, iterators, formatting) | 2.96 | 0.82 | 0.83 | 19 % |
| functions without an entry in the name section | 2.18 | 0.49 | 0.51 | 28 % |
| Rust `ferroui_controls` | 1.68 | 0.48 | 0.49 | 22 % |
| Rust `ferroui_markup_xaml_loader` (run-time loader) | 1.57 | 0.39 | 0.39 | 87 % |
| Rust `control_catalog` | 0.70 | 0.16 | 0.17 | 9 % |
| drop glue of all types (`drop_in_place<_>` of every crate; not in the crate rows) | 0.61 | 0.10 | | |
| C/C++ not attributed by the map | 0.47 | 0.17 | 0.18 | 20 % |
| Rust `xamlx` | 0.40 | 0.12 | 0.12 | 90 % |
| Rust `ferroui_markup_xaml` (runtime library, `rt` of generated code) | 0.34 | 0.08 | 0.09 | 64 % |
| Rust `alloc`, `std`, `hashbrown` | 0.67 | 0.18 | 0.20 | |
| C++ HarfBuzz | 0.31 | 0.11 | 0.12 | 32 % |
| C image codecs and zlib (inside Skia's archive) | 0.31 | 0.09 | 0.09 | 9 % |
| C/C++ runtime (libc, libc++, Emscripten) | 0.20 | 0.07 | 0.07 | |
| Rust `ferroui_browser`, `ferroui_skia`, `skia_safe` | 0.30 | 0.10 | | |
| Rust `roxmltree` | 0.05 | 0.02 | 0.02 | |
| other Rust crates (`rust_decimal`, `time`, `unicode_normalization`, `tinyvec`, `wasm_bindgen`, ...) | 0.01 | | | |
| wasm-bindgen glue in the module (externref shims) | < 0.01 | | | |

| Other sections (published module) | MB | MB gzip |
|---|---:|---:|
| data | 7.06 | 2.13 |
| of which the six Inter fonts (`ferroui-fonts-inter`) | 1.88 | 0.92 (file by file) |
| of which the markup documents of the catalog (still loaded at run time) | 1.19 | 0.25 |
| of which the markup documents of the Fluent and Simple themes (compiled, but still registered as assets) | 0.94 | 0.16 |
| of which Roboto Light (`ferroui-dialogs`) | 0.17 | 0.09 |
| of which other constant data: about 1.0 MB of text (type names 0.45, markup names 0.22, panic locations 0.07) and 2.0 MB of tables and vtables | 2.98 | |
| element (function table) | 0.30 | 0.24 |
| type, function, import | 0.12 | 0.04 |
| script of the module (`control-catalog-browser.js`, not in the module) | 0.22 | 0.05 |

**[M]** all rows. "Alone" compresses the bytes of a row by themselves; "saved without it" is the gzip of the whole code section minus the gzip of the code section without the row, which is what removing the row saves in transfer; the two agree within 0.02 MB for every row, so code of one origin compresses against itself, not against the rest. "Ran before the first frame" is the share of the row's bytes in functions that ran up to the first frame (instrumented module, see "Start-up"). The functions without a name entry are spread over all origins (neighbours of named Rust, Skia and HarfBuzz functions); their origin is unknown. Third-party Rust crates are 0.20 MB together (`hashbrown` 0.10, `roxmltree` 0.05, `skia_safe` 0.04, the rest 0.01), no code of Skia's PDF or SVG back ends is linked (the link map has no `SkPDF` symbol) and no ICU data is in the module, so the default features of `skia-safe` (`pdf`, `jpeg`, `embed-icudtl`, `binary-cache`) cost nothing; the dependency tree of the browser build (`cargo tree -e features`) has no `regex`, `serde`, `image` or similar crate.

The largest functions are all generated: 47 of the 50 largest (6.2 MB together) are build functions of `compiled_xaml.rs`, led by `populate_fluenttheme_xaml` (1.38 MB in one function, the resource dictionary of the Fluent theme) and the closures of the control themes of `build_controls_fluentcontrols_xaml` and `build_controls_simplecontrols_xaml` (60 to 285 kB each). The three others are `RuntimeTypeSystem::...` of the loader (88 kB), Skia's `skcms_private::baseline::exec_stages` (85 kB) and libjpeg's `encode_mcu_huff` (59 kB).

Largest generic families outside the generated code (instances; MB raw; MB gzip alone): `FnOnce::call_once` shims (18,000; 2.09; 0.62: 0.52 MB of them are the by-name markup invokers that call `MarkupArguments::next`, 0.49 MB class vtable shims), `drop_in_place<_>` (5,559; 0.61; 0.10), `MarkupArguments::next<T>` (437; 0.55; 0.05), `FnOnce::call_once{{vtable.shim}}` (9,095; 0.37; 0.07), `StyledProperty<T>::from_untyped` (220; 0.24; 0.03), typed observers `on_next` (1,570; 0.22; 0.03), `TypedBindingExpression<T>::write_source_value_to_target` (234; 0.22; 0.02), `Interactive::add_handler_as` closures (274; 0.20; 0.05), `coerce_value` (220; 0.17; 0.03), `BindingEntry<T>::set_value` (220; 0.15; 0.01), the value type registry closures (`register_conversion`, `register_cast`, `register_object`, `register_nullable`: about 0.47 MB over 5,000 instances). The generic helpers that generated code calls (`rt::cast`, `rt::to_object`, `rt::exact`, `rt::bind`, `rt::to_value`, `rt::deferred_builder`) are 0.11 MB in 2,583 instances: they are small, and the cost of generated code is at its call sites (next paragraph). **[M]**

### Where the bytes of generated code go: exceptions

Measured with Rust 1.90.0, before the browser build moved to WebAssembly exceptions (section 3, and item 1 of the plan below for the result). Rust on this target then unwound with JavaScript exceptions (section 18). The linker rewrites every call that may unwind into a call of an imported `invoke_*` function, with the callee passed as a table index, and brackets it with stores and a load of the `__THREW__` flag in memory and a branch to the landing pad. The module makes 801,840 calls (29,486 of them indirect), and 328,493 of them are such `invoke_*` calls, with 110,917 landing pads (`__cxa_find_matching_catch_2`). In the generated theme code it is 167,892 of 214,064 calls: generated build functions hold many reference-counted locals, so nearly every call needs a cleanup path. **[M]** (instruction scan of the named module.)

What that costs:

- Size: the two `__THREW__ = 0` stores per call site (658,525), with the few loads and checks of the flag that a byte-pattern scan recognises, are 6.82 MB of the 36.92 MB code section (30.10 MB without them), but only 0.30 MB of its gzip (8.36 to 8.06 MB): the sequence is the same bytes everywhere. **[M]** With the load, the comparison and the table index the bookkeeping is about 41 bytes per call site (read from the disassembly of a generated function: 58 `invoke_*` calls, 174 accesses to the flag), so 10 to 13 MB raw in all. **[E]**
- Start-up: every such call leaves WebAssembly for the script of the module and comes back through a table lookup. In CPU profiles of three loads up to the first frame (named module, means), the wasm-to-JavaScript and JavaScript-to-wasm transitions took 0.80 s, `getWasmTableEntry` 0.13 s and `invoke_*` with `stackSave` 0.05 s: about 1.0 s of the 2.85 to 3.20 s to the first frame, against 0.25 s in `ferroui_base` itself, 0.24 s in the run-time loader with `xamlx` and the runtime library, 0.09 s in Skia, and 0.26 s waiting for SwiftShader to compile shaders. **[M]** (The table lookup cache of section 18 is in place; without it the share was larger.)

### Start-up: what runs, and what compiling costs

Up to the first frame of the home page 19,573 of the 113,497 functions of the published module run, 10.17 MB of its 36.36 MB of code (28 %). **[M]** (`wasm-split --instrument` of binaryen on the published module, profile read after the first frame with `first-frame.mjs --wasm-profile`.) By origin (named module): 87 % of the loader and 90 % of `xamlx` run, the catalog loads its pages through them; 38 % of the Fluent theme code (the resource dictionary and the control themes the first page shows); 7 % of the Simple theme, which the catalog creates as upstream does but whose control themes stay deferred.

Compiling the published module in V8 (Node 22.22, V8 12.4; this container): **[M]**

| V8 configuration | Time |
|---|---:|
| Default: validation of the whole module, functions compiled lazily on their first call (Liftoff), hot ones later with TurboFan in the background | 0.13 to 0.23 s over two series (then each function on its first call) |
| Lazy validation as well (`--wasm-lazy-validation`) | 0.05 to 0.11 s |
| Every function with Liftoff up front, 4 threads (`--no-wasm-lazy-compilation`) | 0.94 to 1.10 s over two series |
| The same on one thread | 1.58 to 1.76 s |
| Every function with TurboFan up front, 4 threads | 15.6 to 22.2 s |

What that means per engine:

- **Chrome** compiles lazily: start-up pays the validation of the whole module plus Liftoff for each function the first time it runs, on the main thread. Liftoff of the 10.2 MB that run is about 0.45 s on one thread of this machine **[E]** (from the 1.6 s for 36.4 MB), several times that on a phone. TurboFan compiles hot functions in the background (dynamic tiering). **Code cache:** for a module of 128 kB or more compiled with `instantiateStreaming` (the script of the module does), Chrome stores the TurboFan code next to the HTTP cache entry once enough of it exists, and reuses it while the cached response stays valid; a `304 Not Modified` keeps it, a `200` replaces the resource and drops it, and a changed URL (also a query string) is a new entry. Liftoff code is not cached. **[V]** (v8.dev, "Code caching for WebAssembly developers"; "WebAssembly compilation pipeline".)
- **Firefox** compiles every function with its baseline compiler while the module streams in, then with Ion in the background (tiered compilation), so start-up pays for all 36 MB of code, not only for what runs; caching of stream-compiled modules in the HTTP cache landed in Firefox 67 behind `javascript.options.wasm_caching` (bug 1487113). Whether it is on in current releases was not checked. **[V]** / **[U]**
- **Safari** (JavaScriptCore) starts functions in its in-place interpreter (IPInt) and tiers hot ones up to BBQ and OMG, so it compiles little at start-up but runs the start-up code interpreted at first. **[V]** (WebKit blog, JetStream 3.) No persistent WebAssembly code cache is documented. **[U]**
- **GitHub Pages** sends `cache-control: max-age=600`, `last-modified` and a weak `etag` made of the modification time and the size of the file (`W/"6ac5059b-29cff09"` for the module on 2026-10-06), and gzip only (no Brotli, also when the browser offers it). **[M]** (`curl -I`.) So a repeat visit within ten minutes uses the cached module without a request; after that it is revalidated, and a `304` keeps Chrome's code cache. Every deployment of the site gives every file a new modification time, hence a new ETag and a full download and recompile, even when the module did not change; the module's URL never changes, which is what the code cache needs. A content hash in the file name would not help on Pages (it cannot send `immutable`), so nothing is to be changed here.

### Split module (`-sSPLIT_MODULE`, binaryen `wasm-split`): verdict

Measured on the published module with the start-up profile above (`wasm-split --split --profile`): **[M]**

| | MB | MB gzip | Compile (V8, lazy / eager Liftoff, 4 threads) |
|---|---:|---:|---:|
| Published module | 43.84 | 11.30 | 0.13 to 0.15 s / 0.94 to 1.00 s (same series as the next row) |
| Primary module (the functions that ran up to the first frame, all data) | 21.69 | 5.79 | 0.08 to 0.09 s / 0.37 to 0.42 s |
| Secondary module (the rest) | 27.07 | 6.57 | |
| Both | 48.76 | 12.36 | |

The split moves 5.5 MB of gzip off the download before the first frame and 0.6 s of eager baseline compilation off a Firefox-like start-up, and costs 4.9 MB raw and 1.06 MB gzip in total (the exports and imports between the two halves and the placeholder table entries). It is not worth doing with this build now:

- **Loading the secondary module on the main thread is not possible synchronously.** The runtime of Emscripten 6.0.10 (`src/preamble.js`) replaces each moved function by a placeholder that calls `loadSplitModule`, by default `instantiateSync`: a synchronous read of the file (there is none on the web main thread: `readBinary` exists only in workers) and `new WebAssembly.Module` / `new WebAssembly.Instance`, which Chrome refuses on the main thread for modules over 8 MB (the secondary is 27 MB). The alternative of the runtime is JSPI (`-sJSPI`), where the placeholder suspends until the file is there; JSPI ships in Chrome 137, Firefox 153 (July 2026) and Safari 27 (September 2026), so older iOS and Android browsers are excluded. But under JSPI every export through which a moved function can be reached must be a promising export, which returns a promise: the boundary of this backend answers synchronously (an input handler says whether the event was handled, section 5), so that is a redesign of the boundary, not a build option. **[V]** (Emscripten source, `settings.js`; MDN browser compat data; Firefox 153 release notes.)
- **Without JSPI** the host page would have to fetch and instantiate the secondary module asynchronously right after the primary one and keep the application from reaching any moved function until then. The profile covers one page in one rendering mode at one size; a function it missed (another page, Software2D, a resize, the first key press) would trap instead of running. That is a behaviour change, not an optimisation.
- **The function table lookup cache** of section 18 (`wasm_table_mirror.js`, removed since) assumed that the table is only written through `setWasmTableEntry`; the secondary module writes its functions into the table with its element segment, so the cache would keep calling the placeholders. It would need invalidation on load.
- **The build** would need an instrumented link, a profiling run in CI and a second `wasm-split` pass, on top of a fat-LTO link that already needs 15.5 GB.
- **The first frame waits for the asset bundle anyway**: the host page fetches `control-catalog.assets` (23.54 MB, 20.18 MB gzip) and calls `runMain` only when both the module and the bundle are there (`wwwroot/main.js`). Halving the module's download moves the first frame only once the bundle is off that path (item 6 below).

What a prototype would need: the `browser` link with `-sSPLIT_MODULE` (writes the instrumented module and `.orig`); a run with `first-frame.mjs --wasm-profile` over several pages and both rendering modes; `wasm-split --split --profile=<merged profiles> <module>.orig`; a host page that instantiates `<module>.deferred.wasm` asynchronously with `{primary: exports}` and provides `Module.loadSplitModule`; invalidation of the table cache; and a gate on input until the secondary module is in. Revisit if a later JSPI-compatible design of the boundary exists, or if the application's own lazy loading (pages) makes a natural split point.

### The plan, ranked

Ranked by what it does for a phone: bytes to compile and execute at start-up first, then transfer. "Upstream" says whether the behaviour stays as upstream's.

| # | Change | Raw | Gzip | Compile and start-up | Risk | Upstream |
|---|---|---:|---:|---|---|---|
| 1 | **WebAssembly exception handling** instead of JavaScript exceptions. **Done 2026-10-06** (section 3): Rust 1.99.0, which links with `-fwasm-exceptions`; legacy instructions (Chrome 95, Firefox 100, Safari 15.2); Skia's archive linked through `emscripten_sjlj.cpp` of `ferroui-skia`; `wasm_table_mirror.js` removed | **-8.33 MB [M]** (44.63 to 36.30 MB) | **-0.91 MB [M]** (11.58 to 10.67 MB) | `invoke_*` calls 330,140 to 0 **[M]**. First frame, median of three loads, gzip served: 3.29 / 3.18 / 2.97 s to 2.30 / 2.27 / 2.18 s in three interleaved rounds unthrottled; 8.16 to 7.16 s at 50 Mbit/s and 40 ms **[M]** | Done; see section 3 for the Skia bridge | Same unwinding semantics (`catch_unwind`, re-raised panics): `themed_view.test.mjs` gives the same results with both toolchains |
| 2 | **Shared `rt` helpers in generated code**: one call per setter (`Setter` with property and value added to its style: 2,890 in the two themes), per template binding (1,933), per markup extension value with its target property bookkeeping (1,675), per deferred content preamble (2,123); `#[inline(never)]` where LLVM still inlines | -2.5 to -3 MB **[E]** (about 55 bytes per call removed, 3 to 8 calls per pattern) | -0.4 MB **[E]** | 3.2 MB of theme code runs before the first frame **[M]**; proportionally less to compile; splitting `populate_fluenttheme_xaml` (1.38 MB, one function) shortens the single largest lazy compilation on the main thread | Emitter change with regenerated `compiled_xaml.rs`, drift tests and the differential harness; overlaps item 1 (fewer and cheaper call sites) | Same calls in the same order, inside the helper |
| 3 | **Stage E5 for the catalog**: its 219 documents compiled, `x:Class` documents of the dialogs compiled, so neither links the run-time loader (upstream's catalog does not use `AvaloniaRuntimeXamlLoader`) | Removes the loader, `xamlx`, `roxmltree` and their drop glue (2.1 MB **[M]**) and the 1.19 MB of catalog documents; adds the catalog's generated code, about 13 MB at today's ratio of the themes (11.8 MB of code from 1.15 MB of markup) or about 9 MB after item 2: **net +6 to +10 MB** **[E]** | -0.8 MB removed, +1.3 to +2.0 MB added: **net +0.5 to +1.2 MB** **[E]** | Removes the run-time parse and transform: 0.24 s of wasm CPU to the first frame here plus their share of item 1's transitions **[M]**; on the desktop the themes' load went from 0.5 s to 2.5 ms with E4 | Large (stage E5); the module grows unless item 2 lands first | Upstream compiles the catalog |
| 4 | **Compiled documents out of the embedded assets**, as upstream's compiler removes every compiled resource from the assembly (`res.Remove()` in `XamlCompilerTaskExecutor`) and answers loads by URI through the generated `!XamlLoader` | -0.94 MB now (themes), -2.13 MB with item 3 **[M]** | -0.16 / -0.41 MB **[M]** | None (data is not compiled) | Done (2026-10-06 for the catalog's browser host, 2026-10-07 for every application): the build scripts of the theme crates register only the documents `Controls/excluded.txt` leaves out of the theme (none today) as assets, and the generated `compiled_xaml.rs` of each theme ends with its loader table (`try_load`, upstream's `!XamlLoader.TryLoad`), which answers every public compiled document; in the themes that is the document of the class, as upstream's, whose other documents are `x:ClassModifier="internal"`. The feature `remove-compiled-documents` that the catalog's host selected is gone. Measured for the host with the feature, Rust 1.99.0 and WebAssembly exceptions: module 36.44 to 35.28 MB raw (-1.16 MB: the 168 documents with the string tables of their paths), 10.74 to 10.62 MB gzip -9 (-0.12 MB); first frame unchanged within noise (median of 5 loads, two series: 1263 and 1259 ms before, 1244 and 1169 ms after). The catalog's module is unchanged by the loader table (it already had the feature) apart from the table itself; the other browser examples lose the same 168 documents; not measured again | Yes |
| 5 | **Generic families**: outline the type-independent parts of `MarkupArguments::next<T>` (437 instances, 0.55 MB), the markup invoker shims (0.52 MB), `TypedBindingExpression<T>` and the observers, as the desktop pass did; the property store needs the type-erased design of `desktop-performance.md` item 10 | -0.5 to -1 MB **[E]** | < 0.1 MB **[E]** | Little: 18 % of `ferroui_base` runs at start-up | Hot paths; each split with the property system tests | Same statements, same order |
| 6 | **The asset bundle on the start-up path** (not the module): the page waits for 20.18 MB of gzip of pictures and fonts (64 % of the site's transfer) before `runMain`. Per-page bundles fetched before a page is shown would take most of it off the first frame | 0 for the module | up to -20 MB before the first frame **[E]** (what the first page needs is not measured) | The largest single wait on a phone network | Asset access is synchronous (upstream `AssetLoader.Open`), so loading on demand needs a page-level await in the catalog, not in the framework; the catalog belongs to its worker | Sample-specific; the framework stays as upstream |
| 7 | Split module | -5.5 MB gzip before the first frame, +1.06 MB in total | | See the verdict above | High | Not without a redesign of the boundary |
| 8 | Inter fonts to the asset bundle | -1.88 MB module | -0.92 MB module, 0 for the site | None | Low | `Avalonia.Fonts.Inter` embeds them; only useful for the module's gzip budget |

Measured and not worth doing:

- **Post-link optimisation is converged.** `wasm-opt -Oz` once more on the published module: 43.80 MB (-0.04) and the same gzip; `--merge-similar-functions` alone makes it 0.06 MB larger. **[M]**
- **Dependencies and features**: nothing unused is linked (see "Composition"); Skia's feature set is fixed by its prebuilt binaries (section 3).
- **Generic `rt` helpers** of generated code: 0.11 MB for all their instances; outlining their error paths would save a few kB.
- **Caching headers**: nothing to change on GitHub Pages (see "Start-up").

Next steps in order: item 1 is done (2026-10-06); item 2 is the next emitter task and should land before item 3; item 4 is done (2026-10-07, with E5's loader table); item 6 is the catalog's.

### Tools

- `scripts/browser/wasm-size-report.py`: `--map <link map>` attributes C and C++ functions by the archive the link map of wasm-ld names (Skia, HarfBuzz and the runtime exactly); `--marginal` adds the gzip saved without each row; `--functions <n>` lists the largest functions; `--profile <file>` shows how much of each origin ran in a profiled run; demangled C++ names with a return type are attributed, functions without a name entry and the externref shims of wasm-bindgen get rows of their own.
- `scripts/browser/first-frame.mjs --wasm-profile <file>`: for a module instrumented with `wasm-split --instrument`, writes the profile of the functions that ran up to the first frame of the last load, the input of `wasm-split --split --profile` and of `wasm-size-report.py --profile`.

Commands of this section:

```
source .tools/env.sh
# named link with a link map (thin LTO: the fat-LTO link of the catalog needs about 15.5 GB)
CARGO_PROFILE_BROWSER_LTO=thin cargo rustc --locked --profile browser --target wasm32-unknown-emscripten \
    -p control-catalog-browser --bin control-catalog-browser -- \
    -C link-arg=--profiling-funcs -C link-arg=-Wl,--Map=catalog.map
python3 scripts/browser/wasm-size-report.py <module.wasm> --map catalog.map --marginal --functions 50 --top 40
python3 scripts/browser/wasm-size-report.py <published module> --assets samples src     # embedded files
# start-up profile: instrument, serve in place of the module, run to the first frame
FEATURES="--enable-bulk-memory --enable-bulk-memory-opt --enable-sign-ext --enable-mutable-globals \
    --enable-nontrapping-float-to-int --enable-reference-types --enable-multivalue --enable-call-indirect-overlong --enable-threads"
wasm-split --instrument $FEATURES <module.wasm> -o <site>/control_catalog_browser.wasm
node scripts/browser/first-frame.mjs <site> --runs 1 --wasm-profile startup.prof
python3 scripts/browser/wasm-size-report.py <module.wasm> --profile startup.prof
wasm-split --split $FEATURES --profile=startup.prof <module.wasm> -o1 primary.wasm -o2 secondary.wasm
# compile time of one configuration (fresh process each time)
node --no-wasm-native-module-cache-enabled [--no-wasm-lazy-compilation] [--wasm-num-compilation-tasks=1] compile.mjs <module.wasm>
```

`compile.mjs` is three lines: read the file, `await WebAssembly.compile(bytes)`, print the time. The instrumented and split modules need the feature flags above (the module uses atomics from Skia's archive and the bulk memory and reference types of Emscripten 6.0.10).

Sources (checked 2026-10-06): V8, "WebAssembly compilation pipeline" (https://v8.dev/docs/wasm-compilation-pipeline) and "Code caching for WebAssembly developers" (https://v8.dev/blog/wasm-code-caching); Mozilla bug 1487113 (alt-data caching of stream-compiled modules); WebKit, "Introducing the JetStream 3 Benchmark Suite" (IPInt, BBQ, OMG); MDN browser-compat-data pull request 30552 (JSPI in Safari 27) and the Firefox 153 release notes (JSPI); Chromium's 8 MB limit on synchronous compilation on the main thread (`v8_initializer.cc`); Emscripten 6.0.10 `src/settings.js` (`SPLIT_MODULE`, `WASM_LEGACY_EXCEPTIONS`), `src/preamble.js` (`splitModuleProxyHandler`, `instantiateSync`), `tools/link.py` (`do_split_module`); upstream `src/Avalonia.Build.Tasks/XamlCompilerTaskExecutor.cs` (`res.Remove()`).

## 21. Threads (opt-in) (2026-10-08)

Section 6 decided against threads for the first backend, and the default build is unchanged: one thread, the stable toolchain, no requirement on the host. This section describes a second, opt-in way to build a site whose module can start threads. It is stage B1 of `render-thread.md`, the ground for the render thread of the browser backend (B2). **Status: written, not built yet.** Nothing below is marked **[M]**; the commands have been checked for syntax only, and the list of what may not work is at the end.

### What the mode needs

| Need | Why | Where it is |
|---|---|---|
| A nightly Rust toolchain with `rust-src` | The standard library that ships with a toolchain is compiled without atomics, and the linker refuses it in a module with shared memory (`render-thread.md`, stage B0). It has to be rebuilt with `-Zbuild-std=std,panic_unwind`, which only a nightly accepts | `RUST_NIGHTLY` in `scripts/browser/setup.sh`, installed by `setup.sh --threads` |
| `-C target-feature=+atomics,+bulk-memory` for all Rust code, `-pthread` for all C and C++ code and for the link | Every object of a shared-memory link has to be compiled with threads. Skia's prebuilt objects already are (B0); HarfBuzz and the setjmp bridge of `ferroui-skia` are compiled by build scripts and get the option through `EMCC_CFLAGS` | `scripts/build-browser.sh --threads` |
| Skia binaries whose bindings shim is compiled with `-pthread` | The `skia-bindings` crate compiles nothing for this target: it downloads Skia and its C++ shim (`libskia-bindings.a`) in one archive, and the published shim is compiled without atomics, so the flags of the row above never reach it. The published archive is copied with the shim compiled again, and the crate reads the copy through `SKIA_BINARIES_URL` (`browser-render-worker.md`, "Skia shim") | `scripts/browser/skia-threads-shim.sh`, run by `setup.sh --threads`; the result is in `.tools/skia-threads/` |
| `-sPTHREAD_POOL_SIZE=<n>` | A thread is a web worker, and a worker only starts when the main thread returns to the browser. The pool is created before the application starts, so that `std::thread::spawn` gives a running thread at once. The size is fixed at build time: `FERROUI_BROWSER_THREAD_POOL_SIZE`, default 2 (a render thread and one spare) | the same |
| `-sENVIRONMENT=web,worker` | The script of the module is also what each worker loads; the default build leaves worker support out | the same |
| A cross-origin isolated page | Shared memory (`SharedArrayBuffer`) exists only in a page served with `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp` (or `credentialless`) | the server, or the service worker `ferroui-sw.js?coi=1` (below) |

The nightly is pinned to `nightly-2026-07-01`. The measurement of B0 used the nightly of 2025-10-31 that happened to be installed; it reports 1.93.0 but is older than the change of the unwinding ABI (merged 2025-12-05, section 3), so it would build the module with JavaScript exceptions, which `ferroui-skia` and Skia's setjmp bridge no longer support, while passing the version check of `src/Skia/FerroUI.Skia/build.rs` (which reads the minor version only). The pinned date lies in the last days of the 1.99 development cycle, so the compiler is as close to the stable pin (1.99.0) as a nightly gets. The date was chosen from the release calendar and has not been installed: if it has no nightly or lacks `rust-src`, take the nearest date that has both and change the pin. `FERROUI_BROWSER_NIGHTLY` overrides it for one build.

### Commands

```
scripts/browser/setup.sh --threads       # as without the option, plus the nightly with rust-src and the target, and the Skia binaries of the mode
source .tools/env.sh                     # unchanged: the build script selects the nightly and the Skia binaries itself
scripts/build-browser.sh thread_spawn --threads          # site in target/browser-threads/thread_spawn
node scripts/browser/tests/thread_spawn.test.mjs         # headless Chrome: headers, service worker, message
node scripts/browser/serve.mjs target/browser-threads/thread_spawn --isolated   # by hand: http://127.0.0.1:8080/
FERROUI_BROWSER_THREAD_POOL_SIZE=4 scripts/build-browser.sh thread_spawn --threads   # another pool size
scripts/build-browser.sh control-catalog-browser --both  # both builds, and the site with both modules in target/browser-both/control-catalog-browser
node scripts/browser/tests/site_loader.test.mjs          # headless Chrome: which module the page of that site loads
```

`--threads` combines with `--debug` and `--out`; `--both` runs the build without the option and the build with `--threads`, each into its usual directory, and composes the two (below, "The site with both modules"). The threaded build has its own cargo target directory, `target/threads` (a standard library of its own and other flags: sharing the directory would rebuild everything at each change of mode), and its own default site directory, `target/browser-threads/<application>`, so a build with the option and one without never replace each other's output. The flags are added to those of `.cargo/config.toml` with `--config`, because `RUSTFLAGS` in the environment would replace the flags of the file. Without `--threads` the script does what it did before.

`scripts/browser/harness.mjs` serves a site with the two headers when asked (`serve(directory, { isolated: true })`, `open(directory, { isolated: true })`); `scripts/browser/serve.mjs` is the same server for a browser opened by hand. Any other server works if it sends the two headers with every response of the site, the scripts and the module included.

### The site: isolation without headers

A threaded build copies one file of `scripts/browser/threads/` next to the host page besides the loader every site gets (`ferroui-loader.js`, below), and uses the service worker every site has (since B2.2 of `browser-render-worker.md`; before it the isolation had a worker of its own, `ferroui-coi-sw.js`):

- **`ferroui-threads.js`**, the check. A host page written for threads imports it and calls `ensureCrossOriginIsolated()` before it creates the module. In an isolated page (`self.crossOriginIsolated`) it resolves to `true` and does nothing else. Otherwise it registers the service worker, waits until it is active and reloads the page once. If that is not possible (no secure context, no service workers, registration refused) or the page is still not isolated after the reload, it replaces the content of the page with a message that names the cause and the two headers, and resolves to `false`: the page then does not create the module, which would fail with an error about `SharedArrayBuffer` that names no cause. `{ register: false }` leaves the worker out for a host that sends the headers.
- **`ferroui-sw.js?coi=1`**, the service worker of the platform (`webapp/modules/ferroui-sw.ts`) registered with a parameter that switches its second part on. It then answers every request of the pages in its scope that is not a download of the save picker polyfill, the request for the page itself included, by fetching the response and handing it on with `Cross-Origin-Opener-Policy: same-origin`, `Cross-Origin-Embedder-Policy: require-corp` and `Cross-Origin-Resource-Policy: cross-origin` added. That is the only way to isolate a page on a host that cannot set headers, such as GitHub Pages. The part is written for this repository (about twenty lines), after the pattern known as `coi-serviceworker`. Registered without the parameter the worker adds nothing.

Limits of the service worker:

- **The first load reloads once.** The page that registers the worker was itself loaded without it. A returning visitor has the worker and is isolated at the first response. The reload is counted in session storage so that it cannot repeat; where session storage is not available the page asks for a manual reload instead.
- **No isolation where service workers are not available**: private windows of browsers that disable them there, embedded web views without them, a user setting, and any page that is not a secure context (plain HTTP on a host other than localhost). The page shows the message.
- **A forced reload bypasses the worker** and gives a page that is not isolated; a normal reload restores it.
- **Resources of other origins.** Under `require-corp` a resource of another origin is refused unless it is fetched with CORS or its server sends `Cross-Origin-Resource-Policy: cross-origin`. The worker cannot change an opaque response. The catalog's own site loads everything from its origin; an application that embeds third-party content (the native control host with an `iframe`) has to check this.
- **One worker per scope.** A scope has one service worker, and the streamed saves of the polyfill (section 16, B6) need one for the same scope, the directory of the site. That is why the isolation is a part of the platform's worker and not a worker of its own: an application that sets `register_ferro_service_worker` registers, in a module built with threads, the same address `ferroui-sw.js?coi=1` as the check, so the second registration changes nothing and a threaded site on a static host keeps both the isolation and the streamed saves (`storage_view.test.mjs` against a threaded site).

The test page is `src/Browser/FerroUI.Browser/examples/thread_spawn`. It uses nothing of the framework: `threadSpawnStart` starts a thread with `std::thread::Builder::spawn` that adds the numbers from 1 to 1000 and sends the sum over a channel, and the host page reads `threadSpawnState` from a timer and writes it into the element `result` (`atomics=true state=done value=500500 other_thread=true`). The main thread never waits, which is also the rule for the backend: a browser does not allow the main thread of a page to block. `thread_spawn.test.mjs` has three checks: the thread answers in a page isolated by the headers of the server, with no worker registered and one load; without the headers the worker is registered, the page loads twice and the thread answers; with `?ThreadsServiceWorker=false` and no headers the page shows the message and does not create the module. The example also builds without threads (the workspace checks cover it) and then reports `state=failed`.

The host pages of `themed_view`, `storage_view` and the catalog serve both builds. Since B2.8 they import the script of the module through `ferroui-loader.js` (`loadModule`), which reads from the script whether the module was built with threads (the export `ferrouiThreads`, which only the script of a threaded build has) and imports `ferroui-threads.js` and calls the check only then; a site built without threads makes no request for it.

### The site with both modules (B2.8)

A module built with threads cannot start at all in a page that is not cross-origin isolated, or in a browser that cannot hand a canvas to a worker, so a site for the public carries both modules and its page chooses. Written without a build; `browser-render-worker.md`, "B2.8", has the details, the decision table, what was tried and what is doubted.

- **`scripts/build-browser.sh <application> --both`** builds the site without threads (`target/browser/<application>`), the site with threads (`target/browser-threads/<application>`) and composes them with `scripts/browser/combine-site.mjs` into `target/browser-both/<application>`: the files of the site without threads; the script of the module with threads and its WebAssembly file under the same names in `threads/`; and `threads/ferroui.js`, one line that re-exports `../ferroui.js`, because the script of the module imports `./ferroui.js` and has to share the page's instance of it. The script modules of the platform, the service worker, the loader and the asset files are there once; the composition compares every file the two sites share byte for byte and fails when one differs. The site is the site without threads plus one more module.
- **The page of that site** has no preload element for either module and a `ferroui-modules` element that names the directory and the WebAssembly file. The loader reads it and decides before it requests anything of a module: the one with threads when the browser has `Atomics`, shared memory and `HTMLCanvasElement.prototype.transferControlToOffscreen`, a worker of it has `requestAnimationFrame` and `OffscreenCanvas` (asked of a probe worker once per session), and the page is cross-origin isolated or becomes so through `ferroui-sw.js?coi=1` and one reload; the module without threads otherwise, without a message. The reload is counted in session storage, and a page that is still not isolated after it is recorded for the session and gets the module without threads. Then the loader preloads the WebAssembly file of the module it chose and imports its script, so no page load downloads both.
- **`?Threads=false`** forces the module without threads and **`?Threads=true`** the one with threads (which still needs the isolation). `?RenderThread=false` is the application's and keeps a module built with threads on one thread. `globalThis.ferrouiModule` says what was chosen and why.
- **`scripts/browser/tests/site_loader.test.mjs`** opens a composed site of the catalog or of `themed_view` in ten ways (with the headers, without them, forced either way, with what the browser is asked removed, without service workers, never isolated) and asserts the module, the thread that draws, the loads of the page and that no file of the other module was requested.
- **CI** builds and tests the threaded examples and the threaded catalog in a job of its own (`browser-threads`) beside the job of the build without threads, and a third job composes the sites with both modules from the sites of the two and runs the loader test. **The Pages workflow** publishes the composed catalog. What to check by hand on the published host is listed in `browser-render-worker.md`, "B2.8".

### Not verified, most likely to fail first

1. **wasm-bindgen with threads on Emscripten.** `-sWASM_BINDGEN` makes `emcc` merge the glue of wasm-bindgen into the script of the module, and each worker of the pool loads that script. Whether the glue initialises correctly in a worker, and whether a module of the framework, whose glue imports `./ferroui.js` (code written for a page, not for a worker), loads in one, is unknown. `thread_spawn` has two exports and no imports, the smallest case.
2. **The nightly pin** (above), and whether the workspace builds on it without new warnings turned errors.
3. **`-Zbuild-std` with the `browser` profile** (thin LTO, `opt-level = "z"`) and with `--locked`.
4. **`-sENVIRONMENT=web,worker` given after `-sENVIRONMENT=web`**: the later setting should win.
5. **Memory growth with threads.** Settled in B2.2 (`browser-render-worker.md`, "B2.2"): the script side of the platform reads the memory through `FerroExports.heapU8()`, a view made from the memory object at each use, and the threaded build is linked with a memory that does not grow (`FERROUI_BROWSER_THREAD_MEMORY_MB`), because the wasm-bindgen glue writes through a view it does not renew.
6. **Module size and start-up.** The pool workers each compile or receive the module before the application starts. Measured in section 22: the module with threads is not larger, and the first frame is 20 to 25 ms later with a GPU.
7. **Browsers other than Chrome.** As everywhere in this document (section 16, B9b).
8. **The Skia binaries of the mode** (2026-10-09). `scripts/browser/skia-threads-shim.sh` was written without being run: its downloads, `gn gen` on a Skia source without its third-party checkouts, the compile of the shim and the link without `--no-check-features` are listed with their doubts in `browser-render-worker.md`, "Skia shim". `setup.sh --threads` now also needs `python3` and network access to crates.io, github.com and chrome-infra-packages.appspot.com.

## 22. Rendering from a worker: measurements (B3) (2026-10-09)

Stage B3 of `render-thread.md`: what the render thread of section 21 buys and what it costs. Everything in this section is **[M]**, measured on this branch against the sites `scripts/build-browser.sh themed_view --both` and `scripts/build-browser.sh control-catalog-browser --both` wrote. The conclusions and the recommendations are in `browser-render-worker.md`, "B3".

### Method

- **Machine.** Apple M3 Pro, 11 cores, 18 GB, macOS 26.6. Node 24.21.0.
- **Browser.** Chrome 154.0.8037.98, headless: `--headless=new --no-first-run --no-default-browser-check --no-sandbox --hide-scrollbars --force-device-scale-factor=1 --force-color-profile=srgb`, a fresh profile directory for every run. `first-frame.mjs` and `frame-times.mjs` add `--ignore-gpu-blocklist`. The frame rate limit of the browser is kept everywhere (60 animation frames a second).
- **Rasteriser.** Every measurement twice: with the software rasteriser the scripts always used (`--enable-unsafe-swiftshader --use-angle=swiftshader`; WebGL reports "SwiftShader"), and with the GPU of the machine (`--use-angle=metal`; WebGL reports "ANGLE Metal Renderer: Apple M3 Pro"). The scripts take `--angle <backend>`, and the harness the environment variable `FERROUI_BROWSER_ANGLE`.
- **Configurations.** *Without threads*: `target/browser/<application>`. *Render thread*: `target/browser-threads/<application>`, served with the two headers of cross-origin isolation. *One thread*: the same module with `?RenderThread=false`, which separates what the threaded build costs from what the render thread gains. For the first frame also the site with both modules, `target/browser-both/<application>`: *loader, headers* (served with the headers) and *loader, service worker* (served without: the loader registers the service worker and reloads the page once).
- **Runs.** Five runs of every configuration, alternating (run 1 of each configuration, then run 2 of each), so that a change of the load of the machine falls on all of them. A value is the **median, with the smallest and the largest run in brackets**. The server is local and not throttled: nothing here measures a network.
- **Load.** The machine was shared with other work (Rust builds of other checkouts, system services). The runner reads the load average of the last minute before every run and waits while it is 12 or more. Over the runs below it was between 5.1 and 13.6, with one exception that is marked. Four headless browsers that earlier test runs had left behind, each using a processor, were stopped before the series. Processor times of a thread are robust against this; wall-clock times are not, and where the spread of a row is wider than the difference between two rows, no conclusion is drawn from it.
- **How to repeat.** `node scripts/browser/measure-render-thread.mjs --out results.json` runs everything and prints the tables (`--report results.json` prints them again); it calls the scripts named below with `--json`. Each script describes its measurement in its header.

What the scripts measure:

| Script | Measures | How |
|---|---|---|
| `first-frame.mjs --phases --trace [--isolated]` | The phases of a page load and the first frame | A script in the page: resource timing, `WebAssembly.instantiateStreaming` replaced by its two halves, the marks of the host page, the first draw call and the animation frame after it. **New:** a view a render thread draws makes no draw call the page sees, so its first frame is the moment the module reports one (`frames` of `catalogRendering` or `themedViewRendering`, asked every 4 ms); a page that reloads itself is followed, and times count from the first navigation; the long tasks of the page; and, from a trace of the browser, the processor time and the longest task of each thread up to the first frame |
| `scroll-profile.mjs --trace` | Scrolling the TableView page: 60 wheel events of 120 pixels, 50 ms apart, 30 down and 30 up, 1280 x 900 (the scenario of `performance/README.md`) | A trace of the browser: the tasks of the thread of the page, of the workers (the render thread is one) and of the main thread of the GPU process, with their processor time; the time the thread of the page was in tasks from one wheel event to the next |
| `scroll-profile.mjs --latency` | From a wheel event to the frame that shows it | After each wheel event the view is asked for a frame (`catalogRequestFrame`) and `catalogFrameDrawn` is asked without pause; the time from the dispatch of the event in the page to the answer. "Drawn" is when the thread that renders has finished the frame, not when the display shows it |
| `frame-times.mjs --frame-rate-limit --trace` | A page of the catalog for some seconds: how long the thread of the page is blocked, and the animation frames of the thread that renders | The tasks of the thread of the page from a trace (their share of the time, the longest); a timer of the page every 4 ms (a longer gap is time the page could run nothing; "blocked" sums what exceeds 5 ms); the start of every animation frame callback of the thread that renders (in the worker, through a second DevTools session) |
| `frame-times.mjs --scenario start` | The first 6 s of the page | A trace from before the page exists: the animation frames of every thread, and for each gap over 100 ms how long that thread was in tasks of its own (the rest it waited for an animation frame it had asked for) |
| `catalog-memory.mjs` | The memory of the module over the tour of thirteen pages | `catalogMemory`, as the last check of `control_catalog.test.mjs` |
| `module-sizes.mjs` | Sizes | unchanged |

### First frame

Milliseconds from the start of the first navigation. "First frame" is the animation frame after the first draw call where the page draws, and the first frame the module reports where a render thread draws. `runMain` returned and the splash screen closed are given for the catalog because they differ in kind between the configurations (below).

**The catalog, GPU (Metal).** Load 8.5 to 10.4.

| Configuration | Module downloaded | Runtime created (with threads: the pool started) | `runMain` returned | Splash closed | **First frame** | Long tasks of the page before it, sum | Longest task of the page | Longest task of a worker |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| without threads | 42 (40 to 51) | 99 (96 to 105) | 491 (484 to 504) | 607 (597 to 618) | **684 (673 to 697)** | 616 (596 to 627) | 415 (387 to 445) | - |
| render thread | 93 (46 to 102) | 119 (110 to 129) | 493 (486 to 503) | 605 (599 to 616) | **708 (697 to 725)** | 482 (481 to 485) | 379 (378 to 380) | 196 (194 to 198) |
| one thread | 48 (43 to 50) | 121 (117 to 126) | 503 (499 to 507) | 620 (618 to 628) | **694 (691 to 702)** | 565 (563 to 569) | 386 (385 to 387) | 7 (6 to 7) |
| loader, headers | 72 (59 to 119) | 138 (121 to 146) | 511 (491 to 516) | 625 (601 to 628) | **719 (698 to 732)** | 478 (477 to 485) | 375 (374 to 380) | 196 (194 to 200) |
| loader, service worker (2 page loads; the second starts at 50 (49 to 52)) | 159 (152 to 167) | 178 (172 to 189) | 549 (542 to 564) | 661 (654 to 677) | **756 (751 to 770)** | 480 (477 to 484) | 375 (374 to 380) | 197 (193 to 198) |

**The catalog, software rasteriser.** Load 9.8 to 13.6.

| Configuration | Module downloaded | Runtime created | `runMain` returned | Splash closed | **First frame** | Long tasks of the page before it, sum | Longest task of the page | Longest task of a worker |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| without threads | 38 (34 to 74) | 134 (103 to 155) | 2595 (2401 to 3221) | 2782 (2583 to 3366) | **3241 (3083 to 4047)** | 3056 (2519 to 3259) | 2509 (2347 to 3122) | - |
| render thread | 276 (231 to 362) | 334 (314 to 472) | 719 (713 to 911) | 841 (834 to 1044) | **2948 (2765 to 4455)** | 517 (503 to 636) | 397 (390 to 446) | 1977 (1970 to 3271) |
| one thread | 265 (261 to 360) | 336 (286 to 455) | 2649 (2608 to 5667) | 2823 (2768 to 5823) | **3148 (3030 to 6259)** | 3188 (3050 to 6243) | 2328 (2301 to 5217) | 6 (6 to 7) |
| loader, headers | 285 (266 to 313) | 356 (323 to 407) | 744 (717 to 809) | 869 (838 to 943) | **3024 (2694 to 3470)** | 520 (504 to 582) | 400 (388 to 446) | 2006 (1894 to 2231) |
| loader, service worker (2 page loads; the second starts at 73 (47 to 92)) | 334 (300 to 404) | 353 (319 to 425) | 744 (712 to 832) | 876 (832 to 1001) | **3268 (2988 to 3722)** | 518 (508 to 571) | 398 (396 to 412) | 2089 (1822 to 2681) |

**`themed_view`.** Load 8.6 to 10.3 (Metal) and 6.3 to 9.7 (software).

| Configuration | First frame, Metal | Splash closed, Metal | Long tasks of the page, Metal | First frame, software | Splash closed, software | Long tasks of the page, software | Longest task of a worker, software |
|---|---:|---:|---:|---:|---:|---:|---:|
| without threads | **311 (308 to 329)** | 257 (253 to 268) | 236 (233 to 247) | **2742 (2543 to 3841)** | 2368 (2336 to 3581) | 2634 (2462 to 3750) | - |
| render thread | **332 (330 to 336)** | 263 (262 to 267) | 168 (168 to 171) | **2568 (2353 to 3451)** | 439 (434 to 480) | 170 (167 to 179) | 1907 (1893 to 2919) |
| one thread | **333 (329 to 340)** | 278 (274 to 282) | 236 (231 to 240) | **2670 (2554 to 3619)** | 2380 (2343 to 2660) | 2396 (2279 to 3326) | 5 (4 to 6) |
| loader, headers | **343 (338 to 352)** | 274 (270 to 282) | 167 (165 to 167) | **2522 (2399 to 2574)** | 460 (446 to 480) | 171 (166 to 187) | 1923 (1820 to 2044) |
| loader, service worker | **392 (386 to 395)** | 322 (316 to 324) | 166 (164 to 168) | **2543 (2409 to 3363)** | 471 (455 to 490) | 168 (166 to 184) | 1948 (1859 to 2313) |

Processor time up to the first frame of the catalog, from the trace (Metal; the software rasteriser gives the same within 12 %): the thread of the page 624 ms (621 to 635) without threads, 583 ms (569 to 587) with the render thread, 634 ms (633 to 639) on one thread; the workers 0, 101 ms (93 to 103) and 26 ms (25 to 29); the main thread of the GPU process 76 to 80 ms in all three.

What the tables say:

- **With a GPU the render thread delays the first frame by 20 to 25 ms** (the catalog 708 against 684 ms, `themed_view` 332 against 311 ms), and the threaded build alone, on one thread, by 10 to 22 ms. The pool of two workers is created in about 20 ms ("runtime created" is 10 to 22 ms after the module is instantiated; 1 ms without threads).
- **The site with both modules** costs 11 ms more than the site with the module with threads alone when the server sends the headers (the module is requested by the loader, not preloaded by the page), and **the service worker route with its reload costs 37 to 49 ms more than that** on a local server: 756 ms against 684 ms for the catalog from the first navigation, 392 against 311 ms for `themed_view`. The second load starts 50 ms after the first. On a real network the reload adds the round trips of the page and its scripts, which this does not measure.
- **Under the software rasteriser the first frame takes 2.5 to 3.3 s in every configuration, and about 2 s of it is one task of the thread that renders that uses almost no processor**: the longest task is 2.3 to 2.5 s on the thread of the page (which used 0.7 s of processor in all up to the first frame) or 2.0 s on the worker (which used 0.1 s). The thread waits in its first frame for the GPU process. With Metal the same task is 0.2 s. The medians of the configurations with the render thread are 0.1 to 0.3 s lower than the others, and the ranges of the runs overlap: no difference is concluded. **First-frame figures taken with the software rasteriser (the earlier sections of this document, CI) say little about a machine with a GPU.**
- **Where the wait happens is what the render thread changes.** The long tasks of the thread of the page before the first frame sum to 3.1 s without threads and 0.5 s with the render thread under the software rasteriser (the longest 2.5 s against 0.4 s), and to 0.62 s against 0.48 s with Metal.
- **The splash screen closes before the first frame is drawn, and with the render thread long before it under the software rasteriser**: 841 ms against a first frame at 2948 ms in the catalog (439 against 2568 ms in `themed_view`). The splash is closed by the first animation frame of the top-level on the thread of the page (`ferro_view.rs`, as upstream), which on one thread is the frame that draws and with a render thread is not. For those two seconds the page shows an empty canvas and input hits nothing. With Metal the gap is 0.1 s (605 against 708 ms). The catalog starts prefetching the files of its pages when the splash closes (`page-assets.js`), so with the render thread the prefetch of 23 MB starts before the first frame.
- `runMain` returns after 0.7 s with the render thread under the software rasteriser and after 2.6 s without, for the same reason: on one thread the first show draws inside it.
- Not explained: under the software rasteriser the response of the module ends about 230 ms later in the two configurations of the module with threads (265 to 285 ms against 38 ms), also on one thread; with Metal the difference is 6 to 50 ms. It is over before the application starts in either case.

### Scrolling the TableView page

60 wheel events. Processor time of the tasks of each thread from the first wheel event until 350 ms after the last.

| Rasteriser, configuration | Page thread per wheel event, ms | Page thread in tasks between two events: median ms | p95 ms | Longest task ms | Page thread, total ms | Workers, total ms | Both ms | GPU process main thread ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Metal, without threads | **10.3 (9.67 to 10.5)** | 9.83 (9.15 to 10.1) | 14.1 (13.7 to 14.9) | 22.1 (17.4 to 24.2) | 619 (580 to 632) | 0 | 619 (580 to 632) | 71 (65 to 72) |
| Metal, render thread | **7.09 (6.35 to 7.28)** | 6.51 (5.65 to 7.27) | 9.05 (8.80 to 9.57) | 26.0 (23.5 to 27.8) | 425 (381 to 437) | 192 (179 to 202) | 618 (560 to 639) | 66 (57 to 72) |
| Metal, one thread | **10.3 (8.86 to 10.5)** | 9.25 (8.41 to 10.6) | 14.4 (9.93 to 14.8) | 18.5 (18.1 to 24.1) | 617 (532 to 628) | 0 | 617 (532 to 628) | 68 (60 to 71) |
| software, without threads | **9.34 (8.53 to 9.96)** | 9.00 (8.26 to 9.20) | 11.2 (9.69 to 15.6) | 17.9 (17.3 to 18.9) | 561 (512 to 598) | 0 | 561 (512 to 598) | 97 (91 to 105) |
| software, render thread | **6.98 (5.87 to 7.51)** | 6.59 (5.65 to 6.80) | 8.37 (6.54 to 12.2) | 19.7 (18.3 to 22.0) | 419 (352 to 450) | 195 (164 to 215) | 614 (517 to 665) | 99 (89 to 105) |
| software, one thread | **9.36 (8.53 to 10.3)** | 9.01 (8.31 to 9.88) | 10.5 (9.66 to 15.6) | 19.8 (17.6 to 22.2) | 562 (512 to 621) | 0 | 562 (512 to 621) | 96 (89 to 102) |

Load 5.5 to 9.0 (Metal) and 10.1 to 11.9 (software). Every run had one task of the thread of the page over 16.7 ms and none over 50 ms.

From a wheel event to the frame that shows it (a separate series; load 5.4 to 8.1 and 8.5 to 12.0):

| Rasteriser, configuration | Median ms | p95 ms | Longest ms | Frames drawn for the 60 events |
|---|---:|---:|---:|---:|
| Metal, without threads | 33.6 (33.5 to 33.7) | 35.1 (33.7 to 35.4) | 48.3 (33.9 to 50.6) | 120 |
| Metal, render thread | 33.5 (33.4 to 33.6) | 35.1 (33.6 to 35.2) | 50.2 (49.6 to 50.6) | 92 (91 to 94) |
| Metal, one thread | 33.6 (33.6 to 33.6) | 33.8 (33.7 to 34.6) | 50.1 (50.0 to 50.1) | 120 |
| software, without threads | 33.6 (33.5 to 33.6) | 33.8 (33.7 to 35.3) | 50.1 (50.0 to 50.3) | 120 |
| software, render thread | 33.5 (33.5 to 33.6) | 33.7 (33.6 to 35.0) | 50.2 (50.2 to 51.4) | 92 (91 to 92) |
| software, one thread | 33.6 (33.6 to 33.6) | 33.9 (33.6 to 35.3) | 50.1 (49.0 to 50.2) | 120 |

- **The thread of the page is busy 7.0 to 7.1 ms per wheel event with the render thread against 9.3 to 10.3 ms without: 25 % less with the software rasteriser and 31 % less with Metal.** The 190 ms that left it are the 190 ms the worker spends: the "compositor render and Skia, 25 %" of `performance/README.md`. What stays is layout, the virtualizing panel and the commit.
- **The total is the same**: the two threads together use what one thread used (618 against 619 ms with Metal; 614 against 561 ms with the software rasteriser, where the ranges overlap).
- **The threaded build costs nothing here**: the module with threads on one thread equals the module without (10.3 and 10.3 ms; 9.36 and 9.34 ms).
- **The longest task of the thread of the page is not shorter** (18 to 26 ms in every configuration): it is a layout pass, not rendering.
- **The delay from input to frame is the same in all six rows: two frame intervals in the median (33.5 ms), three at most (50 ms).** Risk 11 of `browser-render-worker.md` (one frame more of latency) does not show. In that series the render thread drew 92 frames where the page drew 120: commits that arrive between two animation frames of the worker are drawn as one frame.

### How long the thread of the page is blocked

Three scenes of the catalog at 1280 x 800, 60 animation frames a second. "In tasks" is the share of the time the thread of the page was running a task; "blocked" is what the gaps of the 4 ms timer of the page exceed 5 ms by, summed.

**The Home page, whose banner animates, drawn in software (`?RenderingMode=Software2D`), for 8 s.** Skia rasterises on the processor and a frame costs 13.3 ms of the thread that renders in every configuration. Load 6.6 to 8.6 and 7.7 to 10.2.

| Rasteriser of the browser, configuration | Page thread in tasks | Tasks of the page over 8 ms | Longest task ms | 4 ms timer: p99 gap ms | Blocked, of 8000 ms | Workers, processor ms | Frames drawn per second |
|---|---:|---:|---:|---:|---:|---:|---:|
| Metal, without threads | **82.0 % (81.4 to 83.0)** | 481 (481 to 482) | 14.6 (13.9 to 22.4) | 18.2 (17.2 to 18.4) | 5313 (5242 to 5346) | 0 | 60.0 |
| Metal, render thread | **2.4 % (2.3 to 2.5)** | 0 | 1.19 (1.04 to 1.76) | 5.21 (5.20 to 5.24) | 24 (17 to 33) | 6423 (6376 to 6442) | 60.0 (59.2 to 60.1) |
| Metal, one thread | **81.8 % (81.6 to 82.5)** | 482 (480 to 482) | 14.7 (14.1 to 24.3) | 17.9 (17.1 to 18.4) | 5297 (5254 to 5348) | 0 | 60.0 |
| software, without threads | **81.6 % (81.0 to 81.8)** | 483 (481 to 485) | 16.0 (14.0 to 26.6) | 17.9 (17.1 to 18.2) | 5298 (5260 to 5382) | 0 | 60.1 (59.9 to 60.4) |
| software, render thread | **2.6 % (2.3 to 2.8)** | 0 | 1.08 (0.80 to 1.14) | 5.25 (5.25 to 5.28) | 29 (26 to 30) | 6409 (5186 to 6432) | 59.5 (48.1 to 59.9) |
| software, one thread | **81.2 % (80.8 to 82.1)** | 484 (480 to 485) | 15.7 (14.1 to 20.2) | 18.2 (17.3 to 18.3) | 5309 (5270 to 5334) | 0 | 60.3 (59.8 to 60.4) |

**The same page in WebGL2, for 8 s.** A frame costs the thread that renders 0.6 to 1.0 ms on this machine: the page is not expensive to draw here, and nothing in the catalog that animates by itself is. Load 5.7 to 7.5 (Metal). The software rasteriser row was measured while the load rose to 125 (other work started during the series): its spread is given, and only the share of the thread of the page, a processor time, is used.

| Rasteriser, configuration | Page thread in tasks | Longest task ms | Blocked, of 8000 ms | Workers, processor ms | Frames drawn per second |
|---|---:|---:|---:|---:|---:|
| Metal, without threads | **10.0 % (9.0 to 11.5)** | 3.40 (3.11 to 3.77) | 73 (61 to 126) | 0 | 60.0 |
| Metal, render thread | **3.8 % (2.8 to 4.3)** | 1.59 (1.18 to 2.16) | 44 (39 to 49) | 553 (359 to 597) | 60.1 |
| Metal, one thread | **10.2 % (7.6 to 11.2)** | 3.42 (1.88 to 3.86) | 73 (31 to 97) | 0 | 60.0 |
| software, without threads (load 8.9 to 125.6) | **7.4 % (4.9 to 7.7)** | 2.46 (1.86 to 3.76) | 41 (35 to 64) | 0 | 48.5 (27.0 to 60.1) |
| software, render thread (the same) | **2.6 % (2.3 to 3.6)** | 0.99 (0.43 to 2.15) | 42 (31 to 47) | 370 (320 to 421) | 59.7 (46.4 to 60.1) |
| software, one thread (the same) | **7.9 % (6.2 to 8.5)** | 2.12 (1.73 to 2.29) | 37 (29 to 48) | 0 | 60.0 (50.1 to 60.1) |

**Page transitions for 10 s (WebGL2)**: the drawer entries Buttons and Slider clicked in turn, one every 1.2 s; each click builds a page and runs the transition of the navigation page. Load 5.1 to 10.0 and 7.6 to 10.4.

| Rasteriser, configuration | Page thread in tasks | Longest task ms | Tasks over 50 ms | Blocked, of 10000 ms | Animation frames of the thread that renders: gaps over 33 ms | Their excess over 33 ms, summed |
|---|---:|---:|---:|---:|---:|---:|
| Metal, without threads | 9.3 % (8.5 to 10.0) | 64.6 (58.4 to 66.7) | 3 | 586 (514 to 607) | 4 | 94 ms (87 to 102) |
| Metal, render thread | 6.8 % (5.4 to 7.1) | 66.8 (54.2 to 72.2) | 3 (3 to 4) | 512 (443 to 520) | **0** | **0 ms** |
| Metal, one thread | 9.7 % (8.0 to 10.3) | 70.9 (53.9 to 72.2) | 3 (3 to 4) | 579 (488 to 600) | 4 | 103 ms (81 to 129) |
| software, without threads | 9.1 % (8.1 to 9.6) | 67.3 (56.9 to 71.3) | 3 (2 to 3) | 560 (498 to 593) | 6 (5 to 6) | 174 ms (128 to 187) |
| software, render thread | 7.0 % (6.4 to 7.2) | 71.8 (57.1 to 73.5) | 4 (3 to 4) | 514 (457 to 538) | **1 (1 to 2)** | **45 ms (40 to 58)** |
| software, one thread | 9.5 % (9.1 to 9.8) | 69.0 (63.5 to 73.9) | 4 (3 to 4) | 580 (554 to 600) | 5 (5 to 8) | 175 ms (151 to 208) |

- **Where drawing is expensive for the processor, the render thread frees the thread of the page almost entirely**: in Software2D it is in tasks 2.5 % of the time instead of 82 %, with no task over 8 ms instead of 480 of them in 8 s (one per frame, 13.6 ms each), at the same 60 frames a second.
- In WebGL2 a frame is cheap on this machine, and the gain is in proportion: 3.8 % against 10.0 %.
- **A page transition blocks the thread of the page as before**: three or four tasks of 55 to 74 ms in 10 s in every configuration. That is building the page (the run-time loading of its markup, layout), which stays on the thread of the page. What the render thread changes is that **the view keeps its animation frames meanwhile**: with Metal no gap over 33 ms on the render thread against four per run where the page draws.

### The rasteriser: animation frames that are withheld

B2.7 found that under the software rasteriser a worker gets no animation frame for 120 to 630 ms after frames that are expensive to present, and not with Metal. Measured here in two ways.

**While the catalog draws steadily** (the tables above: 8 s of the Home page in two modes, 10 s of transitions): no gap over 250 ms between two animation frames of the thread that renders in any configuration with either rasteriser, in any run with a load under 12. With Metal no gap over 33 ms on the render thread at all. With the software rasteriser the render thread had a median of 1 to 3 gaps over 33 ms per run (73 in one run of the Software2D scene) and its longest gap was 35 to 125 ms; the thread of the page, where it draws, had a median of 0 to 6 and a longest gap of 17 to 107 ms.

**The first 6 s of the catalog**, from the start of the navigation (the first frames are the expensive ones). Gaps over 100 ms between two animation frames of a thread, and how much of them the thread was in tasks of its own; the rest it had asked for an animation frame and was given none. Load 8.3 to 11.9 and 8.5 to 11.1.

| Rasteriser, configuration, thread | Gaps over 100 ms | Over 250 ms | Their sum ms | Of it busy ms | **Of it waiting ms** | **Longest wait ms** | Frames drawn in the 6 s |
|---|---:|---:|---:|---:|---:|---:|---:|
| software, without threads, the page (it draws) | 3 (2 to 4) | 1 (1 to 3) | 1082 (902 to 1954) | 420 (278 to 624) | **804 (523 to 1330)** | **400 (371 to 564)** | 111 (17 to 143) |
| software, one thread, the page (it draws) | 4 (3 to 5) | 2 (2 to 3) | 1523 (932 to 4068) | 24 (12 to 2757) | **1079 (918 to 1499)** | **566 (375 to 654)** | 144 (76 to 160) |
| software, render thread, the worker (it draws) | 4 (3 to 5) | 3 (3 to 4) | 3334 (2824 to 3833) | 1930 (1749 to 2345) | **1339 (1075 to 1488)** | **484 (332 to 650)** | 136 (102 to 171) |
| software, render thread, the page (it does not draw) | 5 (4 to 7) | 2 (1 to 3) | 1499 (834 to 1773) | 43 (21 to 552) | **980 (813 to 1611)** | **398 (354 to 516)** | |
| Metal, without threads, the page (it draws) | 2 | 1 | 522 (509 to 550) | 410 (404 to 417) | **113 (100 to 133)** | **101 (100 to 121)** | 316 (312 to 317) |
| Metal, one thread, the page (it draws) | 2 | 1 | 508 (497 to 674) | 402 (392 to 508) | **108 (105 to 166)** | **102 (100 to 163)** | 316 (291 to 317) |
| Metal, render thread, the worker (it draws) | 1 | 0 | 200 (200 to 233) | 188 (186 to 214) | **14 (5 to 19)** | **14 (5 to 19)** | 316 (307 to 317) |
| Metal, render thread, the page (it does not draw) | 2 | 1 | 486 (483 to 566) | 384 (378 to 446) | **105 (101 to 120)** | **99 (95 to 113)** | |

- **The delay is real and it is the rasteriser's, not the worker's.** Under the software rasteriser every thread of the page waits for animation frames it asked for during the first seconds: 0.8 to 1.3 s in all, 0.4 to 0.57 s at the longest, whether it is the worker that draws, the thread of the page that draws, or the thread of the page beside a worker that draws. The ranges of the three overlap. What B2.7 saw on the worker happens to a page on one thread as well; there it went unnoticed, because the thread that would have clicked was the one that waited.
- **With Metal the worker waits 14 ms in all**, and a thread of the page about 100 ms once, in every configuration.
- In 6 s the catalog draws 111 to 144 frames under the software rasteriser and 316 with Metal: the start is 2.3 s longer and the frames after it are withheld for about another second.

### Size

`module-sizes.mjs`, megabytes of 1,000,000 bytes.

| File | Raw | gzip -9 | brotli -11 |
|---|---:|---:|---:|
| catalog, module without threads (`control_catalog_browser.wasm`) | 39.38 MB | 11.72 MB | 7.28 MB |
| catalog, module with threads | 39.15 MB | 11.67 MB | 7.24 MB |
| catalog, script of the module without threads | 181.6 kB | 42.4 kB | 34.6 kB |
| catalog, script of the module with threads | 197.1 kB | 47.2 kB | 38.3 kB |
| `themed_view`, module without threads | 30.45 MB | 9.58 MB | 5.95 MB |
| `themed_view`, module with threads | 30.23 MB | 9.54 MB | 5.94 MB |
| `themed_view`, script without and with threads | 182.4 and 197.9 kB | 42.3 and 47.0 kB | 34.5 and 38.2 kB |
| `ferroui-loader.js` (every site) | 14.6 kB | 4.6 kB | 3.9 kB |
| `ferroui-threads.js` (a site with the module with threads alone) | 4.8 kB | 1.8 kB | 1.5 kB |
| the asset files of the catalog (94) | 24.03 MB | 20.72 MB | |

| Site | Raw | gzip -9 | brotli -11 |
|---|---:|---:|---:|
| catalog without threads | 63.71 MB | 32.52 MB | 27.36 MB |
| catalog with threads | 63.49 MB | 32.47 MB | 27.32 MB |
| catalog with both modules | 103.05 MB | 44.23 MB | 34.64 MB |
| `themed_view` without threads, with threads, with both | 30.71, 30.51 and 61.14 MB | 9.65, 9.61 and 19.23 MB | 6.01, 6.00 and 11.99 MB |

**The module with threads is not larger: it is 0.6 % smaller raw and 0.4 % smaller with gzip.** Its script is 15.5 kB larger raw (4.8 kB with gzip). The site with both modules is the site with one plus one module: 39.3 MB raw, 11.7 MB with gzip. A visitor downloads one module, so what a visit transfers is that of a site with one module plus the loader.

### Memory

`catalog-memory.mjs`: the tour of thirteen pages of the catalog with the prefetch on, two runs each, software rasteriser (the memory of the module does not depend on it; load 6.5 to 11.7). The end of the dynamic memory of the module, in MB of 1,048,576 bytes.

| Configuration | At the start | At the end | Peak | Size of the memory |
|---|---:|---:|---:|---:|
| without threads | 35.1 | 125 (123 to 126) | 125 (123 to 126) | 131, grown to |
| render thread | 59.5 (59.3 to 59.8) | 128 | 128 | 512, fixed |
| one thread | 35.0 | 126 (125 to 126) | 126 (125 to 126) | 512, fixed |

The render thread uses 24.5 MB at the start that the same module on one thread does not, and 2 MB more at the end of the tour: what it takes at the start the tour later needs anyway. The fixed 512 MB is four times the peak. What the browser holds outside the memory of the module (the compiled code, the WebGL contexts, the canvases, the two workers of the pool) is not in these numbers and was not measured.

**The whole catalog (2026-10-09, after B3).** `catalog-memory.mjs --all`: every page the catalog offers in a browser and that can be opened (72 of 74), each scrolled and its demos opened, the prefetch on, two runs each; the method, the pages left out and what follows from it are in `browser-render-worker.md`, "B3 follow-ups".

| Configuration | At the start | At the end | Peak | Size of the memory |
|---|---:|---:|---:|---:|
| without threads | 35.1, 35.1 | 286.0, 287.3 | 286.0, 287.3 | 326.6, grown to |
| one thread | 35.0, 35.1 | 285.6, 286.9 | 285.6, 286.9 | 512, fixed |
| render thread | 59.8, 59.8 | 288.7, 288.6 | 288.7, 288.6 | 512, fixed |
| render thread, the catalog twice in one session (`--passes 2`) | 59.8 | 470.4 | 470.4 (288.8 after the first pass) | 512, fixed |

The fixed 512 MB is 1.77 times the peak of one pass, and a page that is visited again costs again: the memory grows with the session in every configuration. The default was not changed.

### Memory at the start (#760)

The build without threads is linked with a memory of 64 MB (`-sINITIAL_MEMORY=64MB` in
`.cargo/config.toml`), and grows from there with Emscripten's geometric step (a fifth of the size,
at most 96 MB a growth). Before, the size was what Emscripten computes when none is given (its
heap of 16 MB above the static data and the stack of 8 MB), below the 35.1 MB the catalog holds at
its start (the table above), so the start grew the memory.

- **What a growth is.** The allocator of the module asks Emscripten for more heap
  (`emscripten_resize_heap`), which grows the memory by the larger of what was asked and its step
  (`WebAssembly.Memory.prototype.grow`) and renews its views of the memory. A growth is one call
  out of the module whatever the allocation, so the number of growths follows the step, not the
  number of allocations: from 64 MB to the 287 MB of the whole catalog at the default step is nine
  growths by arithmetic (`64 x 1.2^9 = 330`).
- **Why 64 MB.** The start of the catalog fits with room to spare, and 64 MB is a quarter of the
  peak of the catalog: a page that never needs more does not reserve more. Pages of a memory that
  are never written cost no physical memory in the browsers this was written for; the size a
  browser of a phone accepts is to be checked there.
- **The step stays Emscripten's.** A larger step reserves more for every page of an application
  to save a growth that is one call; nothing measured asks for it.
- **The build with threads** keeps its fixed memory (`FERROUI_BROWSER_THREAD_MEMORY_MB`, 512 MB
  by default): `scripts/build-browser.sh` gives its own `-sINITIAL_MEMORY` after the one of the
  file, and the later setting replaces the earlier one.
- **Counting.** `scripts/browser/memory-growth.mjs <site>` counts the growths of the memory, the
  pages they add and their time, up to the first frame of the view and a few seconds after it
  (`MEMORY_GROWTH_PROBE`, an init script that wraps `WebAssembly.Memory.prototype.grow`).

Not measured yet: the growths and their time at the start of the catalog and of the WinUI
gallery before and after this setting, the startup task before the first frame, and the
navigation-cost gate.

### Not measured

- **A network and the published host.** The server is local. The reload of the service worker route, the loader's later start of the download and the prefetch that starts early with the render thread all cost more on a network; `first-frame.mjs --throttle` with `--encoding` can measure the first two against a combined site.
- **Any browser but headless Chrome 154, and any other machine.** No phone, no slow processor, no integrated GPU of another vendor. Whether a phone accepts 512 MB of fixed memory is as open as before.
- **A frame on the screen.** "First frame" and "frame drawn" are when the thread that renders has finished the frame; when the display shows it was not measured in either mode.
- **A scene that is expensive to draw in WebGL.** Nothing in the catalog that animates by itself costs more than 1 ms a frame on this machine; the Software2D mode stands in for it.
- **Memory outside the module**, above.
- **The Home page in WebGL2 under the software rasteriser on a quiet machine**: the load rose during that series.
- **Why** the software rasteriser withholds animation frames, and what the GPU process does during the 2 s of the first frame: only that the threads of the page wait.

## 23. What a page switch uploads, and its gate (2026-11-13)

The WebGL surface is drawn with Skia's Ganesh, and Ganesh pays for a clip that is not a rectangle with every draw under it: the clip becomes a path, its coverage is rasterised on the processor into a mask of one channel, and the mask is uploaded as a texture. When the dirty area of a frame became the rectangles that changed instead of the window (`desktop-performance.md`, sections 9.53 and 9.54), a switch between pages of the catalog was drawn under a clip of a region and uploaded a mask for nearly every draw: 190 on the first visit of the Buttons page where the site before uploaded 34, with twenty times the pixels. The desktop, drawn with Graphite, showed nothing of it, and the published site was slower to show every page.

A render target now says whether its backend clips a region for every draw (`IRenderTarget::clips_regions_per_draw`; a Ganesh context does), and the frames of such a target are drawn one dirty rectangle at a time, each under a clip that is its rectangle (section 9.56 of `desktop-performance.md`, with the numbers).

The gate counts instead of timing, because the time of a switch in headless Chrome does not tell the two apart on a fast processor:

| File | What it does |
|---|---|
| `scripts/browser/gl-work.mjs` | An init script that counts the WebGL calls of the thread of the page: programs linked, draw calls, textures and their pixels, those of one channel (the masks), framebuffer binds and clears. |
| `scripts/browser/navigation-cost.mjs <folder or address>` | Walks Buttons, CheckBox and Home of the catalog three times and prints what each switch cost, first visit and shown again; `--gate` fails over the budget of a page (`BUDGET`), `--json` is what `scripts/perf/gate.py --only browser` reads. |
| `scripts/browser/tests/navigation_cost.test.mjs [folder or address]` | The regression test: every switch within the budget of its page, the frames drawn with WebGL on the thread of the page, a page shown again links no program (on WebGPU: no switch links a pipeline again; those linked for the first time are printed). |

The test runs in the browser job of every pull request (`ci.yml`), for both modules in `browser.yml`, and in `pages.yml` before the site is published: a site over its budget is not deployed. A module built with threads is measured with its frames drawn on the thread of the page (`RenderThread=false`), since the probe does not see the context of a worker. After a deployment the published site is checked with the same test and its address (`...?Threads=false`).

## 24. Brotli sites on gzip-only hosts (2026-12-02, #1550)

GitHub Pages compresses every response with gzip and never with brotli (section 19, "What GitHub Pages serves"). Brotli at quality 11 is about a third smaller than gzip for a WebAssembly module. `scripts/build-browser.sh --brotli` (opt-in) therefore lets the site carry the brotli file itself, and the page decodes it. A host that negotiates `Content-Encoding: br` itself (Cloudflare Pages, Netlify, most CDNs) gets the same bytes on the wire from the plain `.wasm` without any of this, and keeps the browser's own caching: such a site should be built without the option (docs/apps.md, section 6).

### How a brotli site works

| Piece | What it does |
|---|---|
| `src/Browser/FerroUI.Browser.Brotli` (`ferroui-browser-brotli`, not published) | The decoder: `brotli-decompressor` 5.0.3 (BSD-3-Clause or MIT) behind seven C functions, built for `wasm32-unknown-unknown` with the `browser` profile and symbols stripped. 196.9 kB, 89.7 kB with gzip, no imports. Its interface is a stream: chunks in, chunks out, the result codes `NeedsMoreInput`, `NeedsMoreOutput`, `ResultSuccess` and `ResultFailure`. |
| `ferroui-brotli.js` (next to the crate) | Wraps the module: `BrotliDecStream.dec(input, outputSize)`, one instance per stream (its memory goes with it), a `TransformStream` with 256 kB output chunks, a whole-buffer `decompress`, and `decodeStream`, which uses the browser's brotli `DecompressionStream` where `new DecompressionStream("brotli")` works (detected at run time; Node.js 24 has it, Chrome 158 does not). Errors name what failed: not brotli, bytes after the end, a truncated stream. |
| `scripts/browser/brotli-decoder.mjs <dir>` | Builds the decoder (`scripts/browser/setup.sh` adds the target) and writes `ferroui-brotli.wasm`, `ferroui-brotli.js` and `ferroui-brotli.LICENSE.txt` (the notice of the decoding library) into a directory. |
| `scripts/browser/brotli-site.mjs <site>` | The packaging that `--brotli` runs: each module becomes `<module>.wasm.br` (Node's zlib, quality 11, a 16 MB window), checked by decoding it again; the plain `.wasm` is removed unless `--keep-raw-wasm`; the decoder is added; the host page gets `<meta name="ferroui-wasm-encoding" content='{"encoding":"br","modules":{"<name>.wasm":{"hash":"...","bytes":N,"raw":false}}}'>` (the hash is the first 16 hex digits of the SHA-256 of the module) and its preload of the module is rewritten to the `.wasm.br` file. With `--both` the composed site is packaged (`combine-site.mjs` refuses packaged sites). It refuses a site whose host page does not load its module through `ferroui-loader.js`. |
| `ferroui-loader.js` | Reads the marker. `loadModule` starts the download of the `.wasm.br` file and the decoder together with the import of the script of the module, and `createRuntime` gives Emscripten an `instantiateWasm` that feeds the decoded stream to `WebAssembly.instantiateStreaming`, so compiling overlaps the download and the decode (the whole buffer where fetch has no streams). The compiled module goes to Emscripten with the instance and from there to the web workers of a module with threads: nothing is downloaded or decoded twice. A failure rejects `createRuntime` with an error that names the file; a site that kept the plain `.wasm` falls back to it with a warning. `withSiteModule(createRuntime, script)` does the same for a page that imports its module script itself (`thread_spawn`, `render_worker_clear`). `globalThis.ferrouiModule.wasm` says what was done (`encoding`, `decoder`, `source`, `via`), and `kept` whether the decoded module was written to Cache Storage for the next visit (set when that write ends, after the compile). |
| Cache Storage and `ferroui-sw.js` | A module compiled from a response the page builds is compiled again at every visit, and the `.wasm.br` would be decoded again. The loader keeps the decoded module in the cache `ferroui-modules` under the address of the `.wasm` file, with the hash in `x-ferroui-module-hash`, written from a second branch of the decoded stream while it compiles. A later visit with the same hash compiles the kept module: nothing is downloaded or decoded. Where the service worker of the site controls the page (every threaded site on a host without headers), the module is fetched through it and it answers from the cache with the response as it is, so the browser's code cache applies. A new build has another hash and replaces the entry. |
| `scripts/browser/module-sizes.mjs` | Decodes a `.wasm.br` to measure the module and ends with the bytes on the wire of each module (`wasm_wire_bytes`, `wasm_wire_max_bytes`); the Pages budget checks the larger module of the published site on the wire. |

Tests: the unit tests of the crate; `scripts/browser/tests/brotli_decoder.test.mjs` (byte for byte on the catalog module, sizes, throughput, failures, the native path); `build_tooling.test.mjs` (packaging); `scripts/browser/tests/brotli_site.test.mjs` (decoded in the page, the decoder module forced, no `TransformStream`, a second visit, a new build, a truncated file, the fallback to a kept plain file); and `control_catalog.test.mjs`, `site_loader.test.mjs`, `thread_spawn.test.mjs` and the smoke run on brotli copies of the sites in `browser.yml`.

### Sizes

| ControlCatalog module (a local build of main, 2026-11-30) | MB |
|---|---:|
| raw | 44.32 |
| gzip -9 | 15.79 |
| brotli 11, 4 MB window (Node's default) | 10.57 |
| brotli 11, 16 MB window (what `--brotli` writes) | **10.16** |
| decoder module and script with gzip (only without a native brotli `DecompressionStream`) | 0.09 |

The catalog module of the measurement run below (CI, the head of this work) is 42.51 MB raw, 14.82 MB with gzip -9 and 9.68 MB packaged (34.6 % less).

Decoding the 10.16 MB in 64 kB chunks takes 215 ms with the decoder module in Node.js 24 on an Apple silicon Mac (206 MB/s) and 155 ms with Node's native `DecompressionStream` (285 MB/s).

### Measurements

Method (#1551): `scripts/browser/brotli-measure.mjs`, which runs `scripts/browser/first-frame.mjs --pages` (every file compressed with gzip on the fly and `cache-control: max-age=600` with an ETag, as GitHub Pages serves it) on the site as it is and on the same site packaged with `brotli-site.mjs`, at 10, 50 and 200 Mbit/s with 20 ms of latency (Chrome's network emulation) and unthrottled on the local connection. A first visit is a fresh browser profile; a second visit is the same profile after a first visit and five seconds for the caches to be written, in a new session. Median of three loads per cell; the first frame is the one the module reports; MB is what the server sent up to it, the document included (for the site with threads, both loads of the page that isolates itself through its service worker). Browser workflow run 46775511548 (input `brotli-measurement`, the ControlCatalog of main of 2026-12-01 with this work), GitHub `ubuntu-latest` (4 vCPU), headless Chrome 158 with WebGL on SwiftShader, no native brotli `DecompressionStream` in that Chrome, so the decoder module decoded. The module: 42.51 MB raw, 14.82 MB with gzip -9, 9.68 MB as `.wasm.br`; on the runner the decoder module decodes it at 102 MB/s in Node.js (418 ms) and Node's native decoder at 142 MB/s.

Without threads (the module on the thread of the page):

| Network | Visit | gzip: MB | gzip: first frame | brotli: MB | brotli: first frame | brotli - gzip |
|---|---|---:|---:|---:|---:|---:|
| 10 Mbit/s | first | 16.62 | 13,858 ms | 11.55 | 9,817 ms | **-4,041 ms** |
| 50 Mbit/s | first | 16.67 | 3,854 ms | 11.55 | 2,821 ms | **-1,033 ms** |
| 200 Mbit/s | first | 16.62 | 1,977 ms | 11.55 | 1,400 ms | **-577 ms** |
| unthrottled | first | 16.62 | 690 ms | 11.55 | 860 ms | +171 ms |
| 10 Mbit/s | second | 0 | 833 ms | 0 | 583 ms | -250 ms |
| 50 Mbit/s | second | 0 | 624 ms | 0 | 592 ms | -32 ms |
| 200 Mbit/s | second | 0 | 619 ms | 0 | 662 ms | +43 ms |
| unthrottled | second | 0 | 669 ms | 0 | 625 ms | -44 ms |

With threads (the render thread draws; the site isolates itself through its service worker, as on Pages):

| Network | Visit | gzip: MB | gzip: first frame | brotli: MB | brotli: first frame | brotli - gzip |
|---|---|---:|---:|---:|---:|---:|
| 10 Mbit/s | first | 16.63 | 13,960 ms | 11.67 | 9,957 ms | **-4,003 ms** |
| 50 Mbit/s | first | 16.68 | 4,128 ms | 11.61 | 3,027 ms | **-1,101 ms** |
| 200 Mbit/s | first | 16.58 | 2,327 ms | 11.61 | 1,780 ms | **-547 ms** |
| unthrottled | first | 16.68 | 1,209 ms | 11.61 | 1,408 ms | +199 ms |
| 10 Mbit/s | second | 0 | 1,116 ms | 0 | 816 ms | -300 ms |
| 50 Mbit/s | second | 0 | 924 ms | 0 | 831 ms | -93 ms |
| 200 Mbit/s | second | 0 | 915 ms | 0 | 814 ms | -101 ms |
| unthrottled | second | 0 | 854 ms | 0 | 801 ms | -53 ms |

What the numbers say:

- **First visit.** Brotli sends 5.07 MB less (30.5 %) and gives the earlier first frame at every throttled speed: about 4 s earlier at 10 Mbit/s, 1 s at 50 Mbit/s and 0.55 s at 200 Mbit/s, without and with threads. The decode runs while the bytes arrive and the compiler takes the decoded chunks as they come, so its cost hides behind the download until the network is faster than the decoder.
- **The crossover.** On an unthrottled local connection, where the download takes no time, the decode is the cost: 171 ms (without threads) and 199 ms (with threads) later on the 4-vCPU runner. The crossover is above 200 Mbit/s, on a connection that delivers the module faster than the decoder decodes it (about 100 MB/s, 800 Mbit/s of decoded bytes, on the runner). On an Apple silicon Mac, where the decoder is twice as fast, brotli stayed ahead at 400 Mbit/s (-43 ms) and 1,000 Mbit/s (-84 ms) and was even unthrottled (-11 ms), median of three loads each.
- **Second visit.** The kept module (#1555) makes a second visit as fast or faster than the gzip site, which compiles from the HTTP cache with the code cache: 30 to 300 ms earlier, except one cell within the spread of its loads (+43 ms at 200 Mbit/s without threads: 875, 662 and 649 ms). Before the module was kept, a second visit decoded it again and was about 140 ms later than gzip (local measurement of #1554).

Decision (#1556): FerroUI's own Pages site, the ControlCatalog with both modules, is published packaged with brotli (`pages.yml`: `build-browser.sh control-catalog-browser --both --brotli`). The gain on any connection a visitor is likely to have outweighs the 0.2 s it costs on a connection faster than about 200 Mbit/s on a slow processor. Applications keep brotli off by default (`browser-brotli` of `app.yml`, docs/apps.md); the application sites of the organization with a module of several megabytes gain in the same way and can turn it on once their FerroUI submodule has this work.

### Not done

- Brotli packaging of the asset files of a site (fonts, images): they are a small part of a catalog visit (section 19) and are fetched on demand.
- A service worker for a site without threads only to get the code cache of a kept module: the kept module is compiled from the response of the page there.

## 21. Real multi-window browser support, app state, and navigation

FerroUI extends upstream `Avalonia.Browser` (which rejected `IWindowingPlatform::create_window()`) with **real multi-window browser support enabled by default** (`BrowserPlatformOptions::enable_browser_windows = true`), while maintaining full backward compatibility with `BrowserSingleViewLifetime`, `FerroView`, and `start_browser_app`.

- **Real OS browser windows (`BrowserWindowImpl` + `BrowserWindowManager`):** `Window::show()` opens separate same-origin browser windows via `window.open("about:blank", "_blank", "popup=yes,...")` (with automatic `InPageOverlay` fallback + one-click promotion when popup-blocked, and lightweight in-page overlay hosting for frameless non-activatable transient windows like FerroDock's drag previews and adorner windows).
- **Desktop lifetime in the browser:** `AppBuilder::start_browser_app_with_classic_desktop_lifetime` (and `_and_shutdown_mode` / `setup_browser_app_with_classic_desktop_lifetime`) mounts `MainWindow` in `#out` and opens secondary/floating windows as real browser popups.
- **All renderers & cross-realm safety:** Shared `modules/ferroui/realm.ts` removes opener-realm `instanceof` hazards across DOM, input, ResizeObserver, TimerHelper (visible-window rAF migration), Skia WebGL/Software2D, Vello WebGL2/CPU, RenderWorker, and **ProGPU WebGPU** (direct cross-window `GPUCanvasContext` when supported, automatic opener-realm `OffscreenCanvas` WebGPU + 2D blit proxy fallback otherwise).
- **App state & lifecycle (`BrowserAppState`, `BrowserActivatableLifetime`, `BrowserPlatformLifetimeEvents`):** Aggregates visibility across all open windows, wires `beforeunload`/`pagehide` to shutdown events and child popup cleanup, provides safe Web Storage wrappers, and persists open window snapshots for gesture-safe post-reload restoration.
- **Full SPA navigation (`BrowserNavigationHistory`):** Supports `StateOnly` (backward-compatible default), `Hash` (`#/route` + `hashchange`), and `Path` (with `base_path` and `SecurityError` fallback) while preserving open child browser windows and intercepting child-window Back keys.

See [`docs/porting/browser-windows.md`](browser-windows.md) for the complete architecture, browser support matrix (Chrome/Edge, Firefox, Safari), and verification details.

## Owner decision (2026-10-04)

Proceed as recommended: `wasm32-unknown-emscripten` with the Skia backend first (Ganesh/WebGL2 and raster paths kept in `FerroUI.Skia` next to Graphite/Metal), Vello on `wasm32-unknown-unknown` second.
