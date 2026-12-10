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
| `GpuSurface` | The engine renders into a GPU surface that is composed with FerroUI's content. |
| `Offscreen` | The engine renders off screen, and FerroUI draws its frames. |

What each platform supports today, before an engine is made
(`IWebViewEngineFactory::capabilities`):

| Platform | Modes | Why |
|---|---|---|
| Windows | `Embedded`, `GpuSurface` | `GpuSurface` hosts the page with a composition controller in a DirectComposition visual of the host window, and the window forwards the mouse to it. The visual is composed by the system beside FerroUI's swap chain, not inside FerroUI's scene. An engine made where DirectComposition is not available reports `Embedded` only. |
| macOS | `Embedded` | `WKWebView` has no public API that hands out its frames as GPU textures. Capturing the web view's window with ScreenCaptureKit needs the Screen Recording permission and shows the system's recording indicator, so it is not a default (section 2.1, #1755). |
| iOS | `Embedded` | No public API gives the frames of a `WKWebView` as GPU textures, and the private layer-sharing interfaces are not used (section 2.1). |
| Linux | `Embedded` | WebKitGTK draws through GTK and gives out no frames. A WPE WebKit engine with DMA-BUF frames is planned (#1753). |
| Android | `Embedded` | Rendering the web view into a `Surface` imported as an external texture is planned (#1754). |
| Browser | `Embedded` | The page of a cross-origin frame cannot be read by the application, so no WebGL or WebGPU texture path exists. A same-origin frame could only be read on the CPU. Drawing an element into a canvas (the HTML-in-Canvas proposal) is behind flags in one browser and is not used until it is a web standard. |

No mode shows a CPU image of the page. A snapshot (`capture_preview_async`) is a PNG of the
visible page for the application to keep, never a display path. The GPU frame path for
`GpuSurface` and `Offscreen` on the frame contracts of the media stack is planned in #1750: the
common part is #1751 and the Windows part is #1752. When it lands, the page is composed inside
FerroUI's scene, so FerroUI content can draw above it.

### 2.1 Frames of `WKWebView` on macOS and iOS (#1755)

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
  imports without a copy into Skia Graphite on Metal, Skia on CGL, Vello on Metal and Quartz.

What capturing the web view's window costs:

- **The Screen Recording permission.** A stream starts only after the user allows the application
  in Privacy & Security, Screen & System Audio Recording, also for a window of the application
  itself. The first request shows the system's prompt; once denied, the user must change it in
  System Settings, and the application must be restarted to see the change. Recent macOS versions
  ask the user again, periodically, whether the application may keep recording. The content
  sharing picker of macOS 14 avoids the permission but requires the user to pick what is shared
  each time, which a control cannot ask for.
- **The recording indicator.** While a stream runs, macOS shows that the application records the
  screen. A web page in a window must not look like a screen recording to the user.
- **A composited window.** The window server composes only windows that are on screen: a window
  ordered out or minimized delivers no frames. The captured window must stay ordered in, so it is
  a second window of the application that the user could find (Mission Control, the window list),
  unless it is hidden in ways whose capture behaviour must be measured (off the screen's bounds,
  fully transparent, behind FerroUI's window).
- **At least one composition of delay.** A frame reaches the stream after the window server
  composed the captured window, and reaches FerroUI's scene at FerroUI's next frame: the page
  trails scrolling and pointer input by at least one display refresh beyond `Embedded`.
- **Input, focus, input methods and accessibility belong to the hidden window.** FerroUI would
  forward the pointer and keys to it, the input method would compose in it, and VoiceOver would
  find the page in a window the user does not see. Each is work of its own, and accessibility
  cannot be made seamless with public interfaces.

Outcome:

- **macOS.** `Embedded` stays the mode of `WKWebView`. The permission prompt, the recording
  indicator and the hidden second window rule ScreenCaptureKit out as a default. It is kept only
  as a possible opt-in `GpuSurface` that names the Screen Recording permission, and it is not
  offered until a prototype is measured on the build Mac: latency from a page change to FerroUI's
  frame, the GPU time of the import in each backend, the behaviour of the permission (first
  request, denial, the periodic confirmation), and whether an off-screen, transparent or covered
  window still delivers frames. If an off-screen window delivers none, the opt-in is dropped,
  because a visible second window cannot be shipped.
- **iOS.** There is no public frame path: ScreenCaptureKit does not exist there, and ReplayKit
  records the whole screen of the application with a prompt, not one view. `Embedded` stays, and
  FerroUI content cannot draw above the page in its rectangle.
- **Both.** No CPU image of the page is ever displayed: snapshots stay a way to save the page, not
  to show it.

## 3. The browser engine

The frame is sandboxed from the application.

- **A document given as text** has the full page interface. It also reports the link under the
  pointer as the status text, and its requests for new windows (links with a target and
  `window.open`), which open nothing of their own.
- **A page loaded from an address:** the browser reports only that a load ended. Its errors, its
  navigations inside the frame, its title and its history are not reported, and scripts and
  messages are refused.

Sign-in runs in a popup window of the browser.
