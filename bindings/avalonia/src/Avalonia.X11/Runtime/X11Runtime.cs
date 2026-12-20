#nullable enable
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public static partial class AvaloniaX11PlatformExtensions
    {
        public static AppBuilder UseX11(this AppBuilder builder) => builder.UseFerroWindowing(FerroWindowingBackend.X11, "FerroUI.X11");
    }
}
