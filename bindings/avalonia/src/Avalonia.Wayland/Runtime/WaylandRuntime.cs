#nullable enable
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public static partial class AvaloniaWaylandPlatformExtensions
    {
        public static AppBuilder UseWayland(this AppBuilder builder) => builder.UseFerroWindowing(FerroWindowingBackend.Wayland, "FerroUI.Wayland");
        public static AppBuilder UseWaylandWithFallback(this AppBuilder builder) => builder.UseFerroWindowing(FerroWindowingBackend.Wayland, "FerroUI.Wayland");
    }
}
