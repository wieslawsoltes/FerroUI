// Unity URP / HDRP ScriptableRenderPass & Input Bridge descriptor (Issue #1731 E4.5).
// Schedules ProGPU inline command-list execution at `RenderPassEvent.AfterRenderingPostProcessing`
// so FerroUI renders crisp native-resolution 4K HUD text post-FSR4 / post-tonemap.

using System;
using System.Runtime.InteropServices;

namespace FerroUI.Unity
{
    public enum FerroRenderPassInjectionPoint
    {
        AfterRenderingPostProcessing = 0,
        BeforeUpscalingDiegetic = 1,
        FrameGenHudLessOverlay = 2,
    }

    public sealed class FerroUiRenderPassConfig
    {
        public FerroRenderPassInjectionPoint InjectionPoint { get; set; } = FerroRenderPassInjectionPoint.AfterRenderingPostProcessing;
        public bool PreserveSceneColor { get; set; } = true;
        public bool EmitReactiveMask { get; set; } = false;
    }

    public static class FerroUiInputBridge
    {
        [DllImport("ferroui_capi", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ferro_view_inject_pointer(ulong view, int kind, double x, double y, int button, double wheelX, double wheelY, int modifiers);

        [DllImport("ferroui_capi", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ferro_view_inject_ray3d(ulong view, double uvX, double uvY, int kind, int button, int modifiers);

        public static bool ForwardPointer(FerroUiCanvas canvas, int kind, double x, double y, int button = 0)
        {
            if (canvas == null || canvas.ViewHandle == 0) return false;
            return ferro_view_inject_pointer(canvas.ViewHandle, kind, x, y, button, 0.0, 0.0, 0) != 0;
        }

        public static bool ForwardDiegeticRaycastUv(FerroUiCanvas canvas, double uvX, double uvY, int kind, int button = 0)
        {
            if (canvas == null || canvas.ViewHandle == 0) return false;
            return ferro_view_inject_ray3d(canvas.ViewHandle, uvX, uvY, kind, button, 0) != 0;
        }
    }
}
