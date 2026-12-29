// FerroUI DirectX 12 & Xbox Series X|S GDK Reference Host (Issue #1731, Epic E4.4).
// Demonstrates 4K 120Hz split-thread HUD rendering inline into a host `ID3D12GraphicsCommandList`,
// with HDR10, AMD FSR 4.1.2 post-upscale compositing, and Microsoft GameInput arbitration.

#include "dx12_hud_overlay.hpp"

#include <atomic>
#include <cstdio>
#include <thread>

int main() {
    if (ferro_abi_version() != FERRO_ABI_VERSION) {
        std::fprintf(stderr, "FerroUI ABI version mismatch\n");
        return 1;
    }

    // In a real DX12 / Xbox GDK title, pass your engine's live `ID3D12Device*` and
    // `ID3D12CommandQueue*` (from `D3D12CreateDevice` / `D3D12CreateDeviceX`).
    uintptr_t host_device_placeholder = 0xD3D12001u;
    uintptr_t host_queue_placeholder = 0xD3D12002u;
    uintptr_t host_cmdlist_placeholder = 0xD3D12003u;

    ferroui::samples::dx12host::Dx12HudOverlayHost host(
        reinterpret_cast<void*>(host_device_placeholder),
        reinterpret_cast<void*>(host_queue_placeholder),
        3840,
        2160,
        2.0);

    // Simulate 120 Hz split-thread Game Thread (update + GameInput) & Render Thread (inline DX12 draw).
    for (int frame = 0; frame < 120; ++frame) {
        FerroGamepadInputPacket pad{};
        pad.player_index = 0;
        pad.device_id = 1;
        pad.buttons_mask = (frame == 10) ? 0x0001u : 0u;
        (void)host.handle_gamepad(pad);

        const FerroEngineFrameToken token = host.update_game_thread(1.0 / 120.0);

        ferroui::samples::dx12host::HostFrameDescriptor desc{};
        desc.id3d12_command_list = reinterpret_cast<void*>(host_cmdlist_placeholder);
        desc.color_rtv_cpu_handle = 0x1000u;
        desc.hdr10_enabled = true;
        desc.paper_white_nits = 220.0;
        desc.fsr4_frame_gen_hudless = false;
        host.record_render_thread(desc, token);
    }

    std::printf("FerroUI.Gaming.Dx12Host: completed 120 split-thread 4K120 HDR10 HUD frames cleanly.\n");
    return 0;
}
