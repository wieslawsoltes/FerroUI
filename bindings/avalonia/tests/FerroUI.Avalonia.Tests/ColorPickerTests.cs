using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Converters;
using Avalonia.Controls.Primitives;
using Avalonia.Data;
using Avalonia.Data.Converters;
using Avalonia.Markup.Xaml;
using Avalonia.Markup.Xaml.Styling;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Tests;

/// <summary>The color picker of FerroUI with what an application gives it: palettes, overrides and handlers.</summary>
internal static partial class Program
{
    /// <summary>A palette of an application, three colors in two shades.</summary>
    private sealed class OwnPalette : IColorPalette
    {
        public int ColorCount => 3;
        public int ShadeCount => 2;
        public Color GetColor(int colorIndex, int shadeIndex) => Color.FromRgb((byte)colorIndex, (byte)shadeIndex, 7);
    }

    private sealed class OpaqueView : ColorView
    {
        public List<(Color Old, Color New)> Changes { get; } = [];

        protected override Color OnCoerceColor(Color value) => new(255, value.R, value.G, value.B);

        protected override void OnColorChanged(ColorChangedEventArgs e)
        {
            Changes.Add((e.OldColor, e.NewColor));
            base.OnColorChanged(e);
        }
    }

    private static void TestColorPicker()
    {
        // The colors of a palette lie in rows, one for each shade.
        var (view, own) = (new ColorView(), new OwnPalette());
        view.Palette = own;
        Assert(ReferenceEquals(view.Palette, own), $"The view has the palette it was given: {view.Palette}");
        Assert(view.PaletteColumnCount == 3, $"FerroUI asked for the number of its colors: {view.PaletteColumnCount}");
        var expected = from shade in Enumerable.Range(0, 2) from color in Enumerable.Range(0, 3) select own.GetColor(color, shade);
        Assert(view.PaletteColors is { } colors && colors.SequenceEqual(expected), $"And for each of them: {string.Join(" ", view.PaletteColors ?? [])}");

        // One of FerroUI needs no call back, and an application may ask it too.
        var fluent = new FluentColorPalette();
        view.Palette = fluent;
        Assert(ReferenceEquals(view.Palette, fluent) && view.PaletteColumnCount == fluent.ColorCount, $"The view has the other palette: {view.Palette}, {view.PaletteColumnCount}");
        Assert(view.PaletteColors.Count() == fluent.ColorCount * fluent.ShadeCount && view.PaletteColors.First() == fluent.GetColor(0, 0), $"With its colors: {view.PaletteColors.Count()}");
        view.PaletteColors = [Colors.Red, Colors.Lime];
        Assert(view.PaletteColors.SequenceEqual([Colors.Red, Colors.Lime]), "Colors of an application are the ones that are read again");

        // The two forms of the color follow each other, with one event for each change.
        var heard = new List<Color>();
        view.ColorChanged += (_, e) => heard.Add(e.NewColor);
        view.Color = Colors.Red;
        Assert(view.HsvColor == Colors.Red.ToHsv() && heard.SequenceEqual([Colors.Red]), $"The color has its other form: {view.HsvColor}, heard {string.Join(" ", heard)}");
        view.HsvColor = new HsvColor(1, 120, 1, 1);
        Assert(view.Color == Colors.Lime && heard.SequenceEqual([Colors.Red, Colors.Lime]), $"And back: {view.Color}, heard {string.Join(" ", heard)}");

        // What an application overrides is called in the place of FerroUI's.
        var opaque = new OpaqueView { Color = Color.FromArgb(10, 1, 2, 3) };
        Assert(opaque.Color == Color.FromRgb(1, 2, 3), $"The override says which color it is: {opaque.Color}");
        Assert(opaque.Changes.SequenceEqual([(Colors.White, Color.FromRgb(1, 2, 3))]), $"And hears of it: {string.Join(" ", opaque.Changes)}");

        var spectrum = new ColorSpectrum { Components = ColorSpectrumComponents.HueValue };
        Assert(spectrum.ThirdComponent == ColorComponent.Component2, $"The spectrum names the component it does not show: {spectrum.ThirdComponent}");

        TestColorConverters();

        var parsed = AvaloniaRuntimeXamlLoader.Parse<ColorPicker>("<ColorPicker xmlns='https://github.com/avaloniaui' Color='Lime'><ColorPicker.Palette><MaterialHalfColorPalette/></ColorPicker.Palette></ColorPicker>");
        Assert(parsed.Palette is MaterialHalfColorPalette half && parsed.PaletteColumnCount == half.ColorCount, $"A palette in XAML is one too: {parsed.Palette}, {parsed.PaletteColumnCount}");

        // An application includes the styles of the package for its theme, in markup or in code, and they are FerroUI's.
        const string Documents = "avares://Avalonia.Controls.ColorPicker/Themes/";
        var included = AvaloniaRuntimeXamlLoader.Parse<Styles>($"<Styles xmlns='https://github.com/avaloniaui'><StyleInclude Source='{Documents}Fluent/Fluent.xaml'/></Styles>");
        var ofSimple = new StyleInclude((Uri?)null) { Source = new Uri(Documents + "Simple/Simple.xaml") };
        Assert(ofSimple.Loaded is Styles && ofSimple.TryGetResource(typeof(ColorView), ThemeVariant.Light, out var theme) && theme is ControlTheme, $"The styles for the Simple theme have one for the view: {ofSimple.Loaded}");

        // The tab with the text of the color is the third one: a tab control has what the selected one shows.
        var window = new Window { Width = 600, Height = 500, Content = view, Styles = { included } };
        window.Show();
        window.UpdateLayout();
        Assert(window.GetVisualDescendants().OfType<TabControl>().Any(part => part.Name == "PART_TabControl"), "The view has the template of the included styles");
        view.SelectedIndex = (int)ColorViewTab.Components;
        window.UpdateLayout();
        var hex = window.GetVisualDescendants().OfType<TextBox>().FirstOrDefault(box => box.Name == "PART_HexTextBox");
        Assert(hex?.Text?.Contains("00ff00", StringComparison.OrdinalIgnoreCase) == true, $"The template shows the color: {hex?.Text ?? "no such part"}");
        window.Close();
    }

    private static void TestColorConverters()
    {
        object? Convert(IValueConverter converter, object? value, object? parameter = null) => converter.Convert(value, typeof(object), parameter, CultureInfo.InvariantCulture);
        object? Back(IValueConverter converter, object? value) => converter.ConvertBack(value, typeof(object), null, CultureInfo.InvariantCulture);

        var hex = new ColorToHexConverter();
        Assert(Convert(hex, Colors.Red) is "FFFF0000" && Convert(hex, Colors.Red, true) is "#FFFF0000", $"A color as a text: {Convert(hex, Colors.Red)}, {Convert(hex, Colors.Red, true)}");
        Assert(Back(hex, "#00FF00") is Color lime && lime == Colors.Lime, $"And back: {Back(hex, "#00FF00")}");
        Assert(Back(hex, "none") == AvaloniaProperty.UnsetValue, $"A text that is none has no value: {Back(hex, "none")}");
        hex.AlphaPosition = AlphaComponentPosition.Trailing;
        Assert(hex.AlphaPosition == AlphaComponentPosition.Trailing && Convert(hex, Colors.Red) is "FF0000FF", $"The place of its alpha is set: {Convert(hex, Colors.Red)}");

        var (brush, toBrush) = (new SolidColorBrush(Colors.Red), new ToBrushConverter());
        Assert(Convert(toBrush, Colors.Red) is ISolidColorBrush { Color: var red } && red == Colors.Red, $"A color as a brush: {Convert(toBrush, Colors.Red)}");
        Assert(ReferenceEquals(Convert(toBrush, brush), brush), $"A brush is the same one: {Convert(toBrush, brush)}");
        Assert(Convert(toBrush, "no color") == AvaloniaProperty.UnsetValue, $"What is neither has no value: {Convert(toBrush, "no color")}");
        Assert(Convert(new ToColorConverter(), brush) is Color color && color == Colors.Red, $"A brush as a color: {Convert(new ToColorConverter(), brush)}");

        var (nothing, some) = (new DoNothingForNullConverter(), new object());
        Assert(Convert(nothing, null) == BindingOperations.DoNothing && ReferenceEquals(Convert(nothing, some), some), $"Without a value nothing is done: {Convert(nothing, null)}, {Convert(nothing, some)}");
    }
}
