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
| macOS | `Embedded` | `WKWebView` has no public API that hands out its frames as GPU textures. Capturing the web view's window with ScreenCaptureKit is under investigation (#1755); it needs the Screen Recording permission. |
| iOS | `Embedded` | No public API gives the frames of a `WKWebView` as GPU textures, and the private layer-sharing interfaces are not used. |
| Linux | `Embedded` | WebKitGTK draws through GTK and gives out no frames. A WPE WebKit engine with DMA-BUF frames is planned (#1753). |
| Android | `Embedded` | Rendering the web view into a `Surface` imported as an external texture is planned (#1754). |
| Browser | `Embedded` | The page of a cross-origin frame cannot be read by the application, so no WebGL or WebGPU texture path exists. A same-origin frame could only be read on the CPU. Drawing an element into a canvas (the HTML-in-Canvas proposal) is behind flags in one browser and is not used until it is a web standard. |

No mode shows a CPU image of the page. A snapshot (`capture_preview_async`) is a PNG of the
visible page for the application to keep, never a display path. The GPU frame path for
`GpuSurface` and `Offscreen` on the frame contracts of the media stack is planned in #1750: the
common part is #1751 and the Windows part is #1752. When it lands, the page is composed inside
FerroUI's scene, so FerroUI content can draw above it.

## 3. The browser engine

The frame is sandboxed from the application.

- **A document given as text** has the full page interface. It also reports the link under the
  pointer as the status text, and its requests for new windows (links with a target and
  `window.open`), which open nothing of their own.
- **A page loaded from an address:** the browser reports only that a load ended. Its errors, its
  navigations inside the frame, its title and its history are not reported, and scripts and
  messages are refused.

Sign-in runs in a popup window of the browser.
