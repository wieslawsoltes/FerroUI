# FerroUI + ProGPU for Xbox (GDK Games & UWP Apps), Handhelds & Game Consoles

This guide covers **both** Xbox software routes in FerroUI — **GDK** (games & game HUDs,
[Issue #1731](https://github.com/wieslawsoltes/FerroUI/issues/1731)) and **UWP** (standalone
Xbox apps, media players, and tools,
[Issue #2576](https://github.com/wieslawsoltes/FerroUI/issues/2576)) — as well as handhelds and
closed-console partner integration.

---

## 1. Choosing Between Xbox GDK (Games) and Xbox UWP (Apps)

Xbox runs two fundamentally different kinds of software. Choosing the right host up front avoids
building against APIs that do not exist in the target container:

| Dimension | **Xbox Games (GDK)** | **Xbox Apps (UWP — `ferroui-uwp`)** |
| :--- | :--- | :--- |
| **Use cases** | Game HUDs, in-game menus, diegetic 3D UI, engine overlays (UE5, Unity, Godot, Bevy, custom C++/Rust engines) | Standalone Xbox apps: media players, companion utilities, browsers/catalogs, ordinary FerroUI apps |
| **SDK & runtime** | Microsoft GDK (`Gaming.Xbox.Scarlett.x64` / `Gaming.Desktop.x64`) | Windows Runtime / UWP (`AppContainer`), much like Windows 10/11 |
| **Window model** | GDK game window or windowless host engine texture/command list (`ferro_view_render_*`) | WinRT `CoreWindow` (**no `HWND`**; `ferroui-win32` desktop windowing cannot be used directly) |
| **FerroUI host crate** | `src/FerroUI.CApi/engine_host.rs`, `src/FerroUI.Gaming.Xbox`, `samples/Gaming/FerroUI.Xbox.TestHost` | `src/Windows/FerroUI.Uwp` (`ferroui-uwp`), `samples/ControlCatalog.Xbox` |
| **Rendering** | ProGPU native DirectX 12 (`d3d12` / `d3d12_x`), inline engine command-list recording, HDR10/scRGB, FSR 4.1.2 / ASD SODB | Default: Skia (Ganesh OpenGL ES) over ANGLE (D3D11) via `CreateSwapChainForCoreWindow`; also supports **ProGPU Rust / C++ (DX12)** via XAML-free `Windows.UI.Composition` `SwapChainPanel` (`ISwapChainPanelNative`) with v2 zero-Naga SM 5.1 DXBC AOT + `.fdx2` `LocalCacheFolder` disk cache, multi-worker prewarm, opt-in HDR10/scRGB, and live HDMI refresh-rate matching (`30..=240` FPS), and **Direct2D (D3D11)** via direct `CoreWindow` swap chains |
| **Controller input** | Microsoft `GameInput` (`IGameInput` v2/v3/v4) + `XInput` fallback, 8 players, Impulse Triggers | `CoreWindow` `KeyDown`/`KeyUp` (`GamepadA`, `GamepadDPad*`, `GamepadLeftThumbstick*`, etc.) mapped to `KeyDeviceType::Gamepad` for XYFocus; `Windows.Gaming.Input.Gamepad` for analog sticks, triggers, and 4-motor vibration |
| **On-screen keyboard** | GDK `XGameUiShowTextEntryAsync` (`src/Windows/FerroUI.Win32/input/xbox_osk.rs`) | WinRT `CoreTextEditContext` + `Windows.UI.ViewManagement.InputPane` (`src/Windows/FerroUI.Uwp/uwp_text_input.rs`) |
| **Suspend & resume** | GDK app state notifications (`Constrained` / `Suspended`, `< 50 ms` trim) | `CoreApplication.Suspending` (RAII `SuspendingDeferral`, pause render loop & gamepad vibration, hide OSK, `Compositor::trim_all_on_current_thread(Background)` + `IDXGIDevice3::Trim`) / `CoreApplication.Resuming` + `MemoryManager.AppMemoryUsageIncreased` (`Critical` trim on High/OverLimit) |
| **Console memory limit** | Game title memory partition (multi-GB) | Retail Xbox UWP app container (~1 GB reported by `MemoryManager.AppMemoryUsageLimit`; `ControlCatalog.Xbox` uses ~140 MB on Home) |
| **Packaging & deployment** | `makepkg` / `xbapp` / Private Playtest (`scripts/xbox/`) | Signed `.msix` (`makeappx` + `signtool`, `/APPCONTAINER` + static CRT `/MT` + delay-loaded desktop DLLs), deployed via Xbox Device Portal (`scripts/uwp/`) |

### Which route should I pick?

- **Pick UWP (`ferroui-uwp`)** when you are shipping an **ordinary FerroUI application** (media
  player, client app, control gallery, tool) to retail Xbox Series X|S consoles (Developer Mode or
  Microsoft Store App submission). You do not need the GDK or an Xbox Partner NDA; standard
  Windows 10/11 SDK tools (`makeappx`, `signtool`) package the app into an `.msix` that installs on
  both retail Xbox (Developer Mode) and Windows 10/11 PCs. See
  [docs/porting/uwp-xbox.md](../porting/uwp-xbox.md) for the full host guide.
- **Pick GDK (`FerroUI.Gaming.*` + ProGPU)** when you are building a **game or engine-hosted UI**
  that needs direct `d3d12_x` inline command lists, AMD FSR 4.1.2 / Frame Generation pass
  separation, offline DXIL / Mesa ACO / ASD SODB shader delivery, `GameInput` 8-player/XUser
  attribution, or Xbox Live achievements and PlayFab integration.

### Supplying a custom DXGI swap chain to ANGLE from outside `ferroui-win32`

External hosts without an `HWND` (such as `ferroui-uwp` or a custom UWP/WinRT host) have two
public ways in `ferroui-win32` to render FerroUI through Skia + ANGLE on Direct3D 11:

1. **`ferroui_win32::open_gl::angle::SwapChainGlSurface::with_swap_chain_factory`** (high-level):
   Accepts a [`CreateSwapChainFunc`](../../src/Windows/FerroUI.Win32/open_gl/angle/swap_chain_gl_surface.rs)
   receiving `(&IDXGIFactory2, &IUnknown /* IDXGIDevice */, &mut DXGI_SWAP_CHAIN_DESC1)` so the host
   can call `IDXGIFactory2::CreateSwapChainForCoreWindow` (or any custom DXGI factory method).
   `SwapChainGlSurface` caches the wrapped `EglSurface`, resizes buffers when host metrics change,
   presents with configurable vsync (`Present(1, 0)` by default), and detects D3D11 device loss.
2. **`ferroui_win32::direct_x::IDirect3D11TexturePlatformSurface2`** (low-level):
   Automatically supported by `AngleD3DTextureFeature` on every `D3D11AngleWin32PlatformGraphics`
   context for hosts that want full per-frame ownership of `ID3D11Texture2D` creation and
   presentation.

---

## 2. Xbox UWP App Host Quickstart (`ferroui-uwp` & `ControlCatalog.Xbox`)

1. Build and test the UWP host and `SwapChainGlSurface` on Windows:
   ```pwsh
   cargo test -p ferroui-win32 --features angle --lib swap_chain_gl_surface
   cargo test -p ferroui-uwp
   ```
2. Build `ControlCatalog.Xbox` for Xbox Series X|S (static CRT `/MT`, PDFium download disabled):
   ```pwsh
   $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
   $env:FERROUI_PDFIUM_DOWNLOAD = '0'
   cargo build --target x86_64-pc-windows-msvc --profile xbox-test -p control-catalog-xbox
   ```
3. Package, sign, and audit imports for Developer Mode deployment:
   ```pwsh
   ./scripts/uwp/package-uwp.ps1 `
     -ExePath target\x86_64-pc-windows-msvc\xbox-test\control-catalog-xbox.exe `
     -ManifestPath samples\ControlCatalog.Xbox\AppxManifest.xml `
     -OutputDirectory out\control-catalog-xbox
   ./scripts/uwp/audit-imports.ps1 `
     -PackageDirectory out\control-catalog-xbox\stage `
     -OutputDirectory out\control-catalog-xbox\imports
   ```
4. Deploy the signed `.msix` and `.cer` to a retail Xbox Series X|S in Developer Mode via Xbox
   Device Portal or `scripts/uwp/console/deploy-xbox.sh`.

For full architectural notes (controller mapping, XYFocus, `CoreTextEditContext` / `InputPane`
OSK, suspend/resume + `IDXGIDevice3::Trim`, memory budgets, and the optional `debug-server`), see
[docs/porting/uwp-xbox.md](../porting/uwp-xbox.md).

---

## 3. Xbox GDK & Gaming Architecture Overview (Issue #1731)

| Layer | Crates / Directories | Capabilities |
| :--- | :--- | :--- |
| **ProGPU Native RHI & Gaming Core** | `third_party/ProGPU`, `src/ProGPU/FerroUI.ProGPU`, `src/ProGPU/FerroUI.ProGPU.Rust` | Internal `progpu::rhi` HAL, native D3D12 / `d3d12_x`, Vulkan & Metal inline command-buffer injection, offline DXIL SM 6.6 + Mesa ACO FP16 tuning, ASD SODB/PSDB export, HDR10/scRGB + paper-white nits, AMD FSR 4.1.2 / Lite + HUD-less Frame Gen + MRT reactive mask, colorblind daltonization, zero-copy NV12 & P010 HDR10 video. |
| **Windowless Engine Host & SDKs** | `src/FerroUI.CApi/engine_host.rs`, `bindings/{cpp,csharp,lua}`, `src/FerroUI.Gaming.Bevy`, `integrations/{unity,godot,unreal}`, `samples/Gaming/FerroUI.Gaming.Dx12Host` | Split-thread `ferro_view_update(dt)` / `ferro_view_render_*()` with clean-frame skipping, input arbitration bitmasks, Lua/Luau bindings, zero-FFI Bevy plugin, Unity URP/HDRP, Godot 4 GDExtension, UE5 `FSceneViewExtensionBase`. |
| **Gaming Input** | `src/FerroUI.Gaming.Input`, `src/Windows/FerroUI.Win32/input/{game_input.rs,xbox_osk.rs}`, `src/Browser/FerroUI.Browser/webapp/modules/ferroui/gamepad.ts` | Microsoft `GameInput` (`IGameInput` v2/v3/v4) + XInput fallback, 4-channel Xbox Impulse Triggers, DualSense adaptive triggers, Linux `evdev`, Apple `GCController`, Browser analog/rumble, `InputActionMap`, dynamic `<InputGlyph>`, public `XYFocus` engagement, Virtual Cursor & Pointer Lock, Xbox `XGameUiShowTextEntryAsync` OSK. |
| **Spatial UI Audio** | `src/FerroUI.Audio`, `src/FerroUI.Audio.Windows` | `ElementSoundPlayer` (`Auto`/`On`/`Off`), Wwise/FMOD `IAudioFeedbackSink` interception with control screen coordinates, procedural 48 kHz PCM bank, `XAudio2` (< 5 ms voice pool) + `X3DAudio` (Windows Sonic / Dolby Atmos), CoreAudio/PipeWire/WebAudio adapters. |
| **Diegetic 3D UI** | `src/FerroUI.Media3D/viewport_2d_visual_3d.rs`, `src/ProGPU/FerroUI.ProGPU*/scene3d.rs` | `Viewport2DVisual3D` live 2D-on-3D surfaces with BVH barycentric-to-UV pointer routing, curved holographic menu showcase in `ControlCatalog`, HDR `RGBA16Float` 3D output, Reverse-Z host depth-buffer occlusion, zero-copy video brushes. |
| **Console XR, Xbox Live & PlayFab** | `src/FerroUI.Gaming.Console`, `src/FerroUI.Themes.Console`, `src/FerroUI.Gaming.Xbox`, `samples/Gaming/FerroUI.Xbox.TestHost`, `scripts/xbox/` | `ConsoleInsetsManager` (90% Title-Safe / 95% Action-Safe / overscan), automated XAG contrast (`>= 4.5:1`) & 10-foot font (`>= 28px@1080p`) audit, TTS/STT closed captions, GDK `Constrained`/`Suspended` (`< 50 ms` trim), `XUser`, Achievements, free PlayFab Foundation Mode, 10K Private Playtest packaging. |
| **Handhelds, SteamOS & Partner SPI** | `src/FerroUI.Gaming.Handheld`, `src/FerroUI.Gaming.Steam`, `src/FerroUI.Gaming.PartnerSpi` | ROG Xbox Ally / Legion Go / MSI Claw FSR 4.1.2 Lite + PSDB + idle power governor; Steam Deck Gamescope HDR + Vulkan + Steam Input + `ShowGamepadTextInput`; NDA-free Closed-Console Partner SPI (`IConsoleRhiPartner` / `IConsolePlatformServices`) + automated conformance suite for PS5 & Switch/Switch 2. |

## 4. Retail Xbox Console Dev Mode & `Xbox CLI` (GDK) Workflow

1. Unlock any retail Xbox Series X|S via Microsoft's **Dev Mode Activation** app and enable **PC Remote Tools**.
2. Build and deploy `FerroUI.Xbox.TestHost`:
   ```pwsh
   ./scripts/xbox/build-gdk.ps1 -Platform Gaming.Xbox.Scarlett.x64 -Configuration Release
   ./scripts/xbox/deploy-xbapp.ps1 -ConsoleIp <XBOX_IP>
   ./scripts/xbox/capture-perf-sodb.ps1 -ConsoleIp <XBOX_IP>
   ```
3. Package for Microsoft's zero-certification **10K-player Private Playtest**:
   ```pwsh
   ./scripts/xbox/package-playtest.ps1
   ```
4. For live Xbox GDK API lookup from agentic tooling, connect Microsoft's official Xbox Documentation MCP endpoint: `https://docs.xbox.com/mcp`.

## 5. Advanced Shader Delivery (SODB → PSDB) & Mesa ACO

- Run `progpu-shader-cook` (in `third_party/ProGPU/tools/`) at build time to emit static SM 6.6 DXIL blobs tuned for the Xbox **Mesa ACO** compiler (`float16_t` math, `WaveReadLaneFirst` scalarized uniforms, static root signatures).
- Run `capture-perf-sodb.ps1` to export a closed deterministic **SODB** covering 100% of FerroUI/ProGPU pipeline keys for cloud **PSDB** precompilation on Xbox PC and handhelds (`0 ms` first-frame shader hitch).

## 6. Closed-Console Partner Integration (PlayStation 5 & Nintendo Switch / Switch 2)

Licensed console partners do **not** need to fork FerroUI or ProGPU:
1. Implement `progpu_rhi_custom` (C ABI in `third_party/ProGPU`) and/or `IConsoleRhiPartner` + `IConsolePlatformServices` (Rust SPI in `src/FerroUI.Gaming.PartnerSpi`).
2. Run `ferroui_gaming_partner_spi::run_partner_spi_conformance_suite(&mut partner_backend)` to validate inline command-buffer recording, HDR10/scRGB capability negotiation, VRAM budget enforcement, `< 50 ms` suspend trim, offline shader cache export, haptics/adaptive triggers, and OSK handling strictly across the public SPI boundary.
