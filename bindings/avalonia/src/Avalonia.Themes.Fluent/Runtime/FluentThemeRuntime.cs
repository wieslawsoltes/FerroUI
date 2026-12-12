#nullable enable
using System;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Themes.Fluent
{
    public partial class FluentTheme
    {
        public FluentTheme(IServiceProvider? sp = null)
        {
            FerroBackendHost.SetTheme(FerroThemeKind.Fluent);
        }
    }
}
