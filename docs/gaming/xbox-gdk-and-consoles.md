# FerroUI + ProGPU for Xbox (PC GDK & Series X|S), Handhelds & Game Consoles

This guide documents FerroUI's complete console & game-engine architecture implemented for
[Issue #1731](https://github.com/wieslawsoltes/FerroUI/issues/1731).

## 1. Architecture Overview

| Layer | Crates / Directories | Capabilities |
| :--- | :--- | :--- |
| **ProGPU Native RHI & Gaming Core** | `third_party/ProGPU`, `src/ProGPU/FerroUI.ProGPU`, `src/ProGPU/FerroUI.ProGPU.Rust` | Internal `progpu::rhi` HAL, native D3D12 / `d3d12_x`, Vulkan & Metal inline command-buffer injection, offline DXIL SM 6.6 + Mesa ACO FP16 tuning, ASD SODB/PSDB export, HDR10/scRGB + paper-white nits, AMD FSR 4.1.2 / Lite + HUD-less Frame Gen + MRT reactive mask, colorblind daltonization, zero-copy NV12 & P010 HDR10 video. |
| **Windowless Engine Host & SDKs** | `src/FerroUI.CApi/engine_host.rs`, `bindings/{cpp,csharp,lua}`, `src/FerroUI.Gaming.Bevy`, `integrations/{unity,godot,unreal}`, `samples/Gaming/FerroUI.Gaming.Dx12Host` | Split-thread `ferro_view_update(dt)` / `ferro_view_render_*()` with clean-frame skipping, input arbitration bitmasks, Lua/Luau bindings, zero-FFI Bevy plugin, Unity URP/HDRP, Godot 4 GDExtension, UE5 `FSceneViewExtensionBase`. |
| **Gaming Input** | `src/FerroUI.Gaming.Input`, `src/Windows/FerroUI.Win32/input/{game_input.rs,xbox_osk.rs}`, `src/Browser/FerroUI.Browser/webapp/modules/ferroui/gamepad.ts` | Microsoft `GameInput` (`IGameInput` v2/v3/v4) + XInput fallback, 4-channel Xbox Impulse Triggers, DualSense adaptive triggers, Linux `evdev`, Apple `GCController`, Browser analog/rumble, `InputActionMap`, dynamic `<InputGlyph>`, public `XYFocus` engagement, Virtual Cursor & Pointer Lock, Xbox `XGameUiShowTextEntryAsync` OSK. |
| **Spatial UI Audio** | `src/FerroUI.Audio`, `src/FerroUI.Audio.Windows` | `ElementSoundPlayer` (`Auto`/`On`/`Off`), Wwise/FMOD `IAudioFeedbackSink` interception with control screen coordinates, procedural 48 kHz PCM bank, `XAudio2` (< 5 ms voice pool) + `X3DAudio` (Windows Sonic / Dolby Atmos), CoreAudio/PipeWire/WebAudio adapters. |
| **Diegetic 3D UI** | `src/FerroUI.Media3D/viewport_2d_visual_3d.rs`, `src/ProGPU/FerroUI.ProGPU*/scene3d.rs` | `Viewport2DVisual3D` live 2D-on-3D surfaces with BVH barycentric-to-UV pointer routing, curved holographic menu showcase in `ControlCatalog`, HDR `RGBA16Float` 3D output, Reverse-Z host depth-buffer occlusion, zero-copy video brushes. |
| **Console XR, Xbox Live & PlayFab** | `src/FerroUI.Gaming.Console`, `src/FerroUI.Themes.Console`, `src/FerroUI.Gaming.Xbox`, `samples/Gaming/FerroUI.Xbox.TestHost`, `scripts/xbox/` | `ConsoleInsetsManager` (90% Title-Safe / 95% Action-Safe / overscan), automated XAG contrast (`>= 4.5:1`) & 10-foot font (`>= 28px@1080p`) audit, TTS/STT closed captions, GDK `Constrained`/`Suspended` (`< 50 ms` trim), `XUser`, Achievements, free PlayFab Foundation Mode, 10K Private Playtest packaging. |
| **Handhelds, SteamOS & Partner SPI** | `src/FerroUI.Gaming.Handheld`, `src/FerroUI.Gaming.Steam`, `src/FerroUI.Gaming.PartnerSpi` | ROG Xbox Ally / Legion Go / MSI Claw FSR 4.1.2 Lite + PSDB + idle power governor; Steam Deck Gamescope HDR + Vulkan + Steam Input + `ShowGamepadTextInput`; NDA-free Closed-Console Partner SPI (`IConsoleRhiPartner` / `IConsolePlatformServices`) + automated conformance suite for PS5 & Switch/Switch 2. |

## 2. Retail Xbox Console Dev Mode & `Xbox CLI` Workflow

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

## 3. Advanced Shader Delivery (SODB → PSDB) & Mesa ACO

- Run `progpu-shader-cook` (in `third_party/ProGPU/tools/`) at build time to emit static SM 6.6 DXIL blobs tuned for the Xbox **Mesa ACO** compiler (`float16_t` math, `WaveReadLaneFirst` scalarized uniforms, static root signatures).
- Run `capture-perf-sodb.ps1` to export a closed deterministic **SODB** covering 100% of FerroUI/ProGPU pipeline keys for cloud **PSDB** precompilation on Xbox PC and handhelds (`0 ms` first-frame shader hitch).

## 4. Closed-Console Partner Integration (PlayStation 5 & Nintendo Switch / Switch 2)

Licensed console partners do **not** need to fork FerroUI or ProGPU:
1. Implement `progpu_rhi_custom` (C ABI in `third_party/ProGPU`) and/or `IConsoleRhiPartner` + `IConsolePlatformServices` (Rust SPI in `src/FerroUI.Gaming.PartnerSpi`).
2. Run `ferroui_gaming_partner_spi::run_partner_spi_conformance_suite(&mut partner_backend)` to validate inline command-buffer recording, HDR10/scRGB capability negotiation, VRAM budget enforcement, `< 50 ms` suspend trim, offline shader cache export, haptics/adaptive triggers, and OSK handling strictly across the public SPI boundary.
