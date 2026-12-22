#nullable enable
using Avalonia.Controls;
using Avalonia.Styling;

namespace Avalonia
{
    public partial class Application
    {
        public unsafe Application() => FerroCalls.Application((void*)NativeAddress);

        /// <summary>The styles of the application, which FerroUI has after those of its theme.</summary>
        public Styles Styles
        {
            get
            {
                if (_styles == null) FerroCalls.ApplicationStyles((_styles = new Styles()).FerroHandle);
                return _styles;
            }
        }

        public unsafe ThemeVariant ActualThemeVariant => ThemeVariant.Of(FerroImports.VariantOf((void*)NativeAddress)) ?? ThemeVariant.Of(FerroCalls.ApplicationVariant((void*)NativeAddress)) ?? ThemeVariant.Light;
        public Platform.IPlatformSettings PlatformSettings => Platform.DefaultPlatformSettings.Current;
    }

    internal static class FerroPlatform
    {
        /// <summary>Closes a window for the end of the application.</summary>
        public static void CloseCore(this Window window, WindowCloseReason reason, bool isProgrammatic, bool ignoreCancel) => window.Close(reason, ignoreCancel);

        /// <summary>FerroUI as the platform of an application, with its own drawing and text where the application names none.</summary>
        public static AppBuilder UseFerroWindowing(this AppBuilder builder, FerroWindowingBackend windowing, string name)
        {
            FerroBackendHost.ConfiguredWindowing = windowing;
            if (builder.RenderingSubsystemInitializer is null) builder.UseRenderingSubsystem(static () => { }, "FerroUI.AutoRenderer");
            if (builder.TextShapingSubsystemInitializer is null) builder.UseTextShapingSubsystem(static () => { }, "HarfBuzz");
            return builder.UseStandardRuntimePlatformSubsystem().UseWindowingSubsystem(() => Start(windowing), name);
        }

        private static void Start(FerroWindowingBackend windowing)
        {
            FerroBackendHost.Initialize(windowing);
            // What follows an await goes on in this thread.
            Threading.AvaloniaSynchronizationContext.InstallIfNeeded();
            FerroNative.PostFailed ??= static e => Threading.Dispatcher.UIThread.Post(() => System.Runtime.ExceptionServices.ExceptionDispatchInfo.Throw(e), Threading.DispatcherPriority.Send);
        }
    }
}

namespace Avalonia.Controls.ApplicationLifetimes
{
    public partial class SingleViewApplicationLifetime
    {
        public Control? MainView { get; set; }
    }
}

