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
| Linux | `Embedded`; `GpuSurface`, `Offscreen` with WPE WebKit | WebKitGTK draws through GTK and gives out no frames. Built with the `wpe` feature and with WPE WebKit installed, the frame modes use a WPE WebKit engine with DMA-BUF frames (section 2.2), on X11 and Wayland. |
| Android | `Embedded` | Rendering the web view into a `Surface` imported as an external texture is planned (#1754). |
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

### 2.2 Linux: WPE WebKit (#1753)

WebKitGTK renders through GTK and has no supported way to hand out its frames. WPE WebKit is the
port of WebKit made for embedding without a toolkit, and its view backend of WPEBackend-fdo hands
out every frame the web process rendered (`engines/linux_wpe.rs`, the `wpe` feature).

- **Libraries.** Opened at run time when a web view asks for `GpuSurface` or `Offscreen`:
  `libWPEWebKit-2.0.so.1` (or the 1.1 and 1.0 API), `libwpe-1.0.so.1`,
  `libWPEBackend-fdo-1.0.so.1` (1.6 or later), GLib, `libEGL.so.1` and `libX11.so.6`. WebKit is
  opened with `RTLD_LOCAL | RTLD_DEEPBIND`, so it never meets the symbols of WebKitGTK, which the
  `Embedded` engine opens. On Debian and Ubuntu the packages are `libwpewebkit-*` (one of the
  three APIs), `libwpe-1.0-1` and `libwpebackend-fdo-1.0-1`. Without them the factory reports
  `Embedded` only, and WebKitGTK embeds the page.
- **Thread.** WPE runs on a thread of its own with a GLib main context. The backend is initialized
  once there (`wpe_loader_init` with WPEBackend-fdo, `wpe_fdo_initialize_for_egl_display` with a
  surfaceless EGL display where Mesa has it), and every call of WPE is made there; what WebKit
  reports comes back to the UI thread as for WebKitGTK.
- **Frames.** The exportable of each view takes the buffers of the web process through
  `export_dmabuf_resource`: the planes of a DMA-BUF with their DRM format and modifier. Each is
  published as a frame (its descriptors duplicated for the frame) and imported by the renderer as
  `DMA_BUF_FILE_DESCRIPTOR` with all its planes: EGL for Skia and Vello on OpenGL, the Vulkan and
  wgpu imports for Vello and ProGPU. The buffer goes back to the web process
  (`dispatch_release_buffer`) when the frame is retired. WebKit renders the next frame after
  `dispatch_frame_complete`, which the engine gives every 16 ms while it publishes, about 60
  frames a second. A wl_drm buffer or a buffer in shared memory is given back and not shown: no
  CPU image of the page is displayed. The formats are ARGB, XRGB, ABGR and XBGR with 8 bits a
  channel.
- **Size and visibility.** `resize` sets the device scale factor and the size of the view in
  device-independent pixels; hidden, the view leaves the visible activity state, and focus maps to
  the focused state.
- **Input.** Pointer events, the wheel (40 pixels a line) and keys (key symbols of X, with the key
  codes of the X server) go through the input events of libwpe. Committed text of an input method
  is inserted (`InsertText`); the text input that follows a key WebKit typed is not inserted
  twice. The cursor follows the link or editable text under the pointer
  (`mouse-target-changed`).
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
- **Left.** The composition of an input method shown in the page: committed text is inserted,
  but the preedit stays in the input method's own window until then. Showing it needs a
  `WebKitInputMethodContext` of the engine's own (a GObject subclass whose `get_preedit` gives
  the composition and whose `notify_cursor_area` gives the caret), registered at run time against
  the class layout of the WebKit version loaded. Snapshots, a proxy and a profile of the view's
  own, and requests for new windows (WebKitGTK has them). Accessibility: WPE exposes the page in
  an AT-SPI tree of the web process; attaching it under the control's node of the window's tree
  needs a reference from that node to the web process's root (its bus name and object path, which
  the WPE API does not hand out yet). Pacing the frames by the presentation: the frame mailbox
  tells a producer when a frame is published, not when the window presented it, so WebKit is let
  render the next frame on a 16 ms timer; a presented notification of the frame path would replace
  it. The latency and GPU time of the frames, to be recorded in the Linux virtual machine.

## 3. The browser engine

The frame is sandboxed from the application.

- **A document given as text** has the full page interface. It also reports the link under the
  pointer as the status text, and its requests for new windows (links with a target and
  `window.open`), which open nothing of their own.
- **A page loaded from an address:** the browser reports only that a load ended. Its errors, its
  navigations inside the frame, its title and its history are not reported, and scripts and
  messages are refused.

Sign-in runs in a popup window of the browser.
