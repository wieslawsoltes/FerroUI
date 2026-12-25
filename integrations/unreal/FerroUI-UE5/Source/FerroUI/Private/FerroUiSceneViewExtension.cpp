#include "FerroUiSceneViewExtension.h"

namespace ferroui::ue5 {

FFerroUiSceneViewExtension::FFerroUiSceneViewExtension(ERhiBackend Backend, void* NativeDevice, void* NativeQueue,
                                                       int32_t WidthPx, int32_t HeightPx, double DpiScale)
    : Backend_(Backend) {
    switch (Backend) {
        case ERhiBackend::D3D12:
            View_ = ferroui::gaming::EngineView::create_dx12(NativeDevice, NativeQueue, WidthPx, HeightPx, DpiScale);
            break;
        case ERhiBackend::Vulkan:
            View_ = ferroui::gaming::EngineView::create_vulkan(NativeDevice, NativeQueue, WidthPx, HeightPx, DpiScale);
            break;
        case ERhiBackend::Metal:
            View_ = ferroui::gaming::EngineView::create_metal(NativeDevice, NativeQueue, WidthPx, HeightPx, DpiScale);
            break;
        default:
            View_ = ferroui::gaming::EngineView::create_offscreen(WidthPx, HeightPx, DpiScale);
            break;
    }
}

FerroEngineFrameToken FFerroUiSceneViewExtension::TickGameThread(double DeltaSeconds) {
    return View_.update(DeltaSeconds);
}

void FFerroUiSceneViewExtension::RecordPostTonemapPass_RenderThread(
    void* NativeCmdBuffer, uint64_t Dx12RtvPtr, void* NativeColorTexture,
    const FFerroUiPassSettings& Settings) const {
    FerroEngineHdrConfig Hdr{};
    Hdr.enabled = Settings.bEnableHdr10;
    Hdr.paper_white_nits = Settings.PaperWhiteNits;
    Hdr.max_luminance_nits = 1000.0;
    Hdr.pre_tonemap_emissive = Settings.bPreUpscaleDiegetic;
    Hdr.format = Settings.bEnableHdr10 ? 2u : 0u;

    FerroEngineUpscaleConfig Upscale{};
    Upscale.mode = Settings.bPreUpscaleDiegetic ? 2u : (Settings.bFsrFrameGenHudLess ? 1u : 0u);
    Upscale.emit_reactive_mask = Settings.bPreUpscaleDiegetic;
    Upscale.reactive_scale = 0.9;
    Upscale.hud_less_overlay = Settings.bFsrFrameGenHudLess;

    if (Backend_ == ERhiBackend::D3D12) {
        FerroDx12RenderParams Params{};
        Params.command_list = NativeCmdBuffer;
        Params.render_target_view = Dx12RtvPtr;
        Params.render_target_resource = NativeColorTexture;
        Params.clear_before_draw = Settings.bFsrFrameGenHudLess;
        Params.hdr = Hdr;
        Params.upscale = Upscale;
        View_.render_dx12(Params);
    } else if (Backend_ == ERhiBackend::Vulkan) {
        FerroVulkanRenderParams Params{};
        Params.command_buffer = NativeCmdBuffer;
        Params.image_view = NativeColorTexture;
        Params.clear_before_draw = Settings.bFsrFrameGenHudLess;
        Params.hdr = Hdr;
        Params.upscale = Upscale;
        View_.render_vulkan(Params);
    } else if (Backend_ == ERhiBackend::Metal) {
        FerroMetalRenderParams Params{};
        Params.command_buffer = NativeCmdBuffer;
        Params.drawable_texture = NativeColorTexture;
        Params.clear_before_draw = Settings.bFsrFrameGenHudLess;
        Params.hdr = Hdr;
        Params.upscale = Upscale;
        View_.render_metal(Params);
    }
}

} // namespace ferroui::ue5
