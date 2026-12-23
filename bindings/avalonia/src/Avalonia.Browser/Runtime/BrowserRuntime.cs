#nullable enable
using FerroUI.Avalonia.Interop;

namespace Avalonia.Browser
{
    public static partial class BrowserAppBuilder
    {
        public static AppBuilder UseBrowser(this AppBuilder builder)
        {
            FerroBackendHost.ConfiguredWindowing = FerroWindowingBackend.Browser;
            return builder.UseWindowingSubsystem(() => FerroBackendHost.Initialize(FerroWindowingBackend.Browser), "FerroUI.Browser");
        }
    }
}
