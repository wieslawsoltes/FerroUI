#nullable enable
using System;
using System.Collections.Generic;
using Avalonia.Collections;
using Avalonia.Controls;
using Avalonia.Markup.Xaml;
using Avalonia.Media;
using Avalonia.Styling;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Themes.Fluent
{
    /// <summary>A palette of FerroUI: its colors, and the shades of the accent, are there.</summary>
    public unsafe partial class ColorPaletteResources
    {
        private Color GetColor(string key) => TryGetResource(key, null, out var value) && value is Color color ? color : default;

        private void SetColor(string key, Color value) => FerroCalls.PaletteSet((void*)NativeAddress, NativeResources.KeyOf(key), value.ToUInt32());

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == AccentProperty) SetColor("SystemAccentColor", Accent);
        }
    }

    /// <summary>The Fluent theme of FerroUI, with its palettes and its density.</summary>
    [FerroHears]
    public unsafe partial class FluentTheme
    {
        private readonly AvaloniaDictionary<ThemeVariant, ColorPaletteResources> _palettes = new(2);
        private DensityStyle _densityStyle;

        public FluentTheme(IServiceProvider? sp = null)
        {
            Resources.MergedDictionaries.Add(new OwnThemes(typeof(FluentTheme).Assembly));
            _palettes.ForEachItem(Use, (variant, _) => Use(variant, null), static () => throw new NotSupportedException("Dictionary reset not supported"));
        }

        private void Use(ThemeVariant variant, ColorPaletteResources? palette)
        {
            if (variant != ThemeVariant.Dark && variant != ThemeVariant.Light) throw new InvalidOperationException("FluentTheme.Palettes only supports Light and Dark variants.");
            FerroCalls.ThemePalette((void*)NativeAddress, variant == ThemeVariant.Dark, (void*)(palette?.NativeAddress ?? 0));
        }

        public IDictionary<ThemeVariant, ColorPaletteResources> Palettes => _palettes;

        public DensityStyle DensityStyle
        {
            get => _densityStyle;
            set { if (SetAndRaise(DensityStyleProperty, ref _densityStyle, value)) FerroCalls.ThemeDensity((void*)NativeAddress, value == DensityStyle.Compact); }
        }
    }
}
