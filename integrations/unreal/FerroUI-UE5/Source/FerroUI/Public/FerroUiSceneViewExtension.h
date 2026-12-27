#pragma once

// Unreal Engine 5 `FSceneViewExtensionBase` post-TSR / post-FSR4 / post-tonemap FerroUI pass
// (Issue #1731, Epic E4.5).
//
// In a full UE5 build (`WITH_ENGINE`), `FFerroUiSceneViewExtension` derives from
// `FSceneViewExtensionBase` and enqueues `ferro_view_render_dx12` / `_vulkan` / `_metal` directly
// inside RDG's `FRHICommandList::EnqueueLambda` on the RHI thread with zero extra submissions.

#include <cstdint>

#include "ferroui.h"
#include "ferroui_engine_host.hpp"

namespace ferroui::ue5 {

enum class ERhiBackend : uint32_t {
    Offscreen = 0,
    D3D12 = 1,
    Vulkan = 2,
    Metal = 3,
};

struct FFerroUiPassSettings {
    bool bEnableHdr10 = true;
    double PaperWhiteNits = 220.0;
    bool bFsrFrameGenHudLess = false;
    bool bPreUpscaleDiegetic = false;
};

class FFerroUiSceneViewExtension {
public:
    FFerroUiSceneViewExtension(ERhiBackend Backend, void* NativeDevice, void* NativeQueue,
                               int32_t WidthPx, int32_t HeightPx, double DpiScale);

    // Game Thread: advances FerroUI animations, bindings, and dirty layout.
    FerroEngineFrameToken TickGameThread(double DeltaSeconds);

    // RHI / Render Thread: records inline into UE5's native DX12 / Vulkan / Metal command buffer.
    void RecordPostTonemapPass_RenderThread(void* NativeCmdBuffer, uint64_t Dx12RtvPtr,
                                            void* NativeColorTexture, const FFerroUiPassSettings& Settings) const;

    ferroui::gaming::EngineView& View() noexcept { return View_; }

private:
    ERhiBackend Backend_ = ERhiBackend::Offscreen;
    ferroui::gaming::EngineView View_;
};

} // namespace ferroui::ue5
