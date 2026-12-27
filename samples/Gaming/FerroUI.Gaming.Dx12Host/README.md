# FerroUI.Gaming.Dx12Host (Windows PC & Xbox Series X|S GDK Reference Host)

Canonical DirectX 12 C++20 reference sample for Issue #1731 (Epic E4.4) showing how to embed a 4K 120 Hz FerroUI HUD directly into a game engine's active `ID3D12GraphicsCommandList` without creating an OS window or adding an extra `ExecuteCommandLists` submission.

## Features Demonstrated
- **Zero-copy inline DX12 command-list recording** via `ferro_view_create_external_dx12` + `ferro_view_render_dx12` (`bindings/cpp/ferroui_engine_host.hpp`) and `ProGPU.Native`'s `progpu_native_dx12_render_into_command_list`.
- **Strict split-thread pipeline:** Game Thread runs `GameInput` arbitration + `ferro_view_update(1.0 / 120.0)` while Render Thread consumes the immutable `FerroEngineFrameToken` snapshot with `dirty == false` skip hints.
- **HDR10 & scRGB UI compositing:** Configures `paper_white_nits` (`220 nits`) and `RGB10A2` / `RGBA16F` post-tonemap HUD rendering.
- **AMD FSR 4.1.2 & Frame Generation interop:** Supports both post-upscale native 4K HUD compositing (`LoadOp::Load`) and dirty-tracked transparent HUD-less overlays for frame generation.
- **Xbox Series X|S GDKX support:** Pass `-DFERROUI_XBOX_GDKX=ON` to link `d3d12_xs`, `xgameruntime`, and `gameinput`.

## Building

```sh
# 1. Build ferroui-capi with engine-host enabled
cargo build --release -p ferroui-capi --features engine-host

# 2. Configure & build the DX12 reference host (Windows PC or Xbox GDKX)
cmake -S samples/Gaming/FerroUI.Gaming.Dx12Host -B build/dx12host
cmake --build build/dx12host --config Release
```
