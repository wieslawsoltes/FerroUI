# WebView2

`WebView2` (crate `ferroui-controls-webview`, #555) shows web content in the web engine of the
platform. FerroUI bundles no browser engine. The API follows WinUI's `WebView2` and
`CoreWebView2`, and the engines and their behaviour are a port of
[NativeWebView](https://github.com/wieslawsoltes/NativeWebView).

The crate is separate from `ferroui-controls`, so an application that does not use the control
links none of it, and hello world does not change. Each engine loads its platform libraries when
the first web view is created, not at start-up.

## 1. Engines

| Platform | Engine | Notes |
|---|---|---|
| Windows | Microsoft Edge WebView2 | Reached through `WebView2Loader.dll`, shipped next to the application. |
| macOS, iOS | `WKWebView` | WebKit is loaded with the first web view. |
| Linux | WebKitGTK, on X11 | Opened at run time. Without the libraries the control reports `Unavailable`. GTK runs on its own thread. |
| Android | `android.webkit.WebView` | Driven by the Java class of the crate (`packaging.gradle`). |
| Browser | An `iframe` | Sandboxed from the application, with the limits of section 3. |

An application can bind its own `IWebViewEngineFactory` in the locator. The control asks that
factory before the platform's own engine.

## 2. Airspace modes

`WebView2.AirspaceMode` asks how the page is composed with FerroUI's content.
`WebView2::effective_airspace_mode` reports the mode the engine actually uses. A mode the engine
does not support falls back to `Embedded`; `WebViewDiagnostics` lists the modes each engine supports.

| Mode | Meaning |
|---|---|
| `Embedded` | The engine's native view is a child of the window. In the browser it lies below the surface and shows through the place the control clears in the scene, so popups, flyouts, dialogs and transitions draw over the page (docs/porting/regions-and-overlays.md, section 5.1). On the other platforms it lies above FerroUI's content in its rectangle, and they draw under the page. |
| `GpuSurface` | The engine renders into textures of the platform, and FerroUI shows them in its scene (the frame path below). |
| `Offscreen` | The same frame path; the engine's view is never on screen. |

What each platform supports today, before an engine is made
(`IWebViewEngineFactory::capabilities`):

| Platform | Modes | Why |
|---|---|---|
| Windows | `Embedded`, `GpuSurface`, `Offscreen` | The composition controller renders into a `Windows.UI.Composition` visual that is shown nowhere; `Windows.Graphics.Capture` captures it into D3D11 textures, each copied on the GPU into a texture shared by an NT handle and shown in FerroUI's scene (#1752). Direct2D, Vello and ProGPU import those frames; a renderer on another adapter, or one that takes no NT handles, reports an error on the control. Where the system has no capture of visuals (before Windows 10 1903), `GpuSurface` is a DirectComposition visual of the host window composed beside FerroUI's swap chain, and `Offscreen` falls back to `Embedded`. Without composition controllers every mode is `Embedded`. |
| macOS | `Embedded` | `WKWebView` has no public API that hands out its frames as GPU textures. ScreenCaptureKit was measured against a real `WKWebView` and dropped even as an opt-in: off-screen, transparent, ordered-out, and child-below windows deliver no live frames, while a window occluded behind FerroUI freezes `requestAnimationFrame` (`document.visibilityState == "hidden"`) and evicts its backing store (section 2.4, #1755). |
| iOS | `Embedded` | No public API gives the frames of a `WKWebView` as GPU textures, and the private layer-sharing interfaces are not used (section 2.4). |
| Linux | `Embedded`; `GpuSurface`, `Offscreen` with WPE WebKit | WebKitGTK draws through GTK and gives out no frames. Built with the `wpe` feature and with WPE WebKit installed, the frame modes use a WPE WebKit engine with DMA-BUF frames (section 2.2), on X11 and Wayland. |
| Android | `Embedded`, `GpuSurface`, `Offscreen` | Zero-copy `AHardwareBuffer` frames (Android API 29+) through `ImageReader` (`USAGE_GPU_SAMPLED_IMAGE \| USAGE_GPU_COLOR_OUTPUT`) imported via `EGL_ANDROID_image_native_buffer` (Skia Ganesh GLES, Vello Hybrid GLES) or `VK_ANDROID_external_memory_android_hardware_buffer` (Skia Ganesh Vulkan, Skia Graphite Vulkan), with automatic `SurfaceTexture` (`SharedFrameGlTexture2D`) fallback on API 26–28 or drivers lacking `AHardwareBuffer` import (section 2.3, #1754). Software-only configurations stay `Embedded`. |
| Browser | `Embedded`, with FerroUI's content over the page | The page of a cross-origin frame cannot be read by the application, so no WebGL or WebGPU texture path exists. A same-origin frame could only be read on the CPU. Drawing an element into a canvas (the HTML-in-Canvas proposal) is behind flags in one browser and is not used until it is a web standard. |

No mode shows a CPU image of the page. A snapshot (`capture_preview_async`) is a PNG of the
visible page for the application to keep, never a display path.

### 2.1 The GPU frame path

`GpuSurface` and `Offscreen` share one frame path, built on the frame contracts of the media
stack (docs/media/README.md). An engine that has one returns an `IWebViewFrameProducer` from
`IWebViewEngine::frame_producer`; each platform engine supplies only its native frames and the
importer of its handle type (#1752 Windows, #1753 Linux, #1754 Android, #1755 macOS and iOS).

- **Frames.** The engine renders the page into textures of the platform and publishes each one,
  once the GPU has written it, as a leased frame in one `FrameMailbox` (latest-frame
  publication). Its `FrameBudget` bounds the frames, bytes and reads it holds.
- **Presentation.** `WebView2` shows the frames with a `TexturePresenter` (ferroui-media-controls)
  through `CompositionDrawingSurface::update_shared_frame_async`. The page is part of FerroUI's
  scene: popups, flyouts, clips, transforms and opacity apply to it, and FerroUI content draws
  above it.
- **Size.** The control gives the producer the size of the page in device pixels and the scale
  of the window (`resize`) when its bounds or the scale change. A frame is shown at its own size
  in device pixels until the engine publishes one of the new size, so a frame is never stretched.
- **Visibility.** Hidden or detached, the control suspends the producer (`set_active(false)`): the
  engine stops rendering and clears its mailbox, and its frames go back to its budget. Shown
  again, the engine renders the page anew.
- **Input.** Pointer events (enter, leave, move, press, release, wheel, lost capture), keys, text,
  focus and the composition of the input method go to the engine, at their position on the page
  in device-independent pixels. The control takes the focus and captures the pointer on a press,
  as a native view would. The engine reports the cursor the page asks for
  (`IWebViewEngineEvents::cursor_changed`) and the caret of the focused editable element
  (`text_input_rect_changed`); the control offers the input method of the platform only while an
  editable element has the focus, and places its candidates at that caret.
- **Native view.** The engine's view stays attached to the window and hidden
  (`NativeControlHostImpl::is_native_control_shown`). Each platform records how the page stays
  reachable by its accessibility tools while its view is not on screen: a hidden native view that
  keeps its accessibility parent, or the remote element interfaces of the platform.
- **Capabilities.** An engine reports `GpuSurface` and `Offscreen` only where it has a producer.
  A mode it does not support falls back to `Embedded`, and `effective_airspace_mode` says so. The
  Windows DirectComposition `GpuSurface` above remains only where the system cannot capture
  visuals.

### 2.2 Linux: WPE WebKit (#1753)

WebKitGTK renders through GTK and has no supported way to hand out its frames. WPE WebKit is the
port of WebKit made for embedding without a toolkit, and hands out every frame the web process
rendered as a DMA-BUF (`engines/linux_wpe.rs`, the `wpe` feature). The engine supports both the
built-in **WPE Platform 2.0 API** (WPE WebKit 2.50+, shipped directly inside `libWPEWebKit-2.0.so.1`
with no external backend packages) and the legacy **`WPEBackend-fdo`** path (WPE WebKit 1.x and
2.40–2.48).

- **Libraries.** Opened at run time when a web view asks for `GpuSurface` or `Offscreen`:
  `libWPEWebKit-2.0.so.1` (or the 1.1 and 1.0 API), GLib, and GObject. WebKit is opened with
  `RTLD_LOCAL | RTLD_DEEPBIND`, so it never meets the symbols of WebKitGTK, which the `Embedded`
  engine opens.
  - **WPE Platform 2.0 (preferred when exported by `libWPEWebKit-2.0.so.1`, WPE WebKit 2.50+):**
    needs no `libwpe-1.0`, `libWPEBackend-fdo-1.0`, or `libEGL` on the producer side (modern
    distributions such as Arch Linux `wpewebkit 2.54+` ship only `libWPEWebKit-2.0.so.1`).
  - **Legacy `WPEBackend-fdo` fallback (WPE WebKit 1.x / 2.40–2.48):** opens `libwpe-1.0.so.1`,
    `libWPEBackend-fdo-1.0.so.1` (1.6 or later), and `libEGL.so.1`. `libX11.so.6` is optional and
    only opened when an X11 placeholder window is needed (not required on pure Wayland).
  - Without WPE WebKit installed, the factory reports `Embedded` only and WebKitGTK embeds the page.
- **Thread.** WPE runs on a thread of its own (`ferroui-wpe`) with a GLib main context. In WPE
  Platform 2.0 mode, a shared headless display (`wpe_display_headless_new` / `wpe_display_connect`)
  is initialized once on that thread; in legacy FDO mode, `wpe_loader_init` and
  `wpe_fdo_initialize_for_egl_display` run once, preferring a DRM render-node EGL device
  (`EGL_PLATFORM_DEVICE_EXT` with `EGL_DRM_RENDER_NODE_FILE_EXT`) before falling back to
  surfaceless or default EGL. Every call into WPE runs on that thread; reports come back to the UI
  thread addressed by engine ID. Default `WebKitWebContext` and `WebKitNetworkSession` singletons
  are retained once on the WPE thread so WebKit's `atexit` destructors never run `~WebProcessPool`
  on the process main thread during shutdown while each `WebKitWebView` is explicitly closed and
  unreferenced on the WPE thread.
- **Frames and presentation pacing.**
  - In WPE Platform 2.0 mode, the engine intercepts `WPEViewClass::render_buffer`, inspects each
    `WPEBufferDMABuf` (planes, fds, strides, offsets, DRM fourcc, and modifier), validates all plane
    fds are non-negative, duplicates them into `OwnedFd`, and publishes a leased `FrameMailbox` frame
    (`DMA_BUF_FILE_DESCRIPTOR`). `wpe_view_buffer_rendered` is dispatched on compositor presentation
    via `IWebViewFrameProducer::frame_presented(seq)` (with a 50 ms watchdog fallback when a frame
    is never presented), and `wpe_view_buffer_released` runs in `WpeFrame::drop` only after the host
    GPU finishes reading the texture lease.
  - In legacy FDO mode, `export_dmabuf_resource` exports each DMA-BUF plane set,
    `dispatch_frame_complete` is paced by `frame_presented(seq)` (with the same 50 ms watchdog), and
    `dispatch_release_buffer` runs when the GPU lease retires.
  - Non-DMA-BUF buffers (`wl_drm`, shared memory, or non-DMA-BUF `WPEBuffer`) are rejected and
    released immediately: no CPU image of the page is ever displayed. Supported DRM fourccs are
    `AR24` (ARGB8888), `XR24` (XRGB8888), `AB24` (ABGR8888), and `XB24` (XBGR8888).
  - The host renderer imports `DMA_BUF_FILE_DESCRIPTOR` with all planes via EGL
    (`EGL_EXT_image_dma_buf_import` for Skia Ganesh OpenGL/EGL and Vello `VelloGlGpu` over EGL;
    note that X11 requires EGL or Vulkan rendering mode rather than GLX for DMA-BUF import) or
    Vulkan (`VK_EXT_external_memory_dma_buf` for Skia Vulkan and Vello Vulkan).
- **Size and visibility.** `resize` sets the device scale factor and view size in
  device-independent pixels (`wpe_toplevel_scale_changed`, `wpe_toplevel_resize`, and
  `wpe_view_resized` in Platform 2.0 mode; `wpe_view_backend_dispatch_set_device_scale_factor` and
  `wpe_view_backend_dispatch_set_size` in FDO mode). Hidden views leave the visible state and clear
  the mailbox; focus maps to `wpe_view_focus_in`/`wpe_view_focus_out` (or `ACTIVITY_FOCUSED`).
- **Input.** Pointer events, smooth 2D wheel (40 pixels per line), and keyboard events (X keysyms
  and hardware keycodes) go through `WPEEvent` (`wpe_view_event` with Platform 2.0 button numbering
  1=Primary/2=Middle/3=Secondary and modifier bits `1<<8..1<<10`) in Platform 2.0 mode, or legacy
  `libwpe` input events in FDO mode. Text input following a key WebKit typed is not inserted twice.
  The cursor follows the link or editable text under the pointer (`mouse-target-changed`).
- **Composition.** The composition of the input method is shown in the page, underlined, with its
  cursor. Each view has a `WebKitInputMethodContext` of the engine's own
  (`webkit_web_view_set_input_method_context`, WebKit 2.28 and later): a GObject subclass
  registered at run time, `FerroUIWpeInputMethodContext`. Its class is filled only when the class
  size the type system reports is that of `GObjectClass` plus the 13 function slots of
  `WebKitInputMethodContextClass` and its 8 reserved slots (the 1.x APIs) or 16 (the 2.0 API);
  any other layout leaves the view without the context. The composition of the window's input
  method (`set_composition`) is kept per context and emitted as `preedit-started`,
  `preedit-changed` and `preedit-finished`; WebKit reads it through `get_preedit` (the text, one
  underline over it, the cursor in characters from the UTF-16 cursor of the input method).
  Committed text replaces a shown composition through `committed`, and is inserted
  (`InsertText`) when none is shown. `filter_key_event` lets every key through (the window's input
  method has filtered them), `set_enable_preedit` and `reset` follow WebKit, and the caret stays
  the one of the caret script below. Without the context (older WebKit, an unknown layout) the
  composition stays in the input method's own window until it is committed.
- **Snapshots.** `CapturePreviewAsync` uses `webkit_web_view_get_snapshot` of the visible region
  (the 2.0 API with `WebKitImage`, WebKit 2.52 and later); WebKit renders the snapshot itself and
  the frames of the view stay on the GPU. The BGRA8888 image (premultiplied) is written as an
  8-bit RGBA PNG with straight alpha in stored deflate blocks (`wpe_input::png_of_bgra`, no
  library). Older WPE WebKit reports no snapshots in the capabilities and answers `Unavailable`.
- **Proxy and profile.** A proxy (`CoreWebView2EnvironmentOptions.proxy`, `socks` as `socks5`, the
  bypass list as the hosts to ignore) and a profile folder (`user_data_folder`: the data there and
  the cache in its `cache` folder) give the view a session of its own: a `WebKitNetworkSession`
  (`network-session` of the 2.0 API) or a `WebKitWebContext` with a `WebKitWebsiteDataManager`
  (`web-context` of the 1.x APIs), with `WEBKIT_NETWORK_PROXY_MODE_CUSTOM`. As with WebKitGTK, a
  proxy without a folder uses WebKit's default folders.
- **New windows.** A link with a target and `window.open` raise `NewWindowRequested` (`create`,
  with whether the user started it); no view is made for them.
- **Native view.** On X11 the control's native control host holds an unmapped X window of the
  engine's own, hidden in the frame modes; WPE never draws into it. On Wayland, where no surface
  of another client can be put inside a window, the window has a native control host for controls
  drawn from frames (`wayland_native_control_host.rs`): the parent it gives is the window itself
  (`FerroUI.WaylandFrameHost`), the engine's control is a handle with nothing behind it
  (`FerroUI.FrameOnly`), and the host neither shows nor hides it. The frame modes work there as on
  X11; an `Embedded` web view still needs X11 (WebKitGTK embeds into an X window).
- **Caret.** A script of the top document reports the caret of the focused editable element to a
  handler of its own (`ferrouiCaret`), once a frame at most and only when it changed: the caret's
  rectangle in an element with `contenteditable`, the left edge of a text field or text area with
  its height (their selection has no geometry). The engine reports it as
  `text_input_rect_changed`, so the control offers the input method while an editable element has
  the focus and places the candidates there; `null` withdraws it.
- **Validation and measured frame timing.** Validated on Arch Linux ARM64 (Hyprland Wayland +
  XWayland X11, Mesa EGL 1.5 with `EGL_EXT_image_dma_buf_import` over `/dev/dri/renderD128` virgl
  GPU, `wpewebkit 2.54.6` via WPE Platform 2.0):
  - **Steady-state DMA-BUF animation (`requestAnimationFrame`, 20 frames, presentation-paced):**
    first frame `203–382 ms` (`320×240`, `XR24`, 1 plane, `mod=0x0`), steady-state frame interval
    **`16.00 ms` mean / `17.22 ms` p50 / `21.60 ms` p95 (~62.5 fps)**, resize to `400×300` and
    pointer input delivered, clean teardown (`61/61` tests passing in `0.94 s`).
  - **`ControlCatalog` `WebView2` (`GpuSurface` mode, visually verified via compositor capture):**
    - Wayland + Skia Ganesh (EGL): `1296×802` live HTML rendered (`0 ms` frame render time, first frame `521.5 ms`).
    - Wayland + Vello (`VelloGlGpu` Hybrid over EGL): `1296×802` live HTML rendered (`1–4 ms` frame render time, first frame `480.6 ms`).
    - X11 (EGL) + Skia Ganesh (EGL): `1173×401` live HTML rendered (`1 ms` frame render time, first frame `591.5 ms`).
    - X11 (EGL) + Vello (`VelloGlGpu` Hybrid over EGL): `1173×401` live HTML rendered (`3–5 ms` frame render time, first frame `589.1 ms`).
- **Left.** Accessibility: WPE exposes the page in an AT-SPI tree of the web process, registered
  on the accessibility bus as an application of its own; attaching it under the control's node of
  the window's tree needs a reference from that node to the web process's root (its bus name and
  object path), which neither the WPE WebKit API (no accessibility function of `WebKitWebView`)
  nor libwpe hands out. The caret of a text field could come from `notify_cursor_area` of the input
  method context instead of the field's left edge once verified across WebKit versions.

### 2.3 The frame path on Android (#1754)

- **Drawing.** The web view stays attached to the window, inside a `FrameHost` (a
  `FrameLayout` of the Java class) that stays visible but draws nothing on the screen: its draw
  goes into `Surface.lockHardwareCanvas` of a GPU `Surface`, and any invalidation of the page
  (`onDescendantInvalidated`) draws it again. Attached, the web view keeps rendering, its timers
  and animations run, and it resumes cleanly across Activity pause/resume (`IActivatableLifetime`
  `onPause`/`onResume`) and compositor render-context recreation (`Compositor::render_context_changed`).
- **Frames (dual GPU-only paths, zero CPU readback).**
  1. **Zero-copy `AHardwareBuffer` (preferred, API 29+):** `HardwareBufferFrames`
     (`ferroui-media-android`, `ImageReader` with `USAGE_GPU_SAMPLED_IMAGE | USAGE_GPU_COLOR_OUTPUT`)
     produces an `AHardwareBuffer*` per frame wrapped in a `LeasedPlatformHandle` (`AndroidHardwareBuffer`).
     Each `AcquiredFrame` retains its `Image`, `HardwareBuffer`, and refcounted `ReaderHolder` until
     the GPU retirement fence finishes, preventing tearing on resize or teardown. OpenGL ES renderers
     (Skia Ganesh GLES, Vello Hybrid GLES) import via `EGL_ANDROID_get_native_client_buffer` +
     `EGL_ANDROID_image_native_buffer` + `glEGLImageTargetTexture2DOES`; Vulkan renderers (Skia
     Ganesh Vulkan, Skia Graphite Vulkan) import via `VK_ANDROID_external_memory_android_hardware_buffer`
     and retire on `VulkanFrameCompletionQueue` fences.
  2. **Shared GLES texture fallback (`SurfaceTexture`, API 26–28 or drivers without AHB):**
     `AndroidSurfaceSource` + `AndroidFrameStream` converts the latched external OES texture into
     immutable RGBA storage of the shared GL context (`SharedFrameGlTexture2D`, no CPU readback).
- **Startup capability detection.** Before the first compositor frame resolves
  `try_get_composition_gpu_interop()`, `frames_supported()` checks for registered GPU platform
  graphics so startup-created `WebView2` controls do not permanently downgrade to `Embedded`.
- **Snapshots.** `capture_preview_async` captures the offscreen `WebView` into an explicit PNG even
  when hosted inside `FrameHost` (`GpuSurface` / `Offscreen`). Snapshots are never used for live
  display.
- **Input.** The input of the system passes through the host to the FerroUI view. The control
  forwards its pointer events as `MotionEvent`s at the page position in pixels (touch, pen and
  mouse, with hover and wheel), its keys as `KeyEvent`s, and the text it commits with
  `document.execCommand('insertText')`. A script reports the caret of the focused editable element
  (`text_input_rect_changed`), so FerroUI's input method is offered while the page edits; the
  composition is not shown in the page until it is committed.
- **Accessibility.** The web view and its `AccessibilityNodeProvider` stay in the view tree of the
  window while active (`IMPORTANT_FOR_ACCESSIBILITY_YES`) and are marked
  `IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS` when `setActive(false)` hides the control.
- **Validation (Android 16 API 36, `arm64-v8a` emulator with host GPU, `ControlCatalog.Android`):**
  - **Skia Ganesh GLES (`rendering=egl`, `renderer=skia`):** `effective=GpuSurface`, `976×1051`
    zero-copy `AHardwareBuffer` frames (`31.6–35.1 ms` steady frame delta), FerroUI flyout
    verified visually above the page, clean `KEYCODE_HOME` pause/resume continuity.
  - **Vello Hybrid GLES (`rendering=egl`, `renderer=vello`):** `effective=GpuSurface`, `976×1051`
    zero-copy `AHardwareBuffer` frames (`WEBVIEW_INIT 281.57 ms`, frame #1 `107.34 ms`,
    `30.5–34.7 ms` steady), crisp HTML in Vello's scene, clean `KEYCODE_HOME` pause/resume.
  - **Skia Ganesh Vulkan (`rendering=vulkan`, `renderer=skia`):** `effective=GpuSurface`, `976×1051`
    zero-copy `AHardwareBuffer` frames (`WEBVIEW_INIT 559.00 ms`, frame #1 `127.49 ms`,
    `31.4–34.3 ms` steady), FerroUI flyout verified visually above the page, clean `KEYCODE_HOME`
    pause/resume continuity.

### 2.4 Frames of `WKWebView` on macOS and iOS (#1755)

The question is whether a `WKWebView` can reach FerroUI's scene as GPU frames through the IOSurface
import of the media stack (`ferroui-media-apple`, docs/media/README.md), with no CPU image and no
private interface.

What WebKit and the system offer:

- **No frame output.** `WKWebView` hands out no frames. `takeSnapshotWithConfiguration` and
  rendering its layer into a bitmap context are CPU images, which no airspace mode displays.
- **No private interfaces.** Remote layer hosting (`CALayerHost`, layer contexts) would share the
  GPU content of the page, but it is private: App Store review rejects it and it changes between
  releases of the system. It is not used.
- **ScreenCaptureKit (macOS 12.3 and later)** is the only public source of GPU frames of another
  view's content. An `SCStream` with a content filter of one window
  (`SCContentFilter(desktopIndependentWindow:)`) delivers the window as the window server composed
  it, as `CMSampleBuffer`s whose `CVPixelBuffer`s are backed by IOSurfaces, which the media stack
  imports without a copy into Skia Graphite on Metal, Skia Ganesh on Metal, Vello on Metal, Quartz
  on Metal, and ProGPU on Metal.

What capturing the web view's window costs:

- **The Screen Recording permission.** A stream starts only after the user allows the application
  in Privacy & Security, Screen & System Audio Recording, also for a window of the application
  itself on macOS versions that gate same-process capture. The first request shows the system's
  prompt; once denied, the user must change it in System Settings, and the application must be
  restarted to see the change. Recent macOS versions ask the user again periodically whether the
  application may keep recording. The content sharing picker of macOS 14 avoids the permission but
  requires the user to pick what is shared each time, which a control cannot ask for.
- **The recording indicator.** While a stream runs, macOS shows that the application records the
  screen. A web page in a window must not look like a screen recording to the user.
- **A composited window.** The window server composes only windows that are on screen: a window
  ordered out or minimized delivers no frames. The captured window must stay ordered in, so it is
  a second window of the application that the user could find (Mission Control, the window list),
  unless it is hidden.
- **At least one composition of delay.** A frame reaches the stream after the window server
  composed the captured window, and reaches FerroUI's scene at FerroUI's next frame: the page
  trails scrolling and pointer input by at least one display refresh beyond `Embedded`.
- **Input, focus, input methods and accessibility belong to the hidden window.** FerroUI would
  forward the pointer and keys to it, the input method would compose in it, and VoiceOver would
  find the page in a window the user does not see. Each is work of its own, and accessibility
  cannot be made seamless with public interfaces.

Measured prototype results (Apple Silicon):

A standalone `SCShareableContent.getCurrentProcessShareableContent` + `SCContentFilter(desktopIndependentWindow:)` + `SCStream` (`kCVPixelFormatType_32BGRA`, `IOSurface`-backed `CVPixelBuffer`) prototype capturing a live `WKWebView` cycling 5 solid background colors at 400 ms intervals was measured on two Apple Silicon Macs:

- **M3 Pro**, macOS 26.6 (Build 25G72), `CGPreflightScreenCaptureAccess() == true`
- **M1 Air**, macOS 27.2.1 (Build 26B131), `CGPreflightScreenCaptureAccess() == false` (same-process window capture succeeded without preflight grant on 27.2.1, but the system recording indicator still applies)

| Window state | M3 Pro (macOS 26.6) | M1 Air (macOS 27.2.1) | Usable? |
|---|---|---|---|
| `visible` (on-screen) | 5/5 flips delivered; 15.0–34.3 ms DOM-to-IOSurface latency; `BGRA8` IOSurface (`CVBuffer` primaries/transfer unset) | 5/5 flips delivered; 10.8–31.3 ms DOM-to-IOSurface latency | No — visible second window cannot ship |
| `offscreen_-10000` (ordered in at `(-10000, -10000)`, both `.accessory` and `.regular`) | 0/5 flips (`0xffffffff` blank white) | 0/5 flips (`0xffffffff` blank white) | No |
| `alpha_0.0` / `alpha_0.004` (`NSWindow.alphaValue`) | 0/5 flips (`0x00000000` / `0x01010101` premultiplied destroyed) | 0/5 flips (`0x00000000` / `0x01010101`) | No |
| `ordered_out` (`orderOut(nil)`) | 0 complete frames | 0 complete frames | No |
| `covered_child_below` (`addChildWindow:ordered:.below`) | 0/5 flips (WindowServer composites parent host pixels `0xff0088ff` instead of child `WKWebView`) | 0/5 flips (parent host pixels) | No |
| `covered_behind_host` (`order(.below, relativeTo: host)`, 3.2 s hold in `.regular` foreground activation) | `document.visibilityState == "hidden"`, `requestAnimationFrame` count = `0`, backing store evicted to blank white `0xffffffff` after ~2.8 s | `document.visibilityState == "hidden"`, `requestAnimationFrame` count = `0`, stalled after 2 of 8 flips | No — freezes animations/WebGL/video and evicts backing store |

Real GPU `IOSurfaceRef` import + draw + readback + completion-gated retirement was verified separately across all five Apple Metal render backends (including cold GPU/pipeline setup in each unit test):

- **Quartz Metal:** `1.92 ms` (M1 Air) / `58.0 ms` (M3 Pro)
- **Skia Graphite Metal:** `30.3 ms` (M1 Air)
- **Skia Ganesh Metal:** `155.1 ms` (M1 Air)
- **Vello Metal:** `200.8 ms` (M1 Air) / `1.05 s` (M3 Pro)
- **ProGPU Metal:** `762.0 ms` (M3 Pro)

The shared-frame `IOSurfaceRef` GPU path itself works across every Metal backend (and is used by video and `PdfView`), so the limitation is strictly that `WKWebView` + WindowServer cannot produce live hidden-window frames through public APIs.

Outcome (#1755):

- **macOS.** `Embedded` stays the sole mode of `WKWebView`. The ScreenCaptureKit opt-in is **dropped**: every hidden-window strategy either delivers zero live frames (off-screen, transparent, ordered-out, child-below) or triggers WebKit occlusion throttling (`document.visibilityState == "hidden"`, `requestAnimationFrame` frozen at 0) and WindowServer backing-store eviction behind the host window, and a visible second window cannot be shipped.
- **iOS.** There is no public frame path: ScreenCaptureKit does not exist there, and ReplayKit
  records the whole screen of the application with a prompt, not one view. `Embedded` stays, and
  FerroUI content cannot draw above the page in its rectangle.
- **Both.** No private interfaces are used, and no CPU image of the page is ever displayed:
  snapshots stay a way to save the page, not to show it.

## 3. The browser engine

The frame is sandboxed from the application.

- **A document given as text** has the full page interface. It also reports the link under the
  pointer as the status text, and its requests for new windows (links with a target and
  `window.open`), which open nothing of their own.
- **A page loaded from an address:** the browser reports only that a load ended. Its errors, its
  navigations inside the frame, its title and its history are not reported, and scripts are
  refused. What such a page posts to its parent window (`parent.postMessage`) is a
  `WebMessageReceived` with the origin the browser gives for it.

`CoreWebView2EnvironmentOptions::frame_access` says what a page may keep:

| Value | The page |
|---|---|
| `Isolated` (default) | Has no origin of its own: no cookies, no storage and no sign-in. It never reaches the application, wherever it navigates. |
| `OwnOrigin` | Keeps its own origin, and with it its cookies, its storage and the devices the user allows it. It gets the messages of the application (`PostWebMessageAsJson`), addressed to its origin. A page of the application's own origin stays isolated: with scripts and that origin it could take the sandbox away. |
| `Document` | Is a document the application made itself (a `blob:` address), shown by a viewer of the browser that works in no sandbox, such as a PDF file. Nothing else loads in this mode. |

`CoreWebView2EnvironmentOptions::document_script` runs at the start of every document on all
platforms, after `window.chrome.webview` exists; in the browser only in documents given as text.

Sign-in runs in a popup window of the browser.
