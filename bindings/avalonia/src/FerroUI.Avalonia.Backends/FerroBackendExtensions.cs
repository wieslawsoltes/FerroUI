#nullable enable
using System;
using Avalonia;
using FerroUI.Avalonia.Interop;

namespace FerroUI.Avalonia.Backends;

/// <summary>What <see cref="FerroBackendAppBuilderExtensions.UseFerroUI"/> gives FerroUI to start with.</summary>
public sealed class FerroUIOptions
{
    public FerroWindowingBackend Windowing { get; set => field = FerroWindowings.Of(value); } = FerroWindowings.Auto;
    public FerroRenderingBackend Renderer { get; set => field = FerroRenderers.Of(value); }
    public FerroThemeKind Theme { get; set => field = FerroThemes.Of(value); } = FerroThemes.Fluent;
    public uint CommandRingCapacityBytes { get; set; } = 256 * 1024;
    public long SignalTableCapacity { get; set; } = 4096;
}

/// <summary>The platforms and the renderers of FerroUI for the builder of an application.</summary>
public static partial class FerroBackendAppBuilderExtensions
{
    public static AppBuilder UseFerroUI(this AppBuilder builder, Action<FerroUIOptions>? configure = null)
    {
        var options = new FerroUIOptions();
        configure?.Invoke(options);
        return SetRenderer(SetWindowing(builder, options.Windowing), options.Renderer).AfterPlatformServicesSetup(_ =>
        {
            if (!FerroNative.IsAvailable) return;
            FerroSharedSignals.GetOrInit(options.SignalTableCapacity);
            FerroSharedRing.GetOrInit(options.CommandRingCapacityBytes);
        }).AfterSetup(_ =>
        {
            // The application has made its styles by now: a theme that is there is the one it wants.
            if (FerroBackendHost.ActiveTheme == FerroThemeKind.None) FerroBackendHost.SetTheme(options.Theme);
        });
    }

    public static FerroCapabilities QueryCapabilities() => FerroBackendHost.Capabilities;
    public static FerroWindowingBackend ActiveWindowing => FerroBackendHost.ActiveWindowing;
    public static FerroRenderingBackend ActiveRenderer => FerroBackendHost.ActiveRenderer;
    public static FerroThemeKind ActiveTheme => FerroBackendHost.ActiveTheme;

    private static AppBuilder SetRenderer(AppBuilder builder, FerroRenderingBackend renderer)
    {
        FerroBackendHost.ConfiguredRenderer = renderer;
        return builder.UseRenderingSubsystem(() => FerroBackendHost.Initialize(renderer: renderer), $"FerroUI.{renderer}");
    }

    private static AppBuilder SetWindowing(AppBuilder builder, FerroWindowingBackend windowing) => builder.UseFerroWindowing(windowing, $"FerroUI.{windowing}");
}
