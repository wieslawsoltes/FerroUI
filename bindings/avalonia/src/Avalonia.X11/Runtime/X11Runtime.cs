#nullable enable
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public static partial class AvaloniaX11PlatformExtensions
    {
        public static AppBuilder UseX11(this AppBuilder builder)
        {
            FerroBackendHost.ConfiguredWindowing = FerroWindowingBackend.X11;
            return builder.UseWindowingSubsystem(() => FerroBackendHost.Initialize(FerroWindowingBackend.X11), "FerroUI.X11");
        }
    }
}
