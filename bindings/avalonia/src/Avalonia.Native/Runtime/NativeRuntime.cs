#nullable enable
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public static partial class AvaloniaNativePlatformExtensions
    {
        public static AppBuilder UseAvaloniaNative(this AppBuilder builder) => builder.UseFerroWindowing(FerroWindowingBackend.MacOSNative, "FerroUI.MacOSNative");
    }
}
