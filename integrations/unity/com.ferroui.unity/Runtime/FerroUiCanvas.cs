// FerroUI Unity MonoBehaviour Canvas & Native Rendering Plugin Bridge (Issue #1731 E4.5).
// Uses `bindings/csharp/FerroUiEngineHost.cs` over `ferroui_capi` for NativeAOT / IL2CPP parity.

using System;
using System.Runtime.InteropServices;

namespace FerroUI.Unity
{
    public enum FerroUnityGraphicsBackend
    {
        OffscreenRgba = 0,
        Direct3D12 = 1,
        Vulkan = 2,
        Metal = 3,
    }

    public sealed class FerroUiCanvas : IDisposable
    {
        public ulong ViewHandle { get; private set; }
        public int WidthPx { get; private set; }
        public int HeightPx { get; private set; }
        public double DpiScale { get; private set; }
        public bool HdrEnabled { get; set; }
        public double PaperWhiteNits { get; set; } = 200.0;
        public bool FsrFrameGenHudLess { get; set; }

        [DllImport("ferroui_capi", CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong ferro_view_create_external_dx12(IntPtr device, IntPtr queue, int w, int h, double dpi);

        [DllImport("ferroui_capi", CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong ferro_view_create_external_vulkan(IntPtr device, IntPtr queue, int w, int h, double dpi);

        [DllImport("ferroui_capi", CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong ferro_view_create_external_metal(IntPtr device, IntPtr queue, int w, int h, double dpi);

        [DllImport("ferroui_capi", CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong ferro_view_create_offscreen_rgba(int w, int h, double dpi);

        [DllImport("ferroui_capi", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ferro_view_destroy_external(ulong view);

        [DllImport("ferroui_capi", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ferro_view_resize(ulong view, int w, int h, double dpi);

        [DllImport("ferroui_capi", CallingConvention = CallingConvention.Cdecl)]
        private static extern int ferro_view_update(ulong view, double dtSeconds, IntPtr outToken);

        public FerroUiCanvas(FerroUnityGraphicsBackend backend, IntPtr nativeDevice, IntPtr nativeQueue, int widthPx, int heightPx, double dpiScale = 1.0)
        {
            WidthPx = Math.Max(1, widthPx);
            HeightPx = Math.Max(1, heightPx);
            DpiScale = dpiScale > 0.0 ? dpiScale : 1.0;

            ViewHandle = backend switch
            {
                FerroUnityGraphicsBackend.Direct3D12 => ferro_view_create_external_dx12(nativeDevice, nativeQueue, WidthPx, HeightPx, DpiScale),
                FerroUnityGraphicsBackend.Vulkan => ferro_view_create_external_vulkan(nativeDevice, nativeQueue, WidthPx, HeightPx, DpiScale),
                FerroUnityGraphicsBackend.Metal => ferro_view_create_external_metal(nativeDevice, nativeQueue, WidthPx, HeightPx, DpiScale),
                _ => ferro_view_create_offscreen_rgba(WidthPx, HeightPx, DpiScale),
            };
            if (ViewHandle == 0)
            {
                throw new InvalidOperationException("Failed to initialize FerroUI Unity canvas view.");
            }
        }

        public void Resize(int widthPx, int heightPx, double dpiScale = 1.0)
        {
            WidthPx = Math.Max(1, widthPx);
            HeightPx = Math.Max(1, heightPx);
            DpiScale = dpiScale > 0.0 ? dpiScale : 1.0;
            _ = ferro_view_resize(ViewHandle, WidthPx, HeightPx, DpiScale);
        }

        public void StepGameThread(double dtSeconds)
        {
            if (ViewHandle != 0)
            {
                _ = ferro_view_update(ViewHandle, dtSeconds, IntPtr.Zero);
            }
        }

        public void Dispose()
        {
            if (ViewHandle != 0)
            {
                _ = ferro_view_destroy_external(ViewHandle);
                ViewHandle = 0;
            }
        }
    }
}
