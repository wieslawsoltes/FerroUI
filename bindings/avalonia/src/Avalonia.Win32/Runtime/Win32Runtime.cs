#nullable enable
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public static partial class Win32ApplicationExtensions
    {
        public static AppBuilder UseWin32(this AppBuilder builder) => builder.UseFerroWindowing(FerroWindowingBackend.Win32, "FerroUI.Win32");
    }
}
