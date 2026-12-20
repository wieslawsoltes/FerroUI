#nullable enable
using System;
using System.Collections.Generic;
using Avalonia.Controls;
using Avalonia.Media;
using Avalonia.Styling;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Themes.Fluent
{
    [global::FerroUI.Avalonia.Interop.FerroHears]
    public partial class ColorPaletteResources
    {
        private readonly Dictionary<string, Color> _colors = new(StringComparer.Ordinal);
        private Color _accent;
        private bool _hasAccent;

        public ColorPaletteResources() { }

        public override bool HasResources => _hasAccent || _colors.Count > 0;

        public Color Accent
        {
            get => _accent;
            set
            {
                _hasAccent = true;
                SetAndRaise(AccentProperty, ref _accent, value);
                RaiseResourcesChanged();
            }
        }

        private Color GetColor(string key) => _colors.TryGetValue(key, out var c) ? c : default;
        private void SetColor(string key, Color value)
        {
            _colors[key] = value;
            RaiseResourcesChanged();
        }

        public Color AltHigh { get => GetColor("SystemAltHighColor"); set => SetColor("SystemAltHighColor", value); }
        public Color AltLow { get => GetColor("SystemAltLowColor"); set => SetColor("SystemAltLowColor", value); }
        public Color AltMedium { get => GetColor("SystemAltMediumColor"); set => SetColor("SystemAltMediumColor", value); }
        public Color AltMediumHigh { get => GetColor("SystemAltMediumHighColor"); set => SetColor("SystemAltMediumHighColor", value); }
        public Color AltMediumLow { get => GetColor("SystemAltMediumLowColor"); set => SetColor("SystemAltMediumLowColor", value); }
        public Color BaseHigh { get => GetColor("SystemBaseHighColor"); set => SetColor("SystemBaseHighColor", value); }
        public Color BaseLow { get => GetColor("SystemBaseLowColor"); set => SetColor("SystemBaseLowColor", value); }
        public Color BaseMedium { get => GetColor("SystemBaseMediumColor"); set => SetColor("SystemBaseMediumColor", value); }
        public Color BaseMediumHigh { get => GetColor("SystemBaseMediumHighColor"); set => SetColor("SystemBaseMediumHighColor", value); }
        public Color BaseMediumLow { get => GetColor("SystemBaseMediumLowColor"); set => SetColor("SystemBaseMediumLowColor", value); }
        public Color ChromeAltLow { get => GetColor("SystemChromeAltLowColor"); set => SetColor("SystemChromeAltLowColor", value); }
        public Color ChromeBlackHigh { get => GetColor("SystemChromeBlackHighColor"); set => SetColor("SystemChromeBlackHighColor", value); }
        public Color ChromeBlackLow { get => GetColor("SystemChromeBlackLowColor"); set => SetColor("SystemChromeBlackLowColor", value); }
        public Color ChromeBlackMedium { get => GetColor("SystemChromeBlackMediumColor"); set => SetColor("SystemChromeBlackMediumColor", value); }
        public Color ChromeBlackMediumLow { get => GetColor("SystemChromeBlackMediumLowColor"); set => SetColor("SystemChromeBlackMediumLowColor", value); }
        public Color ChromeDisabledHigh { get => GetColor("SystemChromeDisabledHighColor"); set => SetColor("SystemChromeDisabledHighColor", value); }
        public Color ChromeDisabledLow { get => GetColor("SystemChromeDisabledLowColor"); set => SetColor("SystemChromeDisabledLowColor", value); }
        public Color ChromeGray { get => GetColor("SystemChromeGrayColor"); set => SetColor("SystemChromeGrayColor", value); }
        public Color ChromeHigh { get => GetColor("SystemChromeHighColor"); set => SetColor("SystemChromeHighColor", value); }
        public Color ChromeLow { get => GetColor("SystemChromeLowColor"); set => SetColor("SystemChromeLowColor", value); }
        public Color ChromeMedium { get => GetColor("SystemChromeMediumColor"); set => SetColor("SystemChromeMediumColor", value); }
        public Color ChromeMediumLow { get => GetColor("SystemChromeMediumLowColor"); set => SetColor("SystemChromeMediumLowColor", value); }
        public Color ChromeWhite { get => GetColor("SystemChromeWhiteColor"); set => SetColor("SystemChromeWhiteColor", value); }
        public Color ErrorText { get => GetColor("SystemErrorTextColor"); set => SetColor("SystemErrorTextColor", value); }
        public Color ListLow { get => GetColor("SystemListLowColor"); set => SetColor("SystemListLowColor", value); }
        public Color ListMedium { get => GetColor("SystemListMediumColor"); set => SetColor("SystemListMediumColor", value); }
        public Color RegionColor { get => GetColor("SystemRegionColor"); set => SetColor("SystemRegionColor", value); }

        public override bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            if (key is string strKey)
            {
                if (_colors.TryGetValue(strKey, out var color))
                {
                    value = color;
                    return true;
                }
                if (_hasAccent && TryResolveAccentVariant(strKey, _accent, out var accentColor))
                {
                    value = accentColor;
                    return true;
                }
            }
            value = null;
            return false;
        }

        internal static bool TryResolveAccentVariant(string key, Color accent, out Color color)
        {
            switch (key)
            {
                case "SystemAccentColor":
                    color = accent;
                    return true;
                case "SystemAccentColorDark1":
                    color = Shade(accent, -0.15);
                    return true;
                case "SystemAccentColorDark2":
                    color = Shade(accent, -0.30);
                    return true;
                case "SystemAccentColorDark3":
                    color = Shade(accent, -0.45);
                    return true;
                case "SystemAccentColorLight1":
                    color = Shade(accent, 0.15);
                    return true;
                case "SystemAccentColorLight2":
                    color = Shade(accent, 0.30);
                    return true;
                case "SystemAccentColorLight3":
                    color = Shade(accent, 0.45);
                    return true;
                default:
                    color = default;
                    return false;
            }
        }

        private static Color Shade(Color c, double factor)
        {
            static byte Adjust(byte channel, double f)
            {
                double v = f < 0 ? channel * (1.0 + f) : channel + (255.0 - channel) * f;
                return (byte)Math.Clamp(Math.Round(v), 0, 255);
            }
            return Color.FromArgb(c.A, Adjust(c.R, factor), Adjust(c.G, factor), Adjust(c.B, factor));
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == AccentProperty)
                RaiseResourcesChanged();
        }
    }

    [global::FerroUI.Avalonia.Interop.FerroHears]
    public partial class FluentTheme
    {
        private static readonly Color DefaultAccentColor = Color.FromArgb(0xFF, 0x00, 0x78, 0xD7);
        private DensityStyle _densityStyle;
        private readonly Dictionary<ThemeVariant, ColorPaletteResources> _palettes = new();

        public FluentTheme(IServiceProvider? sp = null)
        {
            FerroBackendHost.SetTheme(FerroThemeKind.Fluent);
            Resources.MergedDictionaries.Add(new FluentPaletteResourceProvider(this));

            var cpTheme = new ControlTheme(typeof(ContentPage));
            cpTheme.Setters.Add(new Setter(Avalonia.Controls.Primitives.TemplatedControl.TemplateProperty,
                new Avalonia.Controls.Templates.FuncControlTemplate<ContentPage>((parent, scope) =>
                {
                    var topBar = new Avalonia.Controls.Presenters.ContentPresenter { Name = "PART_TopCommandBar" };
                    topBar[!Avalonia.Controls.Presenters.ContentPresenter.ContentProperty] = parent[!ContentPage.TopCommandBarProperty];
                    scope.Register("PART_TopCommandBar", topBar);
                    DockPanel.SetDock(topBar, Dock.Top);

                    var bottomBar = new Avalonia.Controls.Presenters.ContentPresenter { Name = "PART_BottomCommandBar" };
                    bottomBar[!Avalonia.Controls.Presenters.ContentPresenter.ContentProperty] = parent[!ContentPage.BottomCommandBarProperty];
                    scope.Register("PART_BottomCommandBar", bottomBar);
                    DockPanel.SetDock(bottomBar, Dock.Bottom);

                    var content = new Avalonia.Controls.Presenters.ContentPresenter { Name = "PART_ContentPresenter" };
                    content[!Avalonia.Controls.Presenters.ContentPresenter.ContentProperty] = parent[!ContentPage.ContentProperty];
                    content[!Avalonia.Controls.Presenters.ContentPresenter.ContentTemplateProperty] = parent[!ContentPage.ContentTemplateProperty];
                    scope.Register("PART_ContentPresenter", content);

                    var dock = new DockPanel
                    {
                        Children = { topBar, bottomBar, content },
                    };

                    var bg = new Border { Child = dock };
                    bg[!Border.BackgroundProperty] = parent[!Avalonia.Controls.Primitives.TemplatedControl.BackgroundProperty];
                    return bg;
                })));
            Resources[typeof(ContentPage)] = cpTheme;
        }

        public DensityStyle DensityStyle
        {
            get => _densityStyle;
            set => SetAndRaise(DensityStyleProperty, ref _densityStyle, value);
        }

        public IDictionary<ThemeVariant, ColorPaletteResources> Palettes => _palettes;

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
        }

        private sealed class FluentPaletteResourceProvider(FluentTheme owner) : ResourceProvider
        {
            public override bool HasResources => true;

            public override bool TryGetResource(object key, ThemeVariant? theme, out object? value)
            {
                var tv = theme ?? ThemeVariant.Default;
                if (owner._palettes.TryGetValue(tv, out var palette) && palette != null && palette.TryGetResource(key, tv, out value))
                    return true;
                if (tv.InheritVariant is { } parentTv && owner._palettes.TryGetValue(parentTv, out var parentPal) && parentPal != null && parentPal.TryGetResource(key, tv, out value))
                    return true;
                if (owner._palettes.TryGetValue(ThemeVariant.Default, out var defPal) && defPal != null && defPal.TryGetResource(key, tv, out value))
                    return true;

                if (key is string strKey)
                {
                    if (ColorPaletteResources.TryResolveAccentVariant(strKey, DefaultAccentColor, out var accent))
                    {
                        value = accent;
                        return true;
                    }
                    if (strKey == "SystemRegionColor")
                    {
                        value = tv == ThemeVariant.Dark ? Color.FromArgb(0xFF, 0x1F, 0x1F, 0x1F) : Colors.White;
                        return true;
                    }
                }

                value = null;
                return false;
            }
        }
    }
}
