#nullable enable
using System;
using System.Collections.Generic;
using Avalonia.Controls;
using Avalonia.Styling;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Themes.Fluent
{
    /// <summary>The Fluent theme of FerroUI, with its palettes and its density.</summary>
    public unsafe partial class FluentTheme
    {
        public FluentTheme(IServiceProvider? sp = null)
        {
            Resources.MergedDictionaries.Add(OwnDocuments.Themes());
            Palettes = NativeResources.ByVariant<ColorPaletteResources>(Use);
        }

        private void Use(ThemeVariant variant, ColorPaletteResources? palette)
        {
            if (variant != ThemeVariant.Dark && variant != ThemeVariant.Light) throw new InvalidOperationException("FluentTheme.Palettes only supports Light and Dark variants.");
            FerroCalls.ThemePalette((void*)NativeAddress, variant == ThemeVariant.Dark, (void*)(palette?.NativeAddress ?? 0));
        }

        public IDictionary<ThemeVariant, ColorPaletteResources> Palettes { get; }
    }
}
