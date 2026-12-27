#pragma once

// FerroUI C++20 Windowless Split-Thread Game Engine Host Helper (Issue #1731, Epics E4.1-E4.3).
// Thin RAII wrapper over `ferroui.h` for DX12 / Xbox GDK / Vulkan / Metal / Offscreen game engines.

#include <cstdint>
#include <cstdlib>
#include <cstring>
#if defined(__cpp_exceptions) || defined(_CPPUNWIND)
#include <stdexcept>
#endif
#include <string>
#include <utility>
#include <vector>

#include "ferroui.h"

#ifndef FERROUI_ENGINE_HOST_TYPES_DEFINED
#define FERROUI_ENGINE_HOST_TYPES_DEFINED

// Exact C ABI layout mirrors of `src/FerroUI.CApi/engine_host_types.rs` (`#[repr(C)]`).
struct FerroEngineHdrConfig {
    bool enabled = false;
    double paper_white_nits = 200.0;
    double max_luminance_nits = 1000.0;
    bool pre_tonemap_emissive = false;
    uint32_t format = 0;
};

struct FerroEngineUpscaleConfig {
    uint32_t mode = 0;
    bool emit_reactive_mask = false;
    double reactive_scale = 0.9;
    bool hud_less_overlay = false;
};

struct FerroEngineColorVisionConfig {
    uint32_t mode = 0;
    double strength = 1.0;
    bool simulate_only = false;
};

struct FerroEngineFrameToken {
    uint64_t frame_index = 0;
    bool dirty = false;
    double dirty_x = 0.0;
    double dirty_y = 0.0;
    double dirty_width = 0.0;
    double dirty_height = 0.0;
    uint32_t width_px = 0;
    uint32_t height_px = 0;
    double dpi_scale = 1.0;
    uint64_t scene_revision = 0;
};

struct FerroDx12RenderParams {
    void* command_list = nullptr;
    uint64_t render_target_view = 0;
    void* render_target_resource = nullptr;
    uint64_t reactive_mask_rtv = 0;
    uint64_t depth_stencil_view = 0;
    bool clear_before_draw = false;
    FerroEngineHdrConfig hdr{};
    FerroEngineUpscaleConfig upscale{};
    FerroEngineColorVisionConfig color_vision{};
};

struct FerroVulkanRenderParams {
    void* command_buffer = nullptr;
    void* image_view = nullptr;
    void* image = nullptr;
    void* reactive_mask_view = nullptr;
    bool clear_before_draw = false;
    FerroEngineHdrConfig hdr{};
    FerroEngineUpscaleConfig upscale{};
    FerroEngineColorVisionConfig color_vision{};
};

struct FerroMetalRenderParams {
    void* command_buffer = nullptr;
    void* drawable_texture = nullptr;
    void* reactive_mask_texture = nullptr;
    bool clear_before_draw = false;
    FerroEngineHdrConfig hdr{};
    FerroEngineUpscaleConfig upscale{};
    FerroEngineColorVisionConfig color_vision{};
};

struct FerroWgpuRenderParams {
    void* device = nullptr;
    void* queue = nullptr;
    void* target_view = nullptr;
    void* reactive_mask_view = nullptr;
    bool clear_before_draw = false;
    FerroEngineHdrConfig hdr{};
    FerroEngineUpscaleConfig upscale{};
    FerroEngineColorVisionConfig color_vision{};
};

struct FerroGamepadInputPacket {
    uint32_t player_index = 0;
    uint64_t device_id = 0;
    uint64_t buttons_mask = 0;
    double left_stick_x = 0.0;
    double left_stick_y = 0.0;
    double right_stick_x = 0.0;
    double right_stick_y = 0.0;
    double left_trigger = 0.0;
    double right_trigger = 0.0;
};

#endif // FERROUI_ENGINE_HOST_TYPES_DEFINED

namespace ferroui::gaming {

class EngineView {
public:
    EngineView() = default;
    ~EngineView() { reset(); }

    EngineView(const EngineView&) = delete;
    EngineView& operator=(const EngineView&) = delete;

    EngineView(EngineView&& other) noexcept : handle_(std::exchange(other.handle_, 0)) {}
    EngineView& operator=(EngineView&& other) noexcept {
        if (this != &other) {
            reset();
            handle_ = std::exchange(other.handle_, 0);
        }
        return *this;
    }

    static EngineView create_dx12(void* id3d12_device, void* id3d12_command_queue,
                                  int32_t width_px, int32_t height_px, double dpi_scale = 1.0) {
        return from_handle(ferro_view_create_external_dx12(id3d12_device, id3d12_command_queue, width_px, height_px, dpi_scale),
                           "ferro_view_create_external_dx12");
    }

    static EngineView create_vulkan(void* vk_device, void* vk_queue,
                                    int32_t width_px, int32_t height_px, double dpi_scale = 1.0) {
        return from_handle(ferro_view_create_external_vulkan(vk_device, vk_queue, width_px, height_px, dpi_scale),
                           "ferro_view_create_external_vulkan");
    }

    static EngineView create_metal(void* mtl_device, void* mtl_command_queue,
                                   int32_t width_px, int32_t height_px, double dpi_scale = 1.0) {
        return from_handle(ferro_view_create_external_metal(mtl_device, mtl_command_queue, width_px, height_px, dpi_scale),
                           "ferro_view_create_external_metal");
    }

    static EngineView create_offscreen(int32_t width_px, int32_t height_px, double dpi_scale = 1.0) {
        return from_handle(ferro_view_create_offscreen_rgba(width_px, height_px, dpi_scale),
                           "ferro_view_create_offscreen_rgba");
    }

    FerroHandle handle() const noexcept { return handle_; }
    explicit operator bool() const noexcept { return handle_ != 0; }

    void reset() noexcept {
        if (handle_ != 0) {
            (void)ferro_view_destroy_external(handle_);
            handle_ = 0;
        }
    }

    void set_root(FerroHandle root) {
        check(ferro_view_set_root_external(handle_, root), "ferro_view_set_root_external");
    }

    void set_modal_capture(bool active) {
        check(ferro_view_set_modal_capture(handle_, active), "ferro_view_set_modal_capture");
    }

    void resize(int32_t width_px, int32_t height_px, double dpi_scale = 1.0) {
        check(ferro_view_resize(handle_, width_px, height_px, dpi_scale), "ferro_view_resize");
    }

    void set_hdr(const FerroEngineHdrConfig& hdr) {
        check(ferro_view_set_hdr_options(handle_, &hdr), "ferro_view_set_hdr_options");
    }

    void set_upscale(const FerroEngineUpscaleConfig& upscale) {
        check(ferro_view_set_upscale_options(handle_, &upscale), "ferro_view_set_upscale_options");
    }

    void set_color_vision(const FerroEngineColorVisionConfig& cv) {
        check(ferro_view_set_color_vision(handle_, &cv), "ferro_view_set_color_vision");
    }

    // Call on the Game / UI thread; returns `dirty == false` when the Render thread can skip HUD redraw.
    FerroEngineFrameToken update(double dt_seconds) {
        FerroEngineFrameToken token{};
        check(ferro_view_update(handle_, dt_seconds, &token), "ferro_view_update");
        return token;
    }

    // Safe to call concurrently on the engine Render thread.
    void render_dx12(const FerroDx12RenderParams& params) const {
        check(ferro_view_render_dx12(handle_, &params), "ferro_view_render_dx12");
    }

    void render_vulkan(const FerroVulkanRenderParams& params) const {
        check(ferro_view_render_vulkan(handle_, &params), "ferro_view_render_vulkan");
    }

    void render_metal(const FerroMetalRenderParams& params) const {
        check(ferro_view_render_metal(handle_, &params), "ferro_view_render_metal");
    }

    int64_t render_offscreen(std::vector<uint8_t>& rgba) const {
        int64_t written = 0;
        check(ferro_view_render_offscreen_rgba(handle_, rgba.data(), static_cast<int64_t>(rgba.size()), &written),
              "ferro_view_render_offscreen_rgba");
        return written;
    }

    int32_t inject_pointer(int32_t kind, double x, double y, int32_t button = 0,
                           double wheel_x = 0.0, double wheel_y = 0.0, int32_t modifiers = 0) const {
        return ferro_view_inject_pointer(handle_, kind, x, y, button, wheel_x, wheel_y, modifiers);
    }

    int32_t inject_key(bool is_down, int32_t key_code, int32_t scan_code, int32_t modifiers = 0) const {
        return ferro_view_inject_key(handle_, is_down, key_code, scan_code, modifiers);
    }

    int32_t inject_text(const std::string& utf8) const {
        return ferro_view_inject_text(handle_, utf8.c_str(), static_cast<int64_t>(utf8.size()));
    }

    int32_t inject_gamepad(const FerroGamepadInputPacket& packet) const {
        return ferro_view_inject_gamepad_state(handle_, &packet);
    }

    int32_t inject_ray3d(double uv_x, double uv_y, int32_t kind, int32_t button = 0, int32_t modifiers = 0) const {
        return ferro_view_inject_ray3d(handle_, uv_x, uv_y, kind, button, modifiers);
    }

private:
    explicit EngineView(FerroHandle h) noexcept : handle_(h) {}

    static EngineView from_handle(FerroHandle h, const char* fn) {
        if (h == 0) {
#if defined(__cpp_exceptions) || defined(_CPPUNWIND)
            const char* err = ferro_last_error();
            throw std::runtime_error(std::string(fn) + " failed: " + (err ? err : "unknown error"));
#else
            (void)fn;
            std::abort();
#endif
        }
        return EngineView(h);
    }

    static void check(FerroStatus rc, const char* fn) {
        if (rc != FERRO_OK) {
#if defined(__cpp_exceptions) || defined(_CPPUNWIND)
            const char* err = ferro_last_error();
            throw std::runtime_error(std::string(fn) + " failed (" + std::to_string(rc) + "): " + (err ? err : ""));
#else
            (void)fn;
            std::abort();
#endif
        }
    }

    FerroHandle handle_ = 0;
};

} // namespace ferroui::gaming
