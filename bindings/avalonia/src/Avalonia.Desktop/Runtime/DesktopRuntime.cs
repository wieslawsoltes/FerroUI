#nullable enable
using System;
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public static partial class AppBuilderDesktopExtensions
    {
        public static AppBuilder UsePlatformDetect(this AppBuilder builder)
        {
            var win = OperatingSystem.IsWindows() ? FerroWindowingBackend.Win32
                : OperatingSystem.IsMacOS() ? FerroWindowingBackend.MacOSNative
                : FerroWindowingBackend.Auto;
            return builder.UseFerroWindowing(win, "FerroUI.PlatformDetect");
        }
    }
}
