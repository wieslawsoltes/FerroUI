#nullable enable
using Avalonia.Controls;

namespace Avalonia
{
    /// <summary>What an application says of a renderer, which FerroUI takes before it starts one.</summary>
    internal interface IRendererOptions
    {
        void Give();
    }

    internal static class FerroPlatform
    {
        /// <summary>FerroUI as the platform of an application, with its own drawing and text where the application names none.</summary>
        public static AppBuilder UseFerroWindowing(this AppBuilder builder, FerroWindowingBackend windowing, string name, FerroOwned? headless = null, FerroRenderingBackend? renderer = null)
        {
            (FerroBackendHost.ConfiguredWindowing, FerroBackendHost.HeadlessOptions, FerroBackendHost.ConfiguredRenderer) = (windowing, headless ?? FerroBackendHost.HeadlessOptions, renderer ?? FerroBackendHost.ConfiguredRenderer);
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
