# Browser Multi-Window Support, App State, and Navigation

## 1. Overview & Compatibility

Original Avalonia's browser platform (`Avalonia.Browser`) threw `PlatformNotSupportedException` from `IWindowingPlatform.CreateWindow()` and limited browser applications to `BrowserSingleViewLifetime` with in-page overlay popups only.

FerroUI extends `ferroui-browser` with **real multi-window browser support enabled by default** (`BrowserPlatformOptions::enable_browser_windows = true`), while maintaining **100% backward compatibility** with existing single-view applications:

- Existing `start_browser_app("out", options)` / `setup_browser_app(...)` / `BrowserSingleViewLifetime` / `FerroView` apps continue to run identically without code changes, and can still open secondary `Window` instances in real browser popup windows on demand.
- Desktop-style multi-window applications (including **FerroDock** workspaces with floating `HostWindow`s) can now start directly in the browser via `AppBuilder::start_browser_app_with_classic_desktop_lifetime("out", &args, options)` (or `_and_shutdown_mode` / `setup_browser_app_with_classic_desktop_lifetime`).
- Setting `BrowserPlatformOptions::enable_browser_windows = false` restores the original Avalonia behavior where `IWindowingPlatform::create_window()` panics.

---

## 2. Architecture

### 2.1 Composable Deferred Top-Level (`BrowserWindowImpl` + `BrowserTopLevelImpl`)

Every browser window (`BrowserWindowImpl`) implements `IWindowImpl`, `IWindowBaseImpl`, `ITopLevelImpl`, `IDisposable`, and `IOptionalFeatureProvider` by composing a **deferred** `BrowserTopLevelImpl::new_deferred()`.

```text
Window (FerroUI.Controls)
  └── BrowserWindowImpl (IWindowImpl / IWindowBaseImpl / ITopLevelImpl)
        ├── Deferred BrowserTopLevelImpl (Compositor, InputHandler, EditContext,
        │     ElementBridge, Clipboard, DnD, Gamepad, RenderTargetBrowserSurface)
        ├── BrowserAccessibility (attached per window container)
        └── BrowserWindowManager (JS, modules/ferroui/browserWindows.ts)
              ├── MainPage        (#out container on opener document)
              ├── Popup           (window.open("about:blank", "_blank", "popup=yes,..."))
              └── InPageOverlay   (popup-blocker fallback OR frameless transient overlays)
```

**Why deferred host attachment matters:**

1. `Window::new()` runs before any user gesture or `show()` call; deferring `window.open()` until `IWindowBaseImpl::show()` ensures popup creation executes synchronously inside pointer/keyboard user-activation callbacks so browser popup blockers allow real OS windows.
2. Reusing `BrowserTopLevelImpl` guarantees every FerroUI browser subsystem—rendering (ProGPU, Skia, Vello, RenderWorker), input/IME/EditContext, `BrowserElementBridge` native pickers, clipboard, drag-and-drop, gamepad, screens, and `BrowserAccessibility`—works identically inside both the main page and every child popup window.
3. Promoting a popup-blocked `InPageOverlay` window to a real browser `Popup` (`BrowserWindowImpl::promote_to_browser_window()` or the overlay titlebar's `↗` button) calls `detach_host()` -> `attach_host()` on the same `BrowserTopLevelImpl`, preserving the entire FerroUI visual tree, bindings, focus, and view models without recreating the `Window`.

### 2.2 Window Host Kinds & FerroDock Transient Windows

`BrowserWindowHostKind` distinguishes four hosting states:

| Host Kind | When Used | DOM / Window Host |
|---|---|---|
| `Pending` | Before `show()`, after `hide()` of a popup, or when blocked under `BrowserWindowFallbackPolicy::Cancel` | None (deferred compositor waits cleanly) |
| `MainPage` | First regular top-level window when `BrowserPlatformOptions::main_window_element_id` is set (e.g. `"out"` in `ClassicDesktopStyleApplicationLifetime`) | Mounted in `#out`; dismisses `.ferroui-splash` on first rendered frame |
| `Popup` | Secondary windows, floating `HostWindow`s, dialogs (default when `enable_browser_windows = true`) | Real separate OS browser window via `window.open("about:blank", "_blank", "popup=yes,...")` |
| `InPageOverlay` | (a) Fallback when `window.open()` is blocked under `BrowserWindowFallbackPolicy::InPageOverlay` (default); (b) frameless non-activatable transient windows (`WindowDecorations::None`, `!activate`, `!show_in_taskbar`, `!is_dialog`) | Fixed overlay layer (`#ferroui-overlay-windows-root`) on the opener page |

**FerroDock window classification:**
- `HostWindow` (`WindowDecorations::Full` or `BorderOnly`, activatable): opens as a **real separate browser popup window** (`Popup`).
- `DragPreviewWindow` & `DockAdornerWindow` (`WindowDecorations::None`, `ShowActivated=False`, `ShowInTaskbar=False`, `IsHitTestVisible=False`): hosted in `InPageOverlay` with `pointer-events: none` so drag gestures over the main canvas are never interrupted and never trigger popup blockers.
- `PinnedDockWindow` (`WindowDecorations::None`, `ShowActivated=False`, `ShowInTaskbar=False`, `IsHitTestVisible=True`): hosted in `InPageOverlay` with `pointer-events: auto` so users can interact with auto-hide pinned tool flyouts seamlessly.

### 2.3 Coordinate System & Scaling

Browser screen and window APIs (`window.screenX/Y`, `window.moveTo/resizeTo`, `MouseEvent.screenX/Y`, `window.screen.availWidth/Height`) operate in **CSS logical pixels** (1.0 per DIP). Therefore:

- `BrowserTopLevelImpl::desktop_scaling()` returns `1.0` (matching macOS `FerroUI.Native`).
- `BrowserTopLevelImpl::render_scaling()` returns the owning window's `devicePixelRatio` (`devicePixelRatioOf(canvas)`), so backing canvases render at full native Retina/HiDPI resolution even when a main window and child popup sit on monitors with different DPI scales.
- Viewport screen origin accounts for browser chrome compensation: Firefox uses exact `window.mozInnerScreenX / mozInnerScreenY`; Chromium/Safari estimate outer-to-inner chrome offset from `outerWidth - innerWidth` and `outerHeight - innerHeight`.

---

## 3. Cross-Realm Safety & All-Backend Multi-Window Rendering

Objects created in a `window.open("about:blank", ...)` child document belong to the **child browsing context's JS realm**. Comparing them with opener-realm constructors (`instanceof Element`, `instanceof HTMLElement`, `instanceof HTMLCanvasElement`, `instanceof WebGL2RenderingContext`, `instanceof DOMException`) returns `false`.

All browser JS modules use [`modules/ferroui/realm.ts`](../../src/Browser/FerroUI.Browser/webapp/modules/ferroui/realm.ts) (`isElementLike`, `isHtmlElementLike`, `isSelectElementLike`, `isInputElementLike`, `isVideoElementLike`, `isWebGl2ContextLike`, `ownerDocumentOf`, `ownerWindowOf`, `isCrossWindowNode`, `getComputedStyleOf`, `devicePixelRatioOf`, `errorNameOf`) and resolve `ResizeObserver`, `matchMedia`, `requestAnimationFrame`, `performance.now()`, `getComputedStyle`, `EditContext`, clipboard, and native control hosts against the owning window/document.

### 3.1 Render Backend Strategy

| Backend | Modes | Multi-Window Implementation |
|---|---|---|
| **ProGPU** (`--features progpu`) | `WebGPU` | Single shared `GPUDevice` multiplexed by `targetId` in `ProGpuWebGpuBridge` (opcode 26 `CreateSurfaceTexture`). On cross-window canvases (`registerCrossWindowCanvas`), probes direct child-realm `GPUCanvasContext.configure({ device }) + getCurrentTexture()` once per child `Window`: **direct zero-copy WebGPU** when supported (Chrome/Edge, Firefox Nightly/WebGPU), and automatic **opener-realm WebGPU `OffscreenCanvas` proxy + 2D `globalCompositeOperation = "copy"` blit** right after `queue.submit` (opcode 70) when cross-realm WebGPU configuration is restricted (e.g. Safari/WebKit). Per-target resize tracking (`activeResizeTargets`) prevents simultaneous resizes across windows from clobbering snapshot resources. |
| **Skia** (default `skia`) | `WebGL2`, `WebGL1`, `Software2D` | Each window canvas receives its own WebGL context registered with Emscripten `GL` (`WebGlRenderTarget`) or its own 2D canvas blit surface (`SoftwareRenderTarget`), using cross-realm `isWebGl2ContextLike` detection, `installCrossRealmWebGlHasInstance()` (so Emscripten's `instanceof WebGLRenderingContext`/`WebGLTexture`/`WebGLBuffer` checks succeed on child-realm WebGL objects across Safari/Firefox/Chrome), and per-window `devicePixelRatio` sizing. |
| **Vello** (`--features vello`) | `WebGL2` (Hybrid), `Software2D` (CPU) | Shares the same `CanvasSurface` / `WebGlRenderTarget` / `SoftwareRenderTarget` abstractions per window canvas; `installCrossRealmWebGlHasInstance()` ensures `vello_gpu`'s `dyn_into::<WebGl2RenderingContext>()` recognizes child-window WebGL2 contexts transparently. |
| **RenderWorker** (`--threads`) | `OffscreenCanvas` worker | `CanvasSurface` transfers each window's `HTMLCanvasElement.transferControlToOffscreen()` to the dedicated render worker with its own `targetId`, rendering concurrently off the UI thread. |

### 3.2 Animation Frame Scheduling Across Windows

Browsers throttle `requestAnimationFrame` on hidden/occluded tabs. `TimerHelper` tracks all open child windows (`registerWindow` / `unregisterWindow`) and dynamically migrates the active rAF host to a visible, focused child window whenever the opener tab is minimized or covered—while normalizing timestamps onto the primary thread's monotonic `performance.now()` clock so animations never jump across host switches.

---

## 4. Major Browser Compatibility Matrix

| Capability | Chrome / Edge (Chromium) | Firefox | Safari (macOS) |
|---|---|---|---|
| Real separate popup window (`window.open("about:blank", "_blank", "popup=yes,...")`) | Supported (user gesture required) | Supported (user gesture required) | Supported (user gesture required; user may configure "Pop-up Windows") |
| Programmatic `moveTo` / `resizeTo` on child popup | Supported on `window.open` popups (clamped to screen work area) | Supported (subject to `dom.disable_window_move_resize` pref) | Supported on script-opened popups (clamped to screen) |
| Exact viewport screen origin | Chrome-offset estimation from `outerWidth/Height - innerWidth/Height` (and Window Management API when granted) | Exact `mozInnerScreenX` / `mozInnerScreenY` | Chrome-offset estimation |
| ProGPU WebGPU in child popup | Direct cross-realm `GPUCanvasContext` (zero-copy) or automatic `OffscreenCanvas` proxy fallback | Direct cross-realm `GPUCanvasContext` when WebGPU enabled, else proxy fallback | Automatic `OffscreenCanvas` WebGPU proxy + 2D blit if cross-realm `configure()` is restricted |
| Skia WebGL2 & Software2D / Vello WebGL2 | Supported per window canvas | Supported per window canvas | Supported per window canvas |
| Child popup `focus()` / `activate()` | Supported during user gesture or focused same-origin session | Supported | Supported during user gesture |
| Multi-monitor coordinates | Full multi-screen via `getScreenDetails()` (Window Management API) + `window.screen` fallback | `window.screen` (`availLeft`/`availTop`) | `window.screen` |
| Popup blocker graceful fallback | Automatic `InPageOverlay` with one-click `↗` pop-out promotion (or `Cancel` policy) | Automatic `InPageOverlay` + `↗` promotion | Automatic `InPageOverlay` + `↗` promotion |
| Parent unload child cleanup | `pagehide` closes all child popups automatically (avoids deprecated `unload` Permissions Policy violations) | `pagehide` closes all child popups automatically | `pagehide` closes all child popups automatically |
| CSP `style-src 'nonce-...'` | Opener `<style nonce>` automatically copied into popup `<head>` | Same | Same |
| Window icon (favicon) & dark/light `color-scheme` sync | Synced on open and live theme changes via `BrowserIconLoader` + `syncThemeToPopups` | Same | Same |
| Private browsing / restricted Web Storage | `AppStateHelper` wraps all storage access safely (`false`/`null`, never throws) | Same | Same |

---

## 5. Application State & Multi-Window Lifecycle

### 5.1 Multi-Window Visibility & Activation (`BrowserActivatableLifetime`)

In a multi-window browser session, minimizing or covering the main tab while a floating popup window remains visible must **not** push the application into background/deactivated state. `BrowserWindowManager.reportAggregateVisibility()` aggregates `document.visibilityState` across the main page and every open child window:

- The app stays foreground (`is_foreground() == true`) while **any** window is visible.
- `Deactivated` (`ActivationKind::Background`) fires only when **all** open windows become hidden.
- `BrowserActivatableLifetime` also tracks `active_window_id()` and `visible_window_count()`.

### 5.2 Shutdown & Unload Events (`BrowserPlatformLifetimeEvents`)

`BrowserPlatformLifetimeEvents` implements `IPlatformLifetimeEventsImpl` and is registered in `FerroLocator`:

- Main-page `beforeunload` fires `shutdown_requested`: handlers can set `cancel = true` to request the browser's unsaved-changes confirmation prompt.
- Main-page `pagehide` closes all open child popup windows (`closingFromCode = true`) so no orphaned `about:blank` windows linger after reload or navigation away (and avoids deprecated `unload` Permissions Policy violations in Chromium).

### 5.3 Persistent App State & Window Snapshot Restoration (`BrowserAppState`)

`BrowserAppState` (registered automatically in `FerroLocator`, accessed via `BrowserAppState::current()`) manages multi-window browser state safely across reloads:

- **Safe storage wrappers:** `save_session` / `load_session` / `remove_session` (`sessionStorage`) and `save_persistent` / `load_persistent` / `remove_persistent` (`localStorage`), with automatic fallback when storage is unavailable or quota-exceeded.
- **Window snapshot serialization:** `open_window_snapshots()` captures every live `BrowserWindowImpl` (`id`, `key`, `title`, `x`, `y`, `width`, `height`, `state`, `host_kind`, `route`) as zero-dependency JSON, and `save_open_windows_snapshot()` persists them to `sessionStorage`.
- **Auto-persist on unload:** When `auto_persist_windows` is enabled (default `true`), `beforeunload` automatically persists open child window snapshots to `sessionStorage`.
- **Gesture-safe post-reload restoration:** Because browsers forbid `window.open()` outside a user gesture on page load, `BrowserAppState::new()` loads saved child snapshots into a pending queue (`pending_window_snapshots()`). On the first user click (e.g. a "Restore floating windows" banner or button), calling `restore_pending_windows_with(|snapshot| ...)` restores each window inside a valid user activation and removes restored snapshots from the queue.
- **Lifecycle hooks:** `on_window_opened`, `on_window_closed`, `on_window_host_changed`, `on_window_blocked`, and `on_before_unload`.

---

## 6. Full Navigation Support in Multi-Window Scenarios

`BrowserNavigationHistory` connects browser history, URLs, and deep links to FerroUI routing while keeping open child browser windows alive:

### 6.1 Navigation Modes (`BrowserNavigationMode`)

| Mode | URL Behavior | Best For |
|---|---|---|
| `StateOnly` (default in `BrowserNavigationHistory::new()`) | Stores route + JSON state in `history.state` without altering the URL bar. Reload resumes at the existing session/position. | 100% backward compatibility with existing single-view apps |
| `Hash` | Synchronizes routes with `window.location.hash` (`#/docs/42`), listens to both `popstate` and `hashchange` for direct address-bar edits and bookmarks. | Static hosts without server-side URL rewriting (GitHub Pages, S3, local file servers, `FerroUI.Dock`) |
| `Path { base_path }` | Synchronizes routes with `window.location.pathname` under an optional `base_path` (e.g. `/app/docs/42`). Automatically falls back to state-only if `history.pushState` throws `SecurityError` (e.g. `file://`). | SPAs hosted with server-side fallback routing |

### 6.2 APIs

- `BrowserNavigationHistory::new(initial_route, on_change)` — backward-compatible `StateOnly` constructor.
- `BrowserNavigationHistory::with_options(initial_route, BrowserNavigationOptions { mode, initial_state }, on_change)` — full mode + `BrowserNavigationEvent { route, delta, state, kind }`.
- `BrowserNavigationHistory::initial_route_from_location(&mode)` — reads deep-linked initial route from `#hash`, `pathname + search`, or `history.state`.
- `push(route)`, `push_with_state(route, state_json)`, `replace(route)`, `replace_with_state(route, state_json)`.
- `go_back()`, `go_forward()`, `go(delta)`, `position()`, `can_go_back()`, `can_go_forward()`, `current_route()`, `current_state()`.

### 6.3 Multi-Window Navigation Safety

1. **SPA navigations never destroy child popups:** `Hash`, `Path`, and `StateOnly` transitions update `history` via `pushState`/`replaceState` and `hashchange` without triggering a full document reload, so all open child popup windows stay live and continue rendering.
2. **Child-window back-button protection:** Pressing `BrowserBack`, `Alt+ArrowLeft`, or mouse back button (button 3) while focus is inside an `about:blank` child popup is intercepted in capture phase, preventing the popup from navigating away and destroying its DOM, and forwarded to `ISystemNavigationManager` / `NavigationHelper_OnBackRequested`.
3. **Full page navigation / reload:** Navigating away from the opener page triggers `beforeunload` (persisting window snapshots via `BrowserAppState`) and `pagehide` (cleanly closing all child popup windows).

---

## 7. Verification

- **Rust unit tests (`cargo test -p ferroui-browser --lib`):** 347 tests covering `BrowserWindowImpl` geometry/z-order/host selection/disposal, `BrowserAppState` snapshot serialization and restore queue, `BrowserNavigationHistory` modes/events, `BrowserActivatableLifetime` multi-window visibility aggregation, `BrowserPlatformLifetimeEvents`, `BrowserIconLoader` data-URL encoding, and `BrowserWindowingPlatform` default-enabled vs opt-out behavior.
- **TypeScript / Node unit tests (`src/Browser/FerroUI.Browser/webapp`):**
  - `tests/browser-windows.test.mjs`: main host, popup CSP nonce/theme/favicon, popup-blocker overlay fallback & promotion, frameless transient `hitTestVisible`, modal blocker, child back-key interception, aggregate visibility, unload cleanup, `AppStateHelper` safe storage.
  - `tests/multi-window-realm.test.mjs`: `realm.ts` foreign-realm checks, `TimerHelper` rAF host migration across windows, `ProGpuWebGpuBridge` direct cross-window WebGPU vs automatic `OffscreenCanvas` proxy fallback.
  - `tests/navigation-helper.test.mjs`: `StateOnly`, `Hash` (`popstate` + `hashchange`), `Path` (`basePath` + `SecurityError` fallback).
- **Headless Chrome CDP E2E tests (`scripts/browser/tests/browser_windows.test.mjs`):**
  Verified across **ProGPU WebGPU**, **Skia WebGL2**, **Skia Software2D**, and **Vello WebGL2** against `examples/browser_windows`—testing real separate CDP popup targets, live rendered pixels in both main and popup windows, pointer clicks & keyboard typing inside child popups, programmatic resize/move, modal parent blocking, popup-blocker fallback + promotion, SPA navigation keeping popups open, `BrowserAppState` persistence across reload, and `BrowserSingleViewLifetime` backward compatibility.
