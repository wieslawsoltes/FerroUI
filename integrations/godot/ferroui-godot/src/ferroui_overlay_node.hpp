#pragma once

// Godot 4 GDExtension FerroUiOverlay bridge sharing Godot's `RenderingDevice`
// (`DRIVER_RESOURCE_LOGICAL_DEVICE` / `DRIVER_RESOURCE_COMMAND_QUEUE` / `DRIVER_RESOURCE_TEXTURE`)
// directly with FerroUI's windowless engine-host C ABI (Issue #1731, Epic E4.5).

#include <cstdint>

#include "ferroui.h"
#include "ferroui_engine_host.hpp"

namespace ferroui::godot {

enum class DriverApi : uint32_t {
    OffscreenRgba = 0,
    Dx12 = 1,
    Vulkan = 2,
    Metal = 3,
};

class FerroUiOverlayNode {
public:
    FerroUiOverlayNode(DriverApi api, void* driver_device, void* driver_queue,
                       int32_t width_px, int32_t height_px, double dpi_scale) {
        switch (api) {
            case DriverApi::Dx12:
                view_ = ferroui::gaming::EngineView::create_dx12(driver_device, driver_queue, width_px, height_px, dpi_scale);
                break;
            case DriverApi::Vulkan:
                view_ = ferroui::gaming::EngineView::create_vulkan(driver_device, driver_queue, width_px, height_px, dpi_scale);
                break;
            case DriverApi::Metal:
                view_ = ferroui::gaming::EngineView::create_metal(driver_device, driver_queue, width_px, height_px, dpi_scale);
                break;
            default:
                view_ = ferroui::gaming::EngineView::create_offscreen(width_px, height_px, dpi_scale);
                break;
        }
        api_ = api;
    }

    FerroEngineFrameToken process_step(double delta_seconds) {
        return view_.update(delta_seconds);
    }

    void render_vulkan_inline(void* vk_cmd_buf, void* vk_image_view, void* vk_image, bool hdr) const {
        FerroVulkanRenderParams params{};
        params.command_buffer = vk_cmd_buf;
        params.image_view = vk_image_view;
        params.image = vk_image;
        params.clear_before_draw = false;
        params.hdr.enabled = hdr;
        params.hdr.paper_white_nits = 200.0;
        params.hdr.max_luminance_nits = 1000.0;
        params.hdr.format = hdr ? 1u : 0u;
        view_.render_vulkan(params);
    }

    bool forward_gui_pointer(int32_t kind, double x, double y, int32_t button) const {
        return view_.inject_pointer(kind, x, y, button) != FERRO_INPUT_IGNORED;
    }

    bool forward_diegetic_uv(double u, double v, int32_t kind, int32_t button) const {
        return view_.inject_ray3d(u, v, kind, button) != FERRO_INPUT_IGNORED;
    }

    DriverApi driver_api() const noexcept { return api_; }
    ferroui::gaming::EngineView& view() noexcept { return view_; }

private:
    DriverApi api_ = DriverApi::OffscreenRgba;
    ferroui::gaming::EngineView view_;
};

} // namespace ferroui::godot
