#nullable enable
using Avalonia.Controls;
using Avalonia.Styling;

namespace Avalonia
{
    public unsafe partial class Application
    {
        public Application()
        {
            FerroCalls.Application((void*)NativeAddress);
            Name = "Avalonia Application";
        }

        /// <summary>The styles of the application, which FerroUI has after those of its theme.</summary>
        public Styles Styles => _styles ??= FerroObjects.Take<Styles>(FerroImports.ApplicationStyles((void*)NativeAddress), static () => new Styles())!;

        public ThemeVariant ActualThemeVariant => ThemeVariant.Of(FerroImports.VariantOf((void*)NativeAddress)) ?? ThemeVariant.Of(FerroCalls.ApplicationVariant((void*)NativeAddress)) ?? ThemeVariant.Light;
        public Platform.IPlatformSettings PlatformSettings => Platform.DefaultPlatformSettings.Current;
    }

    /// <summary>What an application says of a renderer, which FerroUI takes before it starts one.</summary>
    internal interface IRendererOptions
    {
        void Give();
    }

    internal static class FerroPlatform
    {
        /// <summary>FerroUI as the platform of an application, with its own drawing and text where the application names none.</summary>
        public static AppBuilder UseFerroWindowing(this AppBuilder builder, FerroWindowingBackend windowing, string name)
        {
            FerroBackendHost.ConfiguredWindowing = windowing;
            if (builder.RenderingSubsystemInitializer is null) builder.UseRenderingSubsystem(static () => { }, "FerroUI.AutoRenderer");
            if (builder.TextShapingSubsystemInitializer is null) builder.UseTextShapingSubsystem(static () => { }, "HarfBuzz");
            return builder.UseStandardRuntimePlatformSubsystem().UseWindowingSubsystem(() => Start(windowing), name);
        }

        /// <summary>A renderer of FerroUI for an application, whatever it runs on.</summary>
        public static AppBuilder UseFerroRendering(this AppBuilder builder, FerroRenderingBackend renderer, string name)
        {
            FerroBackendHost.ConfiguredRenderer = renderer;
            return builder.UseRenderingSubsystem(() => FerroBackendHost.Initialize(renderer: renderer), name);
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

