#nullable enable
using System;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Themes.Simple
{
    public partial class SimpleTheme
    {
        public SimpleTheme(IServiceProvider? sp = null)
        {
            FerroBackendHost.SetTheme(FerroThemeKind.Simple);
        }
    }
}
