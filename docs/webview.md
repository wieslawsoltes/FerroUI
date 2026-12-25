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
| Windows | `Embedded`, `GpuSurface`, `Offscreen` | The composition controller renders into a `Windows.UI.Composition` visual that is shown nowhere; `Windows.Graphics.Capture` captures it into D3D11 textures, each copied on the GPU into a texture shared by an NT handle and shown in FerroUI's scene (#1752). Direct2D, Vello and ProGPU import those frames; a renderer on another adapter, or one that takes no NT handles, reports an error on the control. Where the system has no capture of visuals (before Windows 10 1903), `GpuSurface` is a DirectComposition visual of the host window composed beside FerroUI's swap chain, and `Offscreen` falls back to `Embedded`. Without composition controllers every mode is `Embedded`. |
| macOS | `Embedded` | `WKWebView` has no public API that hands out its frames as GPU textures. ScreenCaptureKit was measured against a real `WKWebView` and dropped even as an opt-in: off-screen, transparent, ordered-out, and child-below windows deliver no live frames, while a window occluded behind FerroUI freezes `requestAnimationFrame` (`document.visibilityState == "hidden"`) and evicts its backing store (section 2.4, #1755). |
| iOS | `Embedded` | No public API gives the frames of a `WKWebView` as GPU textures, and the private layer-sharing interfaces are not used (section 2.4). |
| Linux | `Embedded`; `GpuSurface`, `Offscreen` with WPE WebKit | WebKitGTK draws through GTK and gives out no frames. Built with the `wpe` feature and with WPE WebKit installed, the frame modes use a WPE WebKit engine with DMA-BUF frames (section 2.2), on X11 and Wayland. |
| Android | `Embedded`, `GpuSurface`, `Offscreen` | The frame modes where the renderer of the window imports shared GLES textures (Skia on GLES): the page is drawn into the `Surface` of a `SurfaceTexture` and shown in FerroUI's scene (section 2.3). With another renderer (Vello, Vulkan), or before the window has drawn its first frame, the engine reports `Embedded` only. |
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
  Windows DirectComposition `GpuSurface` above remains only where the system cannot capture
  visuals.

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
  codes of the X server) go through the input events of libwpe. The text input that follows a key
  WebKit typed is not inserted twice. The cursor follows the link or editable text under the
  pointer (`mouse-target-changed`).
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
- **Left.** Accessibility: WPE exposes the page in an AT-SPI tree of the web process, registered
  on the accessibility bus as an application of its own; attaching it under the control's node of
  the window's tree needs a reference from that node to the web process's root (its bus name and
  object path), which neither the WPE WebKit API (no accessibility function of `WebKitWebView`)
  nor libwpe hands out. Pacing the frames by the presentation: the frame mailbox tells a producer
  when a frame is published, not when the window presented it, so WebKit is let render the next
  frame on a 16 ms timer; a presented notification of the frame path would replace it. The
  latency and GPU time of the frames, to be recorded in the Linux virtual machine. The caret of a
  text field could come from `notify_cursor_area` of the input method context instead of the
  field's left edge, once the Linux virtual machine shows in which coordinates WebKit gives it.

### 2.3 The frame path on Android (#1754)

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
  navigations inside the frame, its title and its history are not reported, and scripts and
  messages are refused.

Sign-in runs in a popup window of the browser.
