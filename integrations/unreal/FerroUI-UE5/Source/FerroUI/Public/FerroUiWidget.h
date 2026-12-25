#pragma once

// Blueprint-callable / MVVM host facade for embedding FerroUI widgets inside Unreal Engine 5
// (`UFerroUiWidget` + Slate/UMG pointer & gamepad handoff, Issue #1731 E4.5).

#include "FerroUiSceneViewExtension.h"
#include <string>

namespace ferroui::ue5 {

class UFerroUiWidgetHost {
public:
    explicit UFerroUiWidgetHost(FFerroUiSceneViewExtension& Extension) : Extension_(Extension) {}

    bool DispatchPointer(int32_t Kind, double X, double Y, int32_t Button = 0) const {
        return Extension_.View().inject_pointer(Kind, X, Y, Button) != FERRO_INPUT_IGNORED;
    }

    bool DispatchGamepad(const FerroGamepadInputPacket& Packet) const {
        return Extension_.View().inject_gamepad(Packet) != FERRO_INPUT_IGNORED;
    }

    bool DispatchDiegeticHitUv(double U, double V, int32_t Kind, int32_t Button = 0) const {
        return Extension_.View().inject_ray3d(U, V, Kind, Button) != FERRO_INPUT_IGNORED;
    }

    void SetModalCapture(bool bModalActive) {
        Extension_.View().set_modal_capture(bModalActive);
    }

private:
    FFerroUiSceneViewExtension& Extension_;
};

} // namespace ferroui::ue5
