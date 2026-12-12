#nullable enable
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public static partial class SkiaApplicationExtensions
    {
        public static AppBuilder UseSkia(this AppBuilder builder)
        {
            FerroBackendHost.ConfiguredRenderer = FerroRenderingBackend.Skia;
            return builder.UseRenderingSubsystem(() => FerroBackendHost.Initialize(renderer: FerroRenderingBackend.Skia), "FerroUI.Skia");
        }
    }
}
