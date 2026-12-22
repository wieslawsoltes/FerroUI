#nullable enable
using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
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
        private Color _accent;

        public ColorPaletteResources() { }
        protected override ulong CreateNativeFerroHandle() => FerroImports.PaletteNew();
        public override bool HasResources => NativeResources.Has(this);
        public override bool TryGetResource(object key, ThemeVariant? theme, out object? value) => NativeResources.Find(this, NativeResources.Provider, key, theme, out value);

        public Color Accent
        {
            get => _accent;
            set { Set(value); SetAndRaise(AccentProperty, ref _accent, value); }
        }
        public Color RegionColor { get => Get(); set => Set(value); }

        private Color Get([CallerMemberName] string name = "") => TryGetResource(name == nameof(RegionColor) ? "SystemRegionColor" : $"System{name}Color", null, out var value) && value is Color color ? color : default;

        private void Set(Color value, [CallerMemberName] string name = "")
        {
            FerroImports.PaletteSet(FerroHandle, NativeResources.KeyOf(name), value.ToUInt32());
            RaiseResourcesChanged();
        }
    }

    [global::FerroUI.Avalonia.Interop.FerroHears]
    public partial class FluentTheme
    {
        private readonly AvaloniaDictionary<ThemeVariant, ColorPaletteResources> _palettes = new(2);
        private DensityStyle _densityStyle;

        public FluentTheme(IServiceProvider? sp = null)
        {
            FerroBackendHost.SetTheme(FerroThemeKind.Fluent);
            Resources.MergedDictionaries.Add(new NativeProvider(FerroImports.ThemeColors()));
            Resources.MergedDictionaries.Add(new OwnThemes(typeof(FluentTheme).Assembly));
            _palettes.ForEachItem((variant, palette) => Use(variant, palette), (variant, _) => Use(variant, null), () => throw new NotSupportedException("The palettes can not be reset."));
        }

        private static void Use(ThemeVariant variant, ColorPaletteResources? palette)
        {
            if (variant != ThemeVariant.Dark && variant != ThemeVariant.Light) throw new InvalidOperationException("FluentTheme.Palettes only supports Light and Dark variants.");
            FerroImports.ThemePalette(variant == ThemeVariant.Dark, palette?.FerroHandle ?? 0);
        }

        public IDictionary<ThemeVariant, ColorPaletteResources> Palettes => _palettes;

        public DensityStyle DensityStyle
        {
            get => _densityStyle;
            set { if (SetAndRaise(DensityStyleProperty, ref _densityStyle, value)) FerroImports.ThemeDensity(value == DensityStyle.Compact); }
        }
    }
}
