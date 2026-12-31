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
| Activation & view lifecycle | `framework_view.rs` | Initializes WinRT (`RoInitialize`), runs `CoreApplication.Run` with a Rust `IFrameworkViewSource` / `IFrameworkView`, sets `FERROUI_SHADER_CACHE_DIR` to `LocalCacheFolder` and defaults `PROGPU_WGPU_BACKEND=dx12` for `CompositionSwapChainPanel` when unset, selects a `UwpSurfaceKind` (`AngleCoreWindow`, `CompositionSwapChainPanel`, `DirectCoreWindow`), manages `SetWindow`, `Load`, `Run`, `Suspending` (drop-safe `SuspensionDeferral`, `Compositor::trim_all_on_current_thread(Background)` + `IDXGIDevice3::Trim`), `Resuming`, `MemoryManager.AppMemoryUsageIncreased` (`Critical` trim on High/OverLimit pressure), `Exiting`, and clean event unsubscription. |
| UI dispatcher | `uwp_dispatcher_impl.rs` | `IDispatcherImpl` / `IControlledDispatcherImpl` / `IDispatcherImplWithPendingInput` over `CoreDispatcher.RunAsync` and `CreateThreadpoolTimer`, driving `ProcessEvents(ProcessOneAndAllPending)`. |
| Platform & lifetime | `uwp_platform.rs` | Binds UWP services (initializing `D3D11AngleWin32PlatformGraphics` strictly for `AngleCoreWindow`, matching `UiThreadRenderTimer` to live HDMI refresh rate clamped to `30..=240` FPS so 120 Hz Xbox displays render at 120 FPS, `KeyboardDevice`, `DefaultPlatformSettings`, hotkeys) and implements `UwpLifetime` (`ISingleViewApplicationLifetime`, `ISingleTopLevelApplicationLifetime`, `IControlledApplicationLifetime`). |
| `CoreWindow` & Composition surfaces | `core_window_surface.rs`, `composition_surface.rs` | Provides three XAML-free surface hosts: (1) `SwapChainGlSurface` over `CreateSwapChainForCoreWindow` for ANGLE/Skia, (2) `CompositionSwapChainPanelSurface` (`"SwapChainPanel"`) over `Windows.UI.Composition` (`Compositor` + `CreateTargetForCurrentView` + `SpriteVisual` + `ICompositorInterop::CreateCompositionSurfaceForSwapChain` + `ISwapChainPanelNative`, closing superseded surface brushes and swapchain surfaces via `IClosable::Close`) for ProGPU (`ferroui-progpu-rust` / `ferroui-progpu`), and (3) `CoreWindowNativeSurface` (`"CoreWindow"`) for Direct2D (`ferroui-direct2d`), plus `IDXGIDevice3::Trim` on suspend and memory pressure. |
| Controller & keyboard input | `uwp_input.rs` | Routes `CoreWindow.KeyDown`/`KeyUp`, `CoreDispatcher.AcceleratorKeyActivated` (Alt/F10), and `CoreWindow.CharacterReceived` into FerroUI (`KeyDeviceType::Gamepad` / `KeyDeviceType::Keyboard`), drops `GamepadA` auto-repeats, and maps `GamepadView` to clean shutdown. |
| Analog gamepad & vibration | `uwp_gamepad.rs`, `gamepad_state.rs` | Opt-in `Windows.Gaming.Input.Gamepad` polling (12.5 Hz resting idle timer, frame-rate while active), hotplug handling, and 4-channel vibration (grip + Xbox Impulse Triggers) with panic-safe motor stop. |
| WinRT text input & OSK | `uwp_text_input.rs` | Bridges `ITextInputMethodImpl` to `Windows.UI.Text.Core.CoreTextEditContext` and exposes `Windows.UI.ViewManagement.InputPane` (`IInputPane`, `TryShow`/`TryHide`, `OccludedRect`) on `SwapChainTopLevelImpl`. |
| App data & HDMI | `app_data.rs`, `hdmi.rs`, `uwp_log.rs`, `process_end.rs` | Queries `MemoryManager` usage/limits (suggests GPU cache = `limit / 16`), opens `LocalState` diagnostic logging + `OutputDebugString`, queries/switches HDMI modes, and exits cleanly from a dedicated thread. |
| WinRT MicroCom bindings | `interop/uwp.idl`, `interop/` | Zero `windows` crate: `windows-sys` + `microcom-codegen` bindings with SHA-1 UUIDv5 verification of every parameterized WinRT delegate IID in `interop_tests.rs`. |
| Gamepad debug server (opt-in) | `debug_server.rs`, `debug_server/` | Behind `feature = "debug-server"` (off by default): unauthenticated HTTP test server on port `8791` using WinRT `InputInjector` for automated console testing. |

---

## 2. Renderer Matrix & Surface Hosting on Retail Xbox Series X|S

`ferroui-uwp` supports four FerroUI renderers on UWP / Xbox Series X|S (all XAML-free; select via
`ferroui_uwp::run_app_with_surface(UwpSurfaceKind::..., ...)` or `ControlCatalog.Xbox` Cargo
features):

| Renderer | `ControlCatalog.Xbox` feature | Surface Kind & Descriptor | Presentation Path | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **Skia + ANGLE (D3D11)** *(default)* | `angle` *(default)* | `UwpSurfaceKind::AngleCoreWindow` | `IDXGIFactory2::CreateSwapChainForCoreWindow` wrapped by ANGLE `SwapChainGlSurface` | Default production path; zero cold shader compile stall (~60 fps, ~140 MB on Home). |
| **ProGPU Rust (`ferroui-progpu-rust`, DX12)** | `--no-default-features --features progpu-rust` | `UwpSurfaceKind::CompositionSwapChainPanel` (`"SwapChainPanel"`) | `wgpu::SurfaceTargetUnsafe::SwapChainPanel` → `Windows.UI.Composition` `SpriteVisual` (`ISwapChainPanelNative`) | Ships a v2 zero-Naga SM 5.1 DXBC AOT table (`ordinary-dx12-sm51.fdz`, covering split `NativeVectorSolidPath.wgsl`, masked/chained `NativeVectorGradientBox.wgsl`, all 6 split `NativeLayerEffects`, and all 6 auxiliary render engines) + `.fdx2` atomic disk cache in `LocalCacheFolder` (`FERROUI_SHADER_CACHE_DIR`), bounded multi-worker pipeline prewarming (`FERROUI_PROGPU_PREWARM_WORKERS`), opt-in HDR10/scRGB (`FERROUI_PROGPU_HDR=hdr10\|scrgb`) and present-mode selection (`FERROUI_PROGPU_PRESENT_MODE`), and live `dxbc_cache_stats()` telemetry. |
| **ProGPU C++ (`ferroui-progpu`, `ProGPU.Native` DX12)** | `--no-default-features --features progpu` | `UwpSurfaceKind::CompositionSwapChainPanel` (`"SwapChainPanel"`) | `WGPUSurfaceSourceSwapChainPanel` → `Windows.UI.Composition` `SpriteVisual` | Uses the same XAML-free `CompositionSwapChainPanel` host, `wgpu-native` `PASSTHROUGH_SHADERS` + `progpu_native_device_set_stage_shader_factory` + lazy WGSL deferral, shares the single bundled v2 `ordinary-dx12-sm51.fdz` table and `.fdx2` disk cache with `ferroui-progpu-rust` (zero Naga, zero FXC on ordinary UI), split `NativeVectorSolidPath.wgsl` + unmasked/masked/chained `NativeVectorGradientBox.wgsl`, opt-in HDR10/scRGB + `FERROUI_PROGPU_PRESENT_MODE`, and live `dxbc_cache_stats()` `/state` telemetry. |
| **Direct2D (`ferroui-direct2d`, D3D11)** | `--no-default-features --features direct2d` | `UwpSurfaceKind::DirectCoreWindow` (`"CoreWindow"`) | `IDXGIFactory2::CreateSwapChainForCoreWindow` (`DXGI_ALPHA_MODE_IGNORE`, `DXGI_SCALING_STRETCH`) | Loads `dcomp.dll` dynamically (no hard `dcomp.dll` import in AppContainer), omits `IDCompositionTarget::SetRoot(nullptr)` on teardown (avoiding UWP/Xbox `0xC0000409` `STOWED_EXCEPTION` crashes), and falls back cleanly if `D3D11_CREATE_DEVICE_VIDEO_SUPPORT` is unavailable. |

### XAML-free `Windows.UI.Composition` `SwapChainPanel` host (`composition_surface.rs`)

Both `wgpu` (`SwapChainPanel`) and Dawn (`WGPUSurfaceSourceSwapChainPanel`) expect a COM pointer
implementing `ISwapChainPanelNative` (`{63aad0b8-7c24-40ff-85a8-640d944cc325}`) without requiring
XAML (`Windows.UI.Xaml`). `composition_surface.rs` activates `Windows.UI.Composition.Compositor`
via `api-ms-win-core-winrt-l1-1-0!RoActivateInstance` (zero `combase.dll` import), binds
`CreateTargetForCurrentView()` to a root `SpriteVisual` sized to `CoreWindow` DIPs, and implements
`ISwapChainPanelNative::SetSwapChain` via `ICompositorInterop::CreateCompositionSurfaceForSwapChain`
+ `CreateSurfaceBrushWithSurface(Stretch::Fill)`. On drop it closes the target, sprite, and
compositor via `IClosable::Close` **without** calling `target.SetRoot(nullptr)`.

### DX12 SM 5.1 DXBC v2 cache, AOT table (`LocalCacheFolder`), HDR & Prewarm

Xbox Dev Mode and Windows UWP run `wgpu` on DX12 via `d3dcompiler_47.dll` (FXC SM 5.1), where
cold compilation of large shaders can otherwise take seconds per pipeline.
`ferroui-uwp` sets `FERROUI_SHADER_CACHE_DIR` to `ApplicationData.Current.LocalCacheFolder`
(`IApplicationData2::LocalCacheFolder`, falling back to `LocalFolder`) and defaults
`PROGPU_WGPU_BACKEND=dx12` for `CompositionSwapChainPanel` when unset. Both `ferroui-progpu-rust`
and `ferroui-progpu` (C++ `ProGPU.Native`, via `progpu_native_device_set_stage_shader_factory` +
`wgpuDeviceCreateShaderModuleDxbcPassthrough`) install a `PASSTHROUGH_SHADERS` DXBC module
factory (`dxbc_cache.rs`):

1. Hashes the WGSL stage request directly (`stage_source_key`: normalized WGSL source, stage,
   entry points, canonical bind-group layout signature, and workgroup zero-init flag) and checks
   the shared bundled zlib-compressed v2 AOT table `ordinary-dx12-sm51.fdz` (`FDZ2`) — **zero
   `naga` parsing, zero disk I/O, and zero FXC compiles on hit** across both Rust and C++ ProGPU.
2. Falls back to the shared zero-Naga atomic `.fdx2` disk cache in `FERROUI_SHADER_CACHE_DIR`
   (also supporting legacy v1 `.fdz` / `.dxbc` tables and promoting v1 disk hits to `.fdx2`).
3. On a miss (e.g., custom shaders), translates WGSL to HLSL SM 5.1 via `naga 31`, compiles via
   dynamic `d3dcompiler_47.dll!D3DCompile`, persists `.fdx2` atomically, and hands the DXBC to
   `create_shader_module_passthrough` / `wgpuDeviceCreateShaderModuleDxbcPassthrough`. Live
   counters are exposed via `ferroui_progpu_rust::dxbc_cache_stats()` and
   `ferroui_progpu::dxbc_cache_stats()`, and surfaced in `ControlCatalog.Xbox`'s `/state`
   debug endpoint alongside active `renderer`, `surface_kind`, `hdmi`, and `memory` telemetry.
4. Background pipeline prewarming runs asynchronously after Frame 1 (bounded parallel workers
   `clamp(available_parallelism / 2, 1, 4)` in Rust, overridable via
   `FERROUI_PROGPU_PREWARM_WORKERS`, and hot-first lean prewarm in C++).
   Optional swapchain HDR output (`FERROUI_PROGPU_HDR=hdr10` for `Rgb10a2Unorm` or `scrgb` for
   `Rgba16Float`, with automatic SDR fallback) and present mode (`FERROUI_PROGPU_PRESENT_MODE`)
   work identically in both `ferroui-progpu-rust` and `ferroui-progpu`. Set
   `FERROUI_SHADER_CACHE=off` to bypass caching for diagnostics.

### Public ANGLE Swap-Chain Surface (`AngleCoreWindow`)

The default `ferroui-uwp` path renders via **Skia (Ganesh, OpenGL ES)** on **ANGLE over Direct3D 11**:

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
   `UwpLifetime::active_changed(false)` / `input_active_changed(false)`, trims FerroUI compositor
   and active renderer caches via `Compositor::trim_all_on_current_thread(MemoryTrimLevel::Background)`
   (releasing GPU scratch resources and flushing pipeline caches asynchronously), and calls
   `IDXGIDevice3::Trim()`.
3. Under live memory pressure (`MemoryManager.AppMemoryUsageIncreased` reaching `High` (`2`) or
   `OverLimit` (`3`)), the host dispatches `Compositor::trim_all_on_current_thread(MemoryTrimLevel::Critical)`
   and `IDXGIDevice3::Trim()` onto the UI thread to prevent container termination.
4. On `CoreApplication.Resuming`, rendering resumes, the root visual invalidates, and gamepads
   refresh.

---

## 5. Building, Packaging, and Auditing `ControlCatalog.Xbox`

Because UWP executables run in an `AppContainer` without desktop DLLs (`opengl32.dll`, `gdi32.dll`,
`d3d9.dll`, `dcomp.dll`, `user32.dll`, `ole32.dll`, `oleaut32.dll`, `userenv.dll`, `usp10.dll`,
`fontsub.dll`, desktop `vcruntime140.dll`), `ControlCatalog.Xbox`:

1. Links the **static C runtime** (`-C target-feature=+crt-static`, `/MT`) and sets
   `FERROUI_PDFIUM_DOWNLOAD=0` (since prebuilt Windows PDFium archives link `/MD`).
2. Passes `/APPCONTAINER`, `/DELAYLOAD:<dll>`, `/IGNORE:4199`, and `delayimp.lib` from
   `samples/ControlCatalog.Xbox/uwp_link.rs` (including `user32.dll`, `ole32.dll`, `oleaut32.dll`,
   `userenv.dll`, and `dcomp.dll` so non-ANGLE renderers such as `progpu-rust` and `direct2d` stay
   AppContainer-clean).
3. Disables desktop-only `WebView2` (`control-catalog` with `default-features = false`) and hides
   desktop-only catalog pages via `control_catalog::view_models::PageFilter`.
4. Packages and signs an `.msix` with `scripts/uwp/package-uwp.ps1`, audits binary imports with
   `scripts/uwp/audit-imports.ps1`, and can be deployed to a retail Xbox Series X|S in Developer
   Mode with `scripts/uwp/console/deploy-xbox.sh` (`--app catalog`, `--app probe`, or
   `--app renderers`) or the manual `.github/workflows/xbox-uwp.yml` workflow.
