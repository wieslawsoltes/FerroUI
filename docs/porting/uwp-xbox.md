# UWP App Host for Xbox & Windows (`ferroui-uwp`)

`ferroui-uwp` (`src/Windows/FerroUI.Uwp`) hosts FerroUI as a native Rust UWP (`AppContainer`)
application directly on WinRT `CoreWindow` — without XAML, without an `HWND`, and without calling
`Win32Platform::initialize`. It targets standalone applications on **Xbox Series X|S** (retail
Developer Mode or Microsoft Store UWP apps) as well as **Windows 10/11** UWP hosts.

For a comparison between Xbox UWP apps (`ferroui-uwp`) and Xbox GDK games (`FerroUI.Gaming.*` +
ProGPU), see [docs/gaming/xbox-gdk-and-consoles.md](../gaming/xbox-gdk-and-consoles.md).

---

## 1. Architecture Overview

| Module | Path | Responsibility |
| :--- | :--- | :--- |
| Activation & view lifecycle | `framework_view.rs` | Initializes WinRT (`RoInitialize`), runs `CoreApplication.Run` with a Rust `IFrameworkViewSource` / `IFrameworkView`, manages `SetWindow`, `Load`, `Run`, `Suspending` (drop-safe `SuspensionDeferral`), `Resuming`, `Exiting`, and clean event unsubscription. |
| UI dispatcher | `uwp_dispatcher_impl.rs` | `IDispatcherImpl` / `IControlledDispatcherImpl` / `IDispatcherImplWithPendingInput` over `CoreDispatcher.RunAsync` and `CreateThreadpoolTimer`, driving `ProcessEvents(ProcessOneAndAllPending)`. |
| Platform & lifetime | `uwp_platform.rs` | Binds UWP services (`D3D11AngleWin32PlatformGraphics`, `UiThreadRenderTimer`, `KeyboardDevice`, `DefaultPlatformSettings`, hotkeys) and implements `UwpLifetime` (`ISingleViewApplicationLifetime`, `ISingleTopLevelApplicationLifetime`, `IControlledApplicationLifetime`). |
| `CoreWindow` surface | `core_window_surface.rs` | Creates a flip-model DXGI swap chain on ANGLE's D3D11 device via `IDXGIFactory2::CreateSwapChainForCoreWindow` using `ferroui_win32::open_gl::angle::SwapChainGlSurface::with_swap_chain_factory`, tracks `WindowMetrics`, and calls `IDXGIDevice3::Trim` on suspend. |
| Controller & keyboard input | `uwp_input.rs` | Routes `CoreWindow.KeyDown`/`KeyUp`, `CoreDispatcher.AcceleratorKeyActivated` (Alt/F10), and `CoreWindow.CharacterReceived` into FerroUI (`KeyDeviceType::Gamepad` / `KeyDeviceType::Keyboard`), drops `GamepadA` auto-repeats, and maps `GamepadView` to clean shutdown. |
| Analog gamepad & vibration | `uwp_gamepad.rs`, `gamepad_state.rs` | Opt-in `Windows.Gaming.Input.Gamepad` polling (12.5 Hz resting idle timer, frame-rate while active), hotplug handling, and 4-channel vibration (grip + Xbox Impulse Triggers) with panic-safe motor stop. |
| WinRT text input & OSK | `uwp_text_input.rs` | Bridges `ITextInputMethodImpl` to `Windows.UI.Text.Core.CoreTextEditContext` and exposes `Windows.UI.ViewManagement.InputPane` (`IInputPane`, `TryShow`/`TryHide`, `OccludedRect`) on `SwapChainTopLevelImpl`. |
| App data & HDMI | `app_data.rs`, `hdmi.rs`, `uwp_log.rs`, `process_end.rs` | Queries `MemoryManager` usage/limits (suggests GPU cache = `limit / 16`), opens `LocalState` diagnostic logging + `OutputDebugString`, queries/switches HDMI modes, and exits cleanly from a dedicated thread. |
| WinRT MicroCom bindings | `interop/uwp.idl`, `interop/` | Zero `windows` crate: `windows-sys` + `microcom-codegen` bindings with SHA-1 UUIDv5 verification of every parameterized WinRT delegate IID in `interop_tests.rs`. |
| Gamepad debug server (opt-in) | `debug_server.rs`, `debug_server/` | Behind `feature = "debug-server"` (off by default): unauthenticated HTTP test server on port `8791` using WinRT `InputInjector` for automated console testing. |

---

## 2. Rendering & Public ANGLE Swap-Chain Surface

`ferroui-uwp` renders via **Skia (Ganesh, OpenGL ES)** on **ANGLE over Direct3D 11**:

1. `AngleWin32PlatformGraphicsFactory::try_create(None, None)` creates the D3D11 ANGLE platform
   graphics (Feature Level 11 on Xbox Series X|S).
2. `ferroui_win32::open_gl::angle::SwapChainGlSurface::with_swap_chain_factory(...)` lets any host
   outside `ferroui-win32` provide a `CreateSwapChainFunc`:
   ```rust
   pub type CreateSwapChainFunc = Arc<
       dyn Fn(&IDXGIFactory2, &IUnknown, &mut DXGI_SWAP_CHAIN_DESC1)
           -> Result<ComPtr<IDXGISwapChain1>, String>
           + Send
           + Sync,
   >;
   ```
3. `core_window_surface.rs` receives the `IDXGIFactory2` derived from ANGLE's own adapter
   (`IDXGIDevice::GetAdapter -> IDXGIAdapter::GetParent`), sets `DXGI_ALPHA_MODE_IGNORE` and
   `DXGI_SCALING_STRETCH`, and calls `IDXGIFactory2::CreateSwapChainForCoreWindow` on the UI thread
   (`UiThreadRenderTimer` keeps swap-chain creation, resize, and `Present(1, 0)` on the `CoreWindow`
   thread because `CoreWindow` is not agile).
4. ANGLE wraps the swap-chain back buffer (`ID3D11Texture2D`) as an `EglSurface` via
   `AngleWin32EglDisplay::wrap_direct3d11_texture_with_offset`. ANGLE never touches the `CoreWindow`.
5. If `Present` returns a DXGI device-lost HRESULT (`DXGI_ERROR_DEVICE_REMOVED` /
   `DXGI_ERROR_DEVICE_RESET` / `DXGI_ERROR_DEVICE_HUNG`), `SwapChainGlRenderTarget` notifies
   `EglContext::notify_context_lost()` so the compositor recreates the context and swap chain.

---

## 3. Input, Focus, and On-Screen Keyboard

### Controller buttons (`CoreWindow` key events)

Xbox delivers controller buttons as `CoreWindow` virtual keys. `uwp_input.rs` forwards them with
`KeyDeviceType::Gamepad` so FerroUI's `XYFocus` directional navigation works out of the box,
matching `gamepad.ts` of the browser backend:

| Controller input | `Windows.System.VirtualKey` | FerroUI `Key` | Notes |
| :--- | :--- | :--- | :--- |
| D-pad / Left stick | `203..=206`, `211..=214` | `Up`, `Down`, `Left`, `Right` | Auto-repeats while held |
| A | `GamepadA` (`195`) | `Enter` | Auto-repeats dropped (`WasKeyDown`) so holding A clicks once |
| B | `GamepadB` (`196`) | `Escape` | Also marks `SystemNavigationManager.BackRequested` handled |
| X | `GamepadX` (`197`) | `Space` | — |
| Y | `GamepadY` (`198`) | `Apps` | Context menu |
| LB / RB | `200`, `199` | `PageUp`, `PageDown` | Auto-repeats while held |
| Menu | `GamepadMenu` (`207`) | `MediaPlayPause` | — |
| View | `GamepadView` (`208`) | *(host shutdown)* | Triggers clean `UwpLifetime::shutdown(0)` |

Analog sticks, triggers, and 4-channel rumble (grip + Impulse Triggers) are available on demand via
`UwpLifetime::enable_gamepad_input()`, `gamepad_reading(...)`, and `set_vibration(...)`.

### On-screen keyboard & IME (`CoreTextEditContext` + `InputPane`)

- `UwpInputPane` wraps `Windows.UI.ViewManagement.InputPane::GetForCurrentView()`, implements
  `ferroui_controls::platform::IInputPane`, and is registered on `SwapChainTopLevelImpl::set_extra_feature_provider`.
  Applications can observe `TopLevel::input_pane()` for `StateChanged` and `OccludedRect`.
- `UwpTextInputMethod` wraps `Windows.UI.Text.Core.CoreTextServicesManager::GetForCurrentView() -> CreateEditContext()`,
  implements `ITextInputMethodImpl`, maps `TextInputContentType` to `CoreTextInputScope` (numeric,
  PIN, email, URL, search, password, telephone, etc.), synchronizes surrounding UTF-16 text and
  ordered `CoreTextRange` selections, calls `NotifyFocusEnter` + `InputPane::TryShow` when a text
  control takes focus, and calls `NotifyFocusLeave` + `InputPane::TryHide` on blur or suspension.
- Physical keyboards attached to Xbox or PC UWP also deliver text through
  `CoreWindow.CharacterReceived` (coalescing UTF-16 surrogate pairs) when no `CoreTextEditContext`
  client is active.

---

## 4. Suspend, Resume, and Memory Budget

Retail Xbox UWP apps receive a ~1 GB memory limit (`MemoryManager.AppMemoryUsageLimit`).
`ControlCatalog.Xbox` configures `SkiaOptions::max_gpu_resource_size_bytes` via
`ferroui_uwp::suggested_gpu_cache_bytes(...)` (`limit / 16`, i.e., 64 MiB for a 1 GiB container)
and disables page frame caching (`set_cache_size(0)`), keeping Home memory usage around ~140 MB.

On `CoreApplication.Suspending`:
1. The host acquires an `ISuspendingDeferral` wrapped in a drop-safe `SuspensionDeferral` guard so
   even a panic or dropped dispatch still completes the deferral before the OS deadline.
2. On the UI thread, the host pauses rendering (`stop_rendering()`), pauses gamepad polling and
   zeros vibration motors, leaves CoreText focus and hides the `InputPane`, notifies
   `UwpLifetime::active_changed(false)` / `input_active_changed(false)`, and calls
   `IDXGIDevice3::Trim()` on ANGLE's DXGI device.
3. On `CoreApplication.Resuming`, rendering resumes, the root visual invalidates, and gamepads
   refresh.

---

## 5. Building, Packaging, and Auditing `ControlCatalog.Xbox`

Because UWP executables run in an `AppContainer` without desktop DLLs (`opengl32.dll`, `gdi32.dll`,
`d3d9.dll`, `usp10.dll`, `fontsub.dll`, desktop `vcruntime140.dll`), `ControlCatalog.Xbox`:

1. Links the **static C runtime** (`-C target-feature=+crt-static`, `/MT`) and sets
   `FERROUI_PDFIUM_DOWNLOAD=0` (since prebuilt Windows PDFium archives link `/MD`).
2. Passes `/APPCONTAINER`, `/DELAYLOAD:<dll>`, `/IGNORE:4199`, and `delayimp.lib` from
   `samples/ControlCatalog.Xbox/uwp_link.rs`.
3. Disables desktop-only `WebView2` (`control-catalog` with `default-features = false`) and hides
   desktop-only catalog pages via `control_catalog::view_models::PageFilter`.
4. Packages and signs an `.msix` with `scripts/uwp/package-uwp.ps1`, audits binary imports with
   `scripts/uwp/audit-imports.ps1`, and can be deployed to a retail Xbox Series X|S in Developer
   Mode with `scripts/uwp/console/deploy-xbox.sh` or the manual `.github/workflows/xbox-uwp.yml`
   workflow.
