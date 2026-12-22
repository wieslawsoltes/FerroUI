namespace FerroUI.Avalonia.Interop;

/// <summary>The platform, the renderer and the theme of FerroUI: those an application asks for, and those it has.</summary>
public static partial class FerroBackendHost
{
    public static FerroWindowingBackend ConfiguredWindowing { get; set; }
    public static FerroRenderingBackend ConfiguredRenderer { get; set; }
    /// <summary>The theme FerroUI gives an application before the styles of that. One with a theme in its styles needs none.</summary>
    public static FerroThemeKind ConfiguredTheme { get; set; }
    /// <summary>The options of the platform without a screen, which FerroUI reads where the application changes them.</summary>
    public static FerroOwned? HeadlessOptions { get; set; }

    private static volatile bool s_isInitialized;

    /// <summary>Gives FerroUI its platform, with what is configured where nothing else is asked for.</summary>
    public static void Initialize(FerroWindowingBackend? windowing = null, FerroRenderingBackend? renderer = null, FerroThemeKind? theme = null)
    {
        (ConfiguredWindowing, ConfiguredRenderer, ConfiguredTheme) = (windowing ?? ConfiguredWindowing, renderer ?? ConfiguredRenderer, theme ?? ConfiguredTheme);
        if (!FerroNative.IsAvailable || s_isInitialized && !FerroNative.IsUiThread) return;
        if (FerroImports.StartAhead((int)ConfiguredWindowing, (int)ConfiguredRenderer)) FerroStart.Hold();
        FerroCulture.Send();
        FerroNative.InitBackend((int)ConfiguredWindowing, (int)ConfiguredRenderer, (int)ConfiguredTheme, HeadlessOptions?.Handle ?? 0);
        s_isInitialized = true;
        FerroNative.EnsureUiInitialized();
        FerroNative.Start();
    }

    public static void SetTheme(FerroThemeKind theme)
    {
        ConfiguredTheme = theme;
        if (FerroNative.IsAvailable) FerroNative.SetTheme((int)theme);
    }

    public static void SetThemeVariant(bool dark, ulong scopeHandle = 0) => FerroNative.SetThemeVariant(scopeHandle, dark ? "Dark" : "Light");
}
