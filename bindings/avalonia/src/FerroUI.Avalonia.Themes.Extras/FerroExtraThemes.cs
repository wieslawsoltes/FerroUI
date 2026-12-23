#nullable enable
using System;
using Avalonia.Styling;
using FerroUI.Avalonia.Interop;

namespace FerroUI.Avalonia.Themes;

/// <summary>FerroUI native WinUI 3 theme (`ferroui-themes-winui`).</summary>
public sealed class WinUITheme : Styles
{
    public WinUITheme(IServiceProvider? sp = null) => FerroBackendHost.SetTheme(FerroThemeKind.WinUI);
}

/// <summary>FerroUI native Material Design theme (`ferroui-themes-material`).</summary>
public sealed class MaterialTheme : Styles
{
    public MaterialTheme(IServiceProvider? sp = null) => FerroBackendHost.SetTheme(FerroThemeKind.Material);
}

/// <summary>FerroUI native macOS / Apple HIG theme (`ferroui-themes-macos`).</summary>
public sealed class MacOSTheme : Styles
{
    public MacOSTheme(IServiceProvider? sp = null) => FerroBackendHost.SetTheme(FerroThemeKind.MacOS);
}
