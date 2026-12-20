#nullable enable
using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Text;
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
        private bool _hasColors;

        public ColorPaletteResources() { }
        protected override ulong CreateNativeFerroHandle() => FerroImports.PaletteNew();
        public override bool HasResources => _hasColors;

        public Color Accent
        {
            get => _accent;
            set { Set(value); SetAndRaise(AccentProperty, ref _accent, value); }
        }

        public Color AltHigh { get => Get(); set => Set(value); }
        public Color AltLow { get => Get(); set => Set(value); }
        public Color AltMedium { get => Get(); set => Set(value); }
        public Color AltMediumHigh { get => Get(); set => Set(value); }
        public Color AltMediumLow { get => Get(); set => Set(value); }
        public Color BaseHigh { get => Get(); set => Set(value); }
        public Color BaseLow { get => Get(); set => Set(value); }
        public Color BaseMedium { get => Get(); set => Set(value); }
        public Color BaseMediumHigh { get => Get(); set => Set(value); }
        public Color BaseMediumLow { get => Get(); set => Set(value); }
        public Color ChromeAltLow { get => Get(); set => Set(value); }
        public Color ChromeBlackHigh { get => Get(); set => Set(value); }
        public Color ChromeBlackLow { get => Get(); set => Set(value); }
        public Color ChromeBlackMedium { get => Get(); set => Set(value); }
        public Color ChromeBlackMediumLow { get => Get(); set => Set(value); }
        public Color ChromeDisabledHigh { get => Get(); set => Set(value); }
        public Color ChromeDisabledLow { get => Get(); set => Set(value); }
        public Color ChromeGray { get => Get(); set => Set(value); }
        public Color ChromeHigh { get => Get(); set => Set(value); }
        public Color ChromeLow { get => Get(); set => Set(value); }
        public Color ChromeMedium { get => Get(); set => Set(value); }
        public Color ChromeMediumLow { get => Get(); set => Set(value); }
        public Color ChromeWhite { get => Get(); set => Set(value); }
        public Color ErrorText { get => Get(); set => Set(value); }
        public Color ListLow { get => Get(); set => Set(value); }
        public Color ListMedium { get => Get(); set => Set(value); }
        public Color RegionColor { get => Get(); set => Set(value); }

        private Color Get([CallerMemberName] string name = "") => Find(FerroHandle, KeyOf(name), false, out var color) ? color : default;

        private void Set(Color value, [CallerMemberName] string name = "")
        {
            _hasColors = true;
            var text = Encoding.UTF8.GetBytes(name);
            fixed (byte* bytes = text) FerroImports.PaletteSet(FerroHandle, bytes, text.Length, value.ToUInt32());
            RaiseResourcesChanged();
        }

        private static string KeyOf(string name) => name == nameof(RegionColor) ? "SystemRegionColor" : $"System{name}Color";

        public override bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            bool found = Find(FerroHandle, key, false, out var color);
            value = found ? color : null;
            return found;
        }

        /// <summary>Finds a color of a palette, or of the theme of the application for 0.</summary>
        internal static bool Find(ulong palette, object key, bool isDark, out Color color)
        {
            uint argb = 0;
            bool found = false;
            if (key is string name)
            {
                var text = Encoding.UTF8.GetBytes(name);
                fixed (byte* bytes = text) found = FerroImports.ThemeColor(palette, bytes, text.Length, isDark, &argb);
            }
            color = Color.FromUInt32(argb);
            return found;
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
            Resources.MergedDictionaries.Add(new PaletteResources(this));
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

        /// <summary>The colors of the theme: of its palettes, or else of FerroUI.</summary>
        private sealed class PaletteResources(FluentTheme theme) : ResourceProvider
        {
            public override bool HasResources => true;

            public override bool TryGetResource(object key, ThemeVariant? variant, out object? value)
            {
                bool isDark = variant == ThemeVariant.Dark;
                if (theme._palettes.TryGetValue(isDark ? ThemeVariant.Dark : ThemeVariant.Light, out var palette) && palette.TryGetResource(key, variant, out value)) return true;
                bool found = ColorPaletteResources.Find(0, key, isDark, out var color);
                value = found ? color : null;
                return found;
            }
        }
    }
}
