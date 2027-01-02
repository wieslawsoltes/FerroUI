// FerroUI C# NativeAOT / IL2CPP Windowless Split-Thread Game Engine Host Helper (Issue #1731 E4.1-E4.3).
// Provides zero-allocation P/Invoke bindings over `ferroui_capi` for Unity, Godot C#, and custom .NET engines.

using System;
using System.Runtime.InteropServices;
using System.Text;

namespace FerroUI.Gaming
{
    [StructLayout(LayoutKind.Sequential)]
    public struct FerroEngineHdrConfig
    {
        [MarshalAs(UnmanagedType.I1)] public bool Enabled;
        public double PaperWhiteNits;
        public double MaxLuminanceNits;
        [MarshalAs(UnmanagedType.I1)] public bool PreTonemapEmissive;
        public uint Format; // 0 = RGBA8, 1 = RGBA16Float scRGB, 2 = RGB10A2 HDR10 PQ
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct FerroEngineUpscaleConfig
    {
        public uint Mode; // 0 = PostUpscaleNative, 1 = FrameGenHudLess, 2 = PreUpscaleDiegetic
        [MarshalAs(UnmanagedType.I1)] public bool EmitReactiveMask;
        public double ReactiveScale;
        [MarshalAs(UnmanagedType.I1)] public bool HudLessOverlay;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct FerroEngineColorVisionConfig
    {
        public uint Mode; // 0 = None, 1 = Protanopia, 2 = Deuteranopia, 3 = Tritanopia
        public double Strength;
        [MarshalAs(UnmanagedType.I1)] public bool SimulateOnly;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct FerroEngineFrameToken
    {
        public ulong FrameIndex;
        [MarshalAs(UnmanagedType.I1)] public bool Dirty;
        public double DirtyX;
        public double DirtyY;
        public double DirtyWidth;
        public double DirtyHeight;
        public uint WidthPx;
        public uint HeightPx;
        public double DpiScale;
        public ulong SceneRevision;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct FerroGamepadInputPacket
    {
        public uint PlayerIndex;
        public ulong DeviceId;
        public ulong ButtonsMask;
        public double LeftStickX;
        public double LeftStickY;
        public double RightStickX;
        public double RightStickY;
        public double LeftTrigger;
        public double RightTrigger;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct FerroDx12RenderParams
    {
        public IntPtr CommandList;
        public ulong RenderTargetView;
        public IntPtr RenderTargetResource;
        public ulong ReactiveMaskRtv;
        public ulong DepthStencilView;
        [MarshalAs(UnmanagedType.I1)] public bool ClearBeforeDraw;
        public FerroEngineHdrConfig Hdr;
        public FerroEngineUpscaleConfig Upscale;
        public FerroEngineColorVisionConfig ColorVision;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct FerroVulkanRenderParams
    {
        public IntPtr CommandBuffer;
        public IntPtr ImageView;
        public IntPtr Image;
        public IntPtr ReactiveMaskView;
        [MarshalAs(UnmanagedType.I1)] public bool ClearBeforeDraw;
        public FerroEngineHdrConfig Hdr;
        public FerroEngineUpscaleConfig Upscale;
        public FerroEngineColorVisionConfig ColorVision;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct FerroMetalRenderParams
    {
        public IntPtr CommandBuffer;
        public IntPtr DrawableTexture;
        public IntPtr ReactiveMaskTexture;
        [MarshalAs(UnmanagedType.I1)] public bool ClearBeforeDraw;
        public FerroEngineHdrConfig Hdr;
        public FerroEngineUpscaleConfig Upscale;
        public FerroEngineColorVisionConfig ColorVision;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct FerroWgpuRenderParams
    {
        public IntPtr Device;
        public IntPtr Queue;
        public IntPtr TargetView;
        public IntPtr ReactiveMaskView;
        [MarshalAs(UnmanagedType.I1)] public bool ClearBeforeDraw;
        public FerroEngineHdrConfig Hdr;
        public FerroEngineUpscaleConfig Upscale;
        public FerroEngineColorVisionConfig ColorVision;
    }

    public static class FerroEngineNative
    {
        private const string LibName = "ferroui_capi";

        public const int InputIgnored = 0;
        public const int InputConsumedPointer = 1;
        public const int InputConsumedKey = 2;
        public const int InputConsumedText = 4;
        public const int InputConsumedGamepad = 8;
        public const int InputConsumedModal = 16;

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong ferro_view_create_external_dx12(IntPtr device, IntPtr commandQueue, int widthPx, int heightPx, double dpiScale);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong ferro_view_create_external_vulkan(IntPtr device, IntPtr queue, int widthPx, int heightPx, double dpiScale);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong ferro_view_create_external_metal(IntPtr device, IntPtr commandQueue, int widthPx, int heightPx, double dpiScale);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong ferro_view_create_external_wgpu(IntPtr device, IntPtr queue, int widthPx, int heightPx, double dpiScale);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong ferro_view_create_offscreen_rgba(int widthPx, int heightPx, double dpiScale);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_destroy_external(ulong view);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_set_root_external(ulong view, ulong root);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_set_modal_capture(ulong view, [MarshalAs(UnmanagedType.I1)] bool modalActive);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_resize(ulong view, int widthPx, int heightPx, double dpiScale);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_set_hdr_options(ulong view, in FerroEngineHdrConfig config);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_set_upscale_options(ulong view, in FerroEngineUpscaleConfig config);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_set_color_vision(ulong view, in FerroEngineColorVisionConfig config);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_update(ulong view, double dtSeconds, out FerroEngineFrameToken outToken);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_render_dx12(ulong view, in FerroDx12RenderParams @params);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_render_vulkan(ulong view, in FerroVulkanRenderParams @params);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_render_metal(ulong view, in FerroMetalRenderParams @params);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_render_wgpu(ulong view, in FerroWgpuRenderParams @params);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_render_offscreen_rgba(ulong view, IntPtr outRgba, long capacityBytes, out long outWritten);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_inject_pointer(ulong view, int kind, double x, double y, int button, double wheelX, double wheelY, int modifiers);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_inject_key(ulong view, [MarshalAs(UnmanagedType.I1)] bool isDown, int keyCode, int scanCode, int modifiers);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_inject_text(ulong view, byte[] textUtf8, long len);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_inject_gamepad_state(ulong view, in FerroGamepadInputPacket packet);

        [DllImport(LibName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int ferro_view_inject_ray3d(ulong view, double uvX, double uvY, int kind, int button, int modifiers);
    }

    public sealed class FerroUiEngineView : IDisposable
    {
        public ulong Handle { get; private set; }

        private FerroUiEngineView(ulong handle)
        {
            if (handle == 0)
            {
                throw new InvalidOperationException("Failed to create FerroUI external engine view.");
            }
            Handle = handle;
        }

        public static FerroUiEngineView CreateDx12(IntPtr device, IntPtr commandQueue, int widthPx, int heightPx, double dpiScale = 1.0) =>
            new(FerroEngineNative.ferro_view_create_external_dx12(device, commandQueue, widthPx, heightPx, dpiScale));

        public static FerroUiEngineView CreateVulkan(IntPtr device, IntPtr queue, int widthPx, int heightPx, double dpiScale = 1.0) =>
            new(FerroEngineNative.ferro_view_create_external_vulkan(device, queue, widthPx, heightPx, dpiScale));

        public static FerroUiEngineView CreateMetal(IntPtr device, IntPtr commandQueue, int widthPx, int heightPx, double dpiScale = 1.0) =>
            new(FerroEngineNative.ferro_view_create_external_metal(device, commandQueue, widthPx, heightPx, dpiScale));

        public static FerroUiEngineView CreateWgpu(IntPtr device, IntPtr queue, int widthPx, int heightPx, double dpiScale = 1.0) =>
            new(FerroEngineNative.ferro_view_create_external_wgpu(device, queue, widthPx, heightPx, dpiScale));

        public static FerroUiEngineView CreateOffscreen(int widthPx, int heightPx, double dpiScale = 1.0) =>
            new(FerroEngineNative.ferro_view_create_offscreen_rgba(widthPx, heightPx, dpiScale));

        public void SetRoot(ulong rootHandle) => EnsureOk(FerroEngineNative.ferro_view_set_root_external(Handle, rootHandle));
        public void SetModalCapture(bool active) => EnsureOk(FerroEngineNative.ferro_view_set_modal_capture(Handle, active));
        public void Resize(int widthPx, int heightPx, double dpiScale = 1.0) => EnsureOk(FerroEngineNative.ferro_view_resize(Handle, widthPx, heightPx, dpiScale));
        public void SetHdr(in FerroEngineHdrConfig hdr) => EnsureOk(FerroEngineNative.ferro_view_set_hdr_options(Handle, in hdr));
        public void SetUpscale(in FerroEngineUpscaleConfig upscale) => EnsureOk(FerroEngineNative.ferro_view_set_upscale_options(Handle, in upscale));
        public void SetColorVision(in FerroEngineColorVisionConfig cv) => EnsureOk(FerroEngineNative.ferro_view_set_color_vision(Handle, in cv));

        public FerroEngineFrameToken Update(double dtSeconds)
        {
            EnsureOk(FerroEngineNative.ferro_view_update(Handle, dtSeconds, out var token));
            return token;
        }

        public void RenderDx12(in FerroDx12RenderParams @params) => EnsureOk(FerroEngineNative.ferro_view_render_dx12(Handle, in @params));
        public void RenderVulkan(in FerroVulkanRenderParams @params) => EnsureOk(FerroEngineNative.ferro_view_render_vulkan(Handle, in @params));
        public void RenderMetal(in FerroMetalRenderParams @params) => EnsureOk(FerroEngineNative.ferro_view_render_metal(Handle, in @params));
        public void RenderWgpu(in FerroWgpuRenderParams @params) => EnsureOk(FerroEngineNative.ferro_view_render_wgpu(Handle, in @params));

        public long RenderOffscreen(byte[] rgbaBuffer)
        {
            if (rgbaBuffer == null) throw new ArgumentNullException(nameof(rgbaBuffer));
            var pinned = GCHandle.Alloc(rgbaBuffer, GCHandleType.Pinned);
            try
            {
                EnsureOk(FerroEngineNative.ferro_view_render_offscreen_rgba(Handle, pinned.AddrOfPinnedObject(), rgbaBuffer.Length, out var written));
                return written;
            }
            finally
            {
                pinned.Free();
            }
        }

        public int InjectPointer(int kind, double x, double y, int button = 0, double wheelX = 0, double wheelY = 0, int modifiers = 0) =>
            FerroEngineNative.ferro_view_inject_pointer(Handle, kind, x, y, button, wheelX, wheelY, modifiers);

        public int InjectKey(bool isDown, int keyCode, int scanCode, int modifiers = 0) =>
            FerroEngineNative.ferro_view_inject_key(Handle, isDown, keyCode, scanCode, modifiers);

        public int InjectText(string utf8Text)
        {
            if (string.IsNullOrEmpty(utf8Text)) return FerroEngineNative.InputIgnored;
            var bytes = Encoding.UTF8.GetBytes(utf8Text);
            return FerroEngineNative.ferro_view_inject_text(Handle, bytes, bytes.Length);
        }

        public int InjectGamepad(in FerroGamepadInputPacket packet) =>
            FerroEngineNative.ferro_view_inject_gamepad_state(Handle, in packet);

        public int InjectRay3D(double uvX, double uvY, int kind, int button = 0, int modifiers = 0) =>
            FerroEngineNative.ferro_view_inject_ray3d(Handle, uvX, uvY, kind, button, modifiers);

        private static void EnsureOk(int status)
        {
            if (status != 0)
            {
                throw new InvalidOperationException($"FerroUI engine host call failed with FerroStatus={status}");
            }
        }

        public void Dispose()
        {
            if (Handle != 0)
            {
                _ = FerroEngineNative.ferro_view_destroy_external(Handle);
                Handle = 0;
            }
        }
    }
}
