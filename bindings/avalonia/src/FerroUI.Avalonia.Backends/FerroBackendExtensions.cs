#nullable enable
using System;
using Avalonia;
using FerroUI.Avalonia.Interop;

namespace FerroUI.Avalonia.Backends;

/// <summary>
/// Options for configuring FerroUI's native windowing, rendering, shared-memory ring,
/// signal table, and theme backends from an Avalonia `AppBuilder`.
/// </summary>
public sealed class FerroUIOptions
{
    public FerroWindowingBackend Windowing { get; set; } = FerroWindowingBackend.Auto;
    public FerroRenderingBackend Renderer { get; set; } = FerroRenderingBackend.Auto;
    public FerroThemeKind Theme { get; set; } = FerroThemeKind.Fluent;
    public uint CommandRingCapacityBytes { get; set; } = 256 * 1024;
    public long SignalTableCapacity { get; set; } = 4096;
}

/// <summary>
/// Fluent `AppBuilder` extensions exposing ALL FerroUI windowing and rendering backends:
/// Windowing: Auto, Headless, X11, Wayland, Win32, macOS Native, Android, iOS, Browser, LinuxFramebuffer, HeadlessVnc, WinUI.
/// Rendering: Auto, Skia, VelloCpu, VelloHybrid, VelloGpu, ProGPU, ProGPURust, Quartz, Direct2D, Vulkan, Metal, OpenGL, HeadlessStub.
/// </summary>
public static class FerroBackendAppBuilderExtensions
{
    public static AppBuilder UseFerroUI(this AppBuilder builder, Action<FerroUIOptions>? configure = null)
    {
        var opts = new FerroUIOptions();
        configure?.Invoke(opts);
        FerroBackendHost.ConfiguredWindowing = opts.Windowing;
        FerroBackendHost.ConfiguredRenderer = opts.Renderer;
        FerroBackendHost.ConfiguredTheme = opts.Theme;

        return builder
            .UseWindowingSubsystem(() =>
            {
                FerroBackendHost.Initialize(opts.Windowing, opts.Renderer, opts.Theme);
                if (FerroNative.IsAvailable)
                {
                    FerroSharedSignals.GetOrInit(opts.SignalTableCapacity);
                    FerroSharedRing.GetOrInit(opts.CommandRingCapacityBytes);
                }
            }, $"FerroUI.{opts.Windowing}")
            .UseRenderingSubsystem(() => { }, $"FerroUI.{opts.Renderer}")
            .UseStandardRuntimePlatformSubsystem();
    }

    public static AppBuilder UseFerroVelloCpu(this AppBuilder builder) => SetRenderer(builder, FerroRenderingBackend.VelloCpu);
    public static AppBuilder UseFerroVelloHybrid(this AppBuilder builder) => SetRenderer(builder, FerroRenderingBackend.VelloHybrid);
    public static AppBuilder UseFerroVelloGpu(this AppBuilder builder) => SetRenderer(builder, FerroRenderingBackend.VelloGpu);
    public static AppBuilder UseFerroSkia(this AppBuilder builder) => SetRenderer(builder, FerroRenderingBackend.Skia);
    public static AppBuilder UseFerroProGPU(this AppBuilder builder) => SetRenderer(builder, FerroRenderingBackend.ProGPU);
    public static AppBuilder UseFerroProGPURust(this AppBuilder builder) => SetRenderer(builder, FerroRenderingBackend.ProGPURust);
    public static AppBuilder UseFerroQuartz(this AppBuilder builder) => SetRenderer(builder, FerroRenderingBackend.Quartz);
    public static AppBuilder UseFerroDirect2D(this AppBuilder builder) => SetRenderer(builder, FerroRenderingBackend.Direct2D);
    public static AppBuilder UseFerroVulkan(this AppBuilder builder) => SetRenderer(builder, FerroRenderingBackend.Vulkan);
    public static AppBuilder UseFerroMetal(this AppBuilder builder) => SetRenderer(builder, FerroRenderingBackend.Metal);
    public static AppBuilder UseFerroOpenGL(this AppBuilder builder) => SetRenderer(builder, FerroRenderingBackend.OpenGL);
    public static AppBuilder UseFerroHeadlessStub(this AppBuilder builder) => SetRenderer(builder, FerroRenderingBackend.HeadlessStub);

    public static AppBuilder UseFerroHeadless(this AppBuilder builder) => SetWindowing(builder, FerroWindowingBackend.Headless);
    public static AppBuilder UseFerroX11(this AppBuilder builder) => SetWindowing(builder, FerroWindowingBackend.X11);
    public static AppBuilder UseFerroWayland(this AppBuilder builder) => SetWindowing(builder, FerroWindowingBackend.Wayland);
    public static AppBuilder UseFerroWin32(this AppBuilder builder) => SetWindowing(builder, FerroWindowingBackend.Win32);
    public static AppBuilder UseFerroMacOSNative(this AppBuilder builder) => SetWindowing(builder, FerroWindowingBackend.MacOSNative);
    public static AppBuilder UseFerroAndroid(this AppBuilder builder) => SetWindowing(builder, FerroWindowingBackend.Android);
    public static AppBuilder UseFerroIOS(this AppBuilder builder) => SetWindowing(builder, FerroWindowingBackend.IOS);
    public static AppBuilder UseFerroBrowser(this AppBuilder builder) => SetWindowing(builder, FerroWindowingBackend.Browser);
    public static AppBuilder UseFerroLinuxFramebuffer(this AppBuilder builder) => SetWindowing(builder, FerroWindowingBackend.LinuxFramebuffer);
    public static AppBuilder UseFerroHeadlessVnc(this AppBuilder builder) => SetWindowing(builder, FerroWindowingBackend.HeadlessVnc);
    public static AppBuilder UseFerroWinUI(this AppBuilder builder) => SetWindowing(builder, FerroWindowingBackend.WinUI);

    public static FerroCapabilities QueryCapabilities() => FerroBackendHost.Capabilities;
    public static FerroWindowingBackend ActiveWindowing => FerroBackendHost.ActiveWindowing;
    public static FerroRenderingBackend ActiveRenderer => FerroBackendHost.ActiveRenderer;
    public static FerroThemeKind ActiveTheme => FerroBackendHost.ActiveTheme;

    private static AppBuilder SetRenderer(AppBuilder builder, FerroRenderingBackend renderer)
    {
        FerroBackendHost.ConfiguredRenderer = renderer;
        return builder.UseRenderingSubsystem(() => FerroBackendHost.Initialize(renderer: renderer), $"FerroUI.{renderer}");
    }

    private static AppBuilder SetWindowing(AppBuilder builder, FerroWindowingBackend windowing)
    {
        FerroBackendHost.ConfiguredWindowing = windowing;
        return builder.UseWindowingSubsystem(() => FerroBackendHost.Initialize(windowing: windowing), $"FerroUI.{windowing}");
    }
}
