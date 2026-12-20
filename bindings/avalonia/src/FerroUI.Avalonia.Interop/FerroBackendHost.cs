using System;
using System.Text;

namespace FerroUI.Avalonia.Interop;

public enum FerroWindowingBackend : int
{
    Auto = 0,
    Headless = 1,
    X11 = 2,
    Wayland = 3,
    Win32 = 4,
    MacOSNative = 5,
    Android = 6,
    IOS = 7,
    Browser = 8,
    LinuxFramebuffer = 9,
    HeadlessVnc = 10,
    WinUI = 11,
}

public enum FerroRenderingBackend : int
{
    Auto = 0,
    Skia = 1,
    VelloCpu = 2,
    VelloHybrid = 3,
    VelloGpu = 4,
    ProGPU = 5,
    ProGPURust = 6,
    Quartz = 7,
    Direct2D = 8,
    Vulkan = 9,
    Metal = 10,
    OpenGL = 11,
    HeadlessStub = 12,
}

public enum FerroThemeKind : int
{
    None = 0,
    Fluent = 1,
    Simple = 2,
    WinUI = 3,
    Material = 4,
    MacOS = 5,
}

[Flags]
public enum FerroCapabilities : ulong
{
    None = 0,
    SharedSignals = 1UL << 0,
    SharedRing = 1UL << 1,
    SharedFrames = 1UL << 2,
    Headless = 1UL << 3,
    Skia = 1UL << 4,
    Vello = 1UL << 5,
    ProGPU = 1UL << 6,
    ProGPURust = 1UL << 7,
    Quartz = 1UL << 8,
    Direct2D = 1UL << 9,
    X11 = 1UL << 10,
    Wayland = 1UL << 11,
    Win32 = 1UL << 12,
    MacOSNative = 1UL << 13,
    LinuxFramebuffer = 1UL << 14,
    ThemeFluent = 1UL << 16,
    ThemeSimple = 1UL << 17,
    ThemeWinUI = 1UL << 18,
    ThemeMaterial = 1UL << 19,
    ThemeMacOS = 1UL << 20,
    FontsInter = 1UL << 21,
    ColorPicker = 1UL << 22,
    PngCapture = 1UL << 23,
    RuntimeMarkup = 1UL << 24,
    SkiaCapi = 1UL << 25,
    SkiaCustomDraw = 1UL << 26,
}

/// <summary>
/// High-level .NET 11 host interface for selecting FerroUI windowing & rendering backends,
/// switching native themes, running the desktop event loop, inspecting layout bounds,
/// injecting headless input, and capturing zero-copy shared-memory framebuffers.
/// </summary>
public static unsafe class FerroBackendHost
{
    public static FerroWindowingBackend ConfiguredWindowing { get; set; } = FerroWindowingBackend.Auto;
    public static FerroRenderingBackend ConfiguredRenderer { get; set; } = FerroRenderingBackend.Auto;
    /// <summary>The theme of FerroUI: the one an application adds to its styles. One with a theme of its own has none.</summary>
    public static FerroThemeKind ConfiguredTheme { get; set; } = FerroThemeKind.None;

    public static FerroCapabilities Capabilities =>
        FerroNative.IsAvailable ? (FerroCapabilities)FerroNative.Api->Capabilities() : FerroCapabilities.None;

    public static FerroWindowingBackend ActiveWindowing =>
        FerroNative.IsAvailable ? (FerroWindowingBackend)FerroNative.Api->ActiveWindowing() : ConfiguredWindowing;

    public static FerroRenderingBackend ActiveRenderer =>
        FerroNative.IsAvailable ? (FerroRenderingBackend)FerroNative.Api->ActiveRenderer() : ConfiguredRenderer;

    public static FerroThemeKind ActiveTheme =>
        FerroNative.IsAvailable ? (FerroThemeKind)FerroNative.Api->ActiveTheme() : ConfiguredTheme;

    public static long RegisteredTypeCount =>
        FerroNative.IsAvailable ? FerroNative.Api->RegisteredTypeCount() : 0;

    private static int s_initialized;
    public static bool IsInitialized => System.Threading.Volatile.Read(ref s_initialized) != 0;

    public static void Initialize(
        FerroWindowingBackend? windowing = null,
        FerroRenderingBackend? renderer = null,
        FerroThemeKind? theme = null,
        ulong flags = 0)
    {
        if (windowing.HasValue) ConfiguredWindowing = windowing.Value;
        if (renderer.HasValue) ConfiguredRenderer = renderer.Value;
        if (theme.HasValue) ConfiguredTheme = theme.Value;
        if (!FerroNative.IsAvailable) return;
        if (System.Threading.Volatile.Read(ref s_initialized) != 0 && !FerroNative.IsUiThread)
            return;
        FerroCulture.Send();
        FerroNative.Check(FerroNative.Api->InitBackend(
            (int)ConfiguredWindowing,
            (int)ConfiguredRenderer,
            (int)ConfiguredTheme,
            flags));
        System.Threading.Volatile.Write(ref s_initialized, 1);
        FerroDispatcher.EnsureInstalled();
        FerroNative.Start();
    }

    public static void RunDesktopLoop(ulong windowHandle) => FerroNative.RunLoop(windowHandle);
    public static void StopDesktopLoop() => FerroNative.StopLoop();

    public static void SetTheme(FerroThemeKind theme)
    {
        ConfiguredTheme = theme;
        if (FerroNative.IsAvailable)
            FerroNative.Api->SetTheme((int)theme);
    }

    private static int SetThemeVariantCore(byte* ptr, int len, ulong scopeHandle)
        => FerroNative.Api->ThemeSetVariant(scopeHandle, ptr, len);

    public static void SetThemeVariant(bool dark, ulong scopeHandle = 0)
    {
        if (!FerroNative.IsAvailable) return;
        FerroNative.WithUtf8(dark ? "Dark" : "Light", scopeHandle, &SetThemeVariantCore);
    }

    public static void ShowWindow(ulong windowHandle)
    {
        if (windowHandle != 0 && FerroNative.IsAvailable)
        {
            FerroSharedRing.FlushIfPending();
            FerroNative.Check(FerroNative.Api->WindowShow(windowHandle));
        }
    }

    public static void LayoutWindow(ulong windowHandle, double width, double height)
    {
        if (windowHandle != 0 && FerroNative.IsAvailable)
        {
            FerroSharedRing.FlushIfPending();
            FerroNative.Check(FerroNative.Api->WindowLayout(windowHandle, width, height));
        }
    }

    public static (double X, double Y, double Width, double Height) GetElementBounds(ulong handle)
    {
        if (handle == 0 || !FerroNative.IsAvailable) return default;
        FerroSharedRing.FlushIfPending();
        double x = 0, y = 0, w = 0, h = 0;
        if (FerroNative.Api->ElementBounds(handle, &x, &y, &w, &h) == 0)
            return (x, y, w, h);
        return default;
    }

    public static (double Width, double Height) GetElementDesiredSize(ulong handle)
    {
        if (handle == 0 || !FerroNative.IsAvailable) return default;
        FerroSharedRing.FlushIfPending();
        double w = 0, h = 0;
        if (FerroNative.Api->ElementDesiredSize(handle, &w, &h) == 0)
            return (w, h);
        return default;
    }

    public static bool TryCaptureFramebuffer(ulong windowHandle, out FerroAvaloniaFramebufferNative framebuffer)
    {
        framebuffer = default;
        if (windowHandle == 0 || !FerroNative.IsAvailable) return false;
        FerroSharedRing.FlushIfPending();
        FerroHandleRegistry.DrainPendingReleases();
        fixed (FerroAvaloniaFramebufferNative* ptr = &framebuffer)
        {
            return FerroNative.Api->WindowRenderCapture(windowHandle, ptr) == 0;
        }
    }

    public static bool TryCaptureFramebufferFast(ulong windowHandle, out FerroAvaloniaFramebufferNative framebuffer)
    {
        framebuffer = default;
        if (windowHandle == 0 || !FerroNative.IsAvailable) return false;
        FerroSharedRing.FlushIfPending();
        FerroHandleRegistry.DrainPendingReleases();
        fixed (FerroAvaloniaFramebufferNative* ptr = &framebuffer)
        {
            return FerroNative.Api->WindowRenderFast(windowHandle, ptr) == 0;
        }
    }

    private static int SaveLastPngCore(byte* ptr, int len, int _) => FerroNative.Api->SaveLastPng(ptr, len);

    public static bool SaveLastPng(string filePath)
    {
        if (!FerroNative.IsAvailable || string.IsNullOrEmpty(filePath)) return false;
        return FerroNative.WithUtf8(filePath, 0, &SaveLastPngCore) == 0;
    }

    public static void HeadlessMouse(ulong windowHandle, int kind, double x, double y, int button = 1, uint modifiers = 0)
    {
        if (windowHandle != 0 && FerroNative.IsAvailable)
        {
            FerroSharedRing.FlushIfPending();
            FerroNative.Check(FerroNative.Api->HeadlessMouse(windowHandle, kind, x, y, button, modifiers));
        }
    }

    private static int HeadlessTextInputCore(byte* ptr, int len, ulong win) => FerroNative.Api->HeadlessTextInput(win, ptr, len);

    public static void HeadlessTextInput(ulong windowHandle, string text)
    {
        if (windowHandle == 0 || string.IsNullOrEmpty(text) || !FerroNative.IsAvailable) return;
        FerroSharedRing.FlushIfPending();
        FerroNative.Check(FerroNative.WithUtf8(text, windowHandle, &HeadlessTextInputCore));
    }

    public static void HeadlessTick(int count = 1)
    {
        if (FerroNative.IsAvailable)
        {
            FerroSharedRing.FlushIfPending();
            FerroNative.Check(FerroNative.Api->HeadlessTick(count));
        }
    }

    private static ulong LoadMarkupCore(byte* ptr, int len, int _) => FerroNative.Api->MarkupLoad(ptr, len);

    public static ulong LoadMarkup(string xaml)
    {
        if (!FerroNative.IsAvailable || string.IsNullOrEmpty(xaml)) return 0;
        return FerroNative.WithUtf8(xaml, 0, &LoadMarkupCore);
    }
}
