#nullable enable
using System;
using Avalonia.Markup.Xaml;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Themes.Simple
{
    /// <summary>The Simple theme of FerroUI.</summary>
    public partial class SimpleTheme
    {
        public SimpleTheme(IServiceProvider? sp = null)
        {
            FerroBackendHost.SetTheme(FerroThemeKind.Simple);
            Resources.MergedDictionaries.Add(new OwnThemes(typeof(SimpleTheme).Assembly));
        }
    }
}
