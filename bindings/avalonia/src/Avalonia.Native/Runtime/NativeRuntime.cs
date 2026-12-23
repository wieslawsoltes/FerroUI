#nullable enable
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public static partial class AvaloniaNativePlatformExtensions
    {
        public static AppBuilder UseAvaloniaNative(this AppBuilder builder)
        {
            FerroBackendHost.ConfiguredWindowing = FerroWindowingBackend.MacOSNative;
            return builder.UseWindowingSubsystem(() => FerroBackendHost.Initialize(FerroWindowingBackend.MacOSNative), "FerroUI.MacOSNative");
        }
    }
}
