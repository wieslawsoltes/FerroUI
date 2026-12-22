namespace FerroUI.Avalonia.Interop;

/// <summary>The platform, the renderer and the theme of FerroUI: those an application asks for, and those it has.</summary>
public static class FerroBackendHost
{
    public static FerroWindowingBackend ConfiguredWindowing { get; set; }
    public static FerroRenderingBackend ConfiguredRenderer { get; set; }
    /// <summary>The theme FerroUI gives an application before the styles of that. One with a theme in its styles needs none.</summary>
    public static FerroThemeKind ConfiguredTheme { get; set; }
    public static FerroHeadless HeadlessFlags { get; set; }

    public static FerroCapabilities Capabilities => FerroNative.IsAvailable ? FerroNative.Capabilities() : FerroCapabilities.None;
    public static FerroWindowingBackend ActiveWindowing => FerroNative.IsAvailable ? FerroNative.ActiveWindowing() : ConfiguredWindowing;
    public static FerroRenderingBackend ActiveRenderer => FerroNative.IsAvailable ? FerroNative.ActiveRenderer() : ConfiguredRenderer;
    public static FerroThemeKind ActiveTheme => FerroNative.IsAvailable ? FerroNative.ActiveTheme() : ConfiguredTheme;
    public static long RegisteredTypeCount => FerroNative.IsAvailable ? FerroNative.RegisteredTypeCount() : 0;

    private static volatile bool s_isInitialized;

    /// <summary>Gives FerroUI its platform, with what is configured where nothing else is asked for.</summary>
    public static void Initialize(FerroWindowingBackend? windowing = null, FerroRenderingBackend? renderer = null, FerroThemeKind? theme = null)
    {
        (ConfiguredWindowing, ConfiguredRenderer, ConfiguredTheme) = (windowing ?? ConfiguredWindowing, renderer ?? ConfiguredRenderer, theme ?? ConfiguredTheme);
        if (!FerroNative.IsAvailable || s_isInitialized && !FerroNative.IsUiThread) return;
        if (ConfiguredWindowing != FerroWindowingBackend.Headless) FerroStart.Hold();
        FerroCulture.Send();
        FerroNative.InitBackend((int)ConfiguredWindowing, (int)ConfiguredRenderer, (int)ConfiguredTheme, (ulong)HeadlessFlags);
        s_isInitialized = true;
        FerroDispatcher.EnsureInstalled();
        FerroNative.Start();
    }

    public static void SetTheme(FerroThemeKind theme)
    {
        ConfiguredTheme = theme;
        if (FerroNative.IsAvailable) FerroNative.SetTheme((int)theme);
    }

    public static void SetThemeVariant(bool dark, ulong scopeHandle = 0) => FerroNative.SetThemeVariant(scopeHandle, dark ? "Dark" : "Light");

    public static (double X, double Y, double Width, double Height) GetElementBounds(ulong handle)
    {
        double x = 0, y = 0, width = 0, height = 0;
        FerroNative.ElementBounds(handle, new(ref x), new(ref y), new(ref width), new(ref height));
        return (x, y, width, height);
    }
}
