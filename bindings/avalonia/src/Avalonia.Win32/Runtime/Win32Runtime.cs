#nullable enable
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public static partial class Win32ApplicationExtensions
    {
        public static AppBuilder UseWin32(this AppBuilder builder)
        {
            FerroBackendHost.ConfiguredWindowing = FerroWindowingBackend.Win32;
            return builder.UseWindowingSubsystem(() => FerroBackendHost.Initialize(FerroWindowingBackend.Win32), "FerroUI.Win32");
        }
    }
}
