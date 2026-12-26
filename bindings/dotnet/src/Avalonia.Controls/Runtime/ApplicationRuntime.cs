using Avalonia.Controls;

namespace Avalonia
{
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
            return builder.UseRenderingSubsystem(() => { ElementReceivers.Start(); FerroBackendHost.Initialize(renderer: renderer); }, name);
        }

        internal static void Start(FerroWindowingBackend windowing)
        {
            ElementReceivers.Start(); FerroBackendHost.Initialize(windowing);
            // What follows an await goes on in this thread.
            Threading.AvaloniaSynchronizationContext.InstallIfNeeded();
            FerroNative.PostFailed ??= static e => Threading.Dispatcher.UIThread.Post(() => System.Runtime.ExceptionServices.ExceptionDispatchInfo.Throw(e), Threading.DispatcherPriority.Send);
        }
    }
}
