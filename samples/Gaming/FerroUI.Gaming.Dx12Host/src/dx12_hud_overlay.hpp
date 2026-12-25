#pragma once

// Canonical Windows PC & Xbox Series X|S GDK DirectX 12 Inline Command-List HUD Host
// (Issue #1731, Epic E4.4).
//
// Demonstrates:
//  1. Zero-window `ferro_view_create_external_dx12` sharing the game's `ID3D12Device*` and
//     `ID3D12CommandQueue*`.
//  2. Split-thread `ferro_view_update(dt)` (Game Thread) -> `ferro_view_render_dx12(cmd_list, rtv)`
//     (Render Thread) with zero extra `ExecuteCommandLists` submissions and zero CPU-GPU stalls.
//  3. HDR10 (`DXGI_FORMAT_R10G10B10A2_UNORM` / `RGBA16F`) paper-white nit configuration and
//     AMD FSR 4.1.2 post-upscale native-resolution HUD & Frame-Gen HUD-less overlay split.
//  4. Microsoft `GameInput` polling + consumed-bitmask input arbitration (`FERRO_INPUT_CONSUMED_*`).

#include <cstdint>
#include <cstdio>

#include "ferroui.h"
#include "ferroui_engine_host.hpp"

namespace ferroui::samples::dx12host {

struct HostFrameDescriptor {
    void* id3d12_command_list = nullptr;
    uint64_t color_rtv_cpu_handle = 0;
    void* color_resource = nullptr;
    uint64_t reactive_mask_rtv_cpu_handle = 0;
    uint64_t depth_dsv_cpu_handle = 0;
    bool hdr10_enabled = true;
    double paper_white_nits = 220.0;
    bool fsr4_frame_gen_hudless = false;
    double dt_seconds = 1.0 / 120.0;
};

class Dx12HudOverlayHost {
public:
    Dx12HudOverlayHost(void* id3d12_device, void* id3d12_queue, int32_t width_px, int32_t height_px, double dpi_scale)
        : view_(ferroui::gaming::EngineView::create_dx12(id3d12_device, id3d12_queue, width_px, height_px, dpi_scale)) {
        FerroEngineHdrConfig hdr{};
        hdr.enabled = true;
        hdr.paper_white_nits = 220.0;
        hdr.max_luminance_nits = 1000.0;
        hdr.pre_tonemap_emissive = false;
        hdr.format = 2; // RGB10A2 HDR10 PQ on Xbox / RGBA16F scRGB on Windows HDR
        view_.set_hdr(hdr);

        FerroEngineUpscaleConfig fsr{};
        fsr.mode = 0; // Post-upscale native 4K HUD over 1080p->4K FSR 4.1.2 / Lite scene
        fsr.emit_reactive_mask = false;
        fsr.reactive_scale = 0.9;
        fsr.hud_less_overlay = false;
        view_.set_upscale(fsr);
    }

    // Called on the Game / UI thread before gameplay input consumption.
    bool handle_gamepad(const FerroGamepadInputPacket& packet) const {
        return view_.inject_gamepad(packet) != FERRO_INPUT_IGNORED;
    }

    // Called on the Game / UI thread once per simulation tick.
    FerroEngineFrameToken update_game_thread(double dt_seconds) {
        return view_.update(dt_seconds);
    }

    // Called on the Render thread inline inside the game's active `ID3D12GraphicsCommandList`.
    void record_render_thread(const HostFrameDescriptor& frame, const FerroEngineFrameToken& token) const {
        if (!token.dirty && frame.fsr4_frame_gen_hudless) {
            // Unchanged HUD-less overlay texture can be reused directly by FSR Frame Generation.
            return;
        }
        FerroDx12RenderParams params{};
        params.command_list = frame.id3d12_command_list;
        params.render_target_view = frame.color_rtv_cpu_handle;
        params.render_target_resource = frame.color_resource;
        params.reactive_mask_rtv = frame.reactive_mask_rtv_cpu_handle;
        params.depth_stencil_view = frame.depth_dsv_cpu_handle;
        params.clear_before_draw = frame.fsr4_frame_gen_hudless;
        params.hdr.enabled = frame.hdr10_enabled;
        params.hdr.paper_white_nits = frame.paper_white_nits;
        params.hdr.max_luminance_nits = 1000.0;
        params.hdr.pre_tonemap_emissive = false;
        params.hdr.format = frame.hdr10_enabled ? 2u : 0u;
        params.upscale.mode = frame.fsr4_frame_gen_hudless ? 1u : 0u;
        params.upscale.hud_less_overlay = frame.fsr4_frame_gen_hudless;
        params.upscale.reactive_scale = 0.9;
        view_.render_dx12(params);
    }

    ferroui::gaming::EngineView& view() noexcept { return view_; }

private:
    ferroui::gaming::EngineView view_;
};

} // namespace ferroui::samples::dx12host
