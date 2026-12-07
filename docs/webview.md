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
| `Embedded` | The engine's native view is a child of the window, above FerroUI's content in its rectangle. FerroUI's popups, flyouts and transitions inside that rectangle draw under the page. |
| `GpuSurface` | The engine renders into textures of the platform, and FerroUI shows them in its scene (the frame path below). |
| `Offscreen` | The same frame path; the engine's view is never on screen. |

What each platform supports today, before an engine is made
(`IWebViewEngineFactory::capabilities`):

| Platform | Modes | Why |
|---|---|---|
| Windows | `Embedded`, `GpuSurface` | `GpuSurface` hosts the page with a composition controller in a DirectComposition visual of the host window, and the window forwards the mouse to it. The visual is composed by the system beside FerroUI's swap chain, not inside FerroUI's scene. An engine made where DirectComposition is not available reports `Embedded` only. |
| macOS | `Embedded` | `WKWebView` has no public API that hands out its frames as GPU textures. Capturing the web view's window with ScreenCaptureKit is under investigation (#1755); it needs the Screen Recording permission. |
| iOS | `Embedded` | No public API gives the frames of a `WKWebView` as GPU textures, and the private layer-sharing interfaces are not used. |
| Linux | `Embedded` | WebKitGTK draws through GTK and gives out no frames. A WPE WebKit engine with DMA-BUF frames is planned (#1753). |
| Android | `Embedded`, `GpuSurface`, `Offscreen` | The frame modes where the renderer of the window imports shared GLES textures (Skia on GLES): the page is drawn into the `Surface` of a `SurfaceTexture` and shown in FerroUI's scene (section 2.2). With another renderer (Vello, Vulkan), or before the window has drawn its first frame, the engine reports `Embedded` only. |
| Browser | `Embedded` | The page of a cross-origin frame cannot be read by the application, so no WebGL or WebGPU texture path exists. A same-origin frame could only be read on the CPU. Drawing an element into a canvas (the HTML-in-Canvas proposal) is behind flags in one browser and is not used until it is a web standard. |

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
  Windows `GpuSurface` above, a DirectComposition visual beside FerroUI's swap chain, is moved onto
  this path by #1752.

### 2.2 The frame path on Android (#1754)

- **Drawing.** The web view stays attached to the window, inside a `FrameHost` (a
  `FrameLayout` of the Java class) that stays visible but draws nothing on the screen: its draw
  goes into `Surface.lockHardwareCanvas` of the `Surface` of a `SurfaceTexture`
  (`AndroidSurfaceSource` of ferroui-media-android), and any invalidation of the page
  (`onDescendantInvalidated`) draws it again. Attached, the web view keeps rendering, its
  timers and animations run, and it keeps rendering after the application is paused and
  resumed.
- **Frames.** After each draw the engine polls the source on the UI thread; the render thread
  converts the latched external texture into immutable RGBA storage of the shared GL context
  (`AndroidFrameStream`, no readback), and the frame is published in the mailbox of the control
  once its GPU work is complete. `NativeGlTextureImporter` imports it
  (`SharedFrameGlTexture2D`). The buffers of the surface follow the size of the page in device
  pixels (`resize`).
- **Input.** The input of the system passes through the host to the FerroUI view. The control
  forwards its pointer events as `MotionEvent`s at the page position in pixels (touch, pen and
  mouse, with hover and wheel), its keys as `KeyEvent`s, and the text it commits with
  `document.execCommand('insertText')`. A script reports the caret of the focused editable element
  (`text_input_rect_changed`), so FerroUI's input method is offered while the page edits; the
  composition is not shown in the page until it is committed. The view of the system keeps the
  focus of the window; the page is told the focus of the control through the focus of the window.
- **Accessibility.** The web view and its `AccessibilityNodeProvider` stay in the view tree of the
  window; the host is placed at the top-left corner of the FerroUI view with the size of the
  page, so the bounds the accessibility services see are offset by the position of the control.
- **Renderers.** Skia on GLES imports the frames. Vello on Android and Vulkan have no import of
  shared GL textures or of `AHardwareBuffer` yet (docs/media/README.md, Shared-frame import
  matrix); there the engine stays `Embedded`.

## 3. The browser engine

The frame is sandboxed from the application.

- **A document given as text** has the full page interface. It also reports the link under the
  pointer as the status text, and its requests for new windows (links with a target and
  `window.open`), which open nothing of their own.
- **A page loaded from an address:** the browser reports only that a load ended. Its errors, its
  navigations inside the frame, its title and its history are not reported, and scripts and
  messages are refused.

Sign-in runs in a popup window of the browser.
