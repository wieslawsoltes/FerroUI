using System;
using System.Collections.Generic;
using System.Diagnostics.CodeAnalysis;
using System.Globalization;
using System.IO;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Media.TextFormatting;
using Avalonia.Platform;
using Avalonia.Platform.Storage;

namespace FerroUI.Avalonia.Tests;

/// <summary>Members that answer with what FerroUI has: cursors, values whose object is FerroUI's, and what a class says as long as nothing is set.</summary>
internal static partial class Program
{
    private static T Refused<T>(Action act, string what) where T : Exception
    {
        try { act(); }
        catch (T refused) { return refused; }
        throw new Exception($"Nothing refused {what}");
    }

    /// <summary>The value FerroUI has for a property, which .NET reads from it again.</summary>
    private static object? OfFerro(AvaloniaObject target, AvaloniaProperty property) => NativeResources.Own(target, property.FerroPropertyId);

    private static void TestCursors()
    {
        using var hand = new Cursor(StandardCursorType.Hand);
        Assert((hand.ToString(), Cursor.Parse("hand").ToString(), Cursor.Parse("Ibeam").ToString()) == ("Hand", "Hand", "Ibeam"), $"A cursor has its name: {hand}, {Cursor.Parse("Ibeam")}");
        Assert(Cursor.Parse(((int)StandardCursorType.Cross).ToString()).ToString() == "Cross", "A cursor has a number");
        Refused<ArgumentException>(static () => Cursor.Parse("none such"), "a cursor that is none");
        Refused<ArgumentOutOfRangeException>(static () => _ = new GlyphDrawingOptions { PixelSize = 0 }, "a size of no pixels");

        var border = new Border { Cursor = hand };
        Assert(OfFerro(border, InputElement.CursorProperty)?.ToString() == "Hand", $"FerroUI has the cursor of an element: {OfFerro(border, InputElement.CursorProperty)}");
        using var picture = new WriteableBitmap(new PixelSize(8, 8), new Vector(96, 96), PixelFormat.Bgra8888, AlphaFormat.Premul);
        using var made = new Cursor(picture, new PixelPoint(2, 3));
        border.Cursor = made;
        Assert(OfFerro(border, InputElement.CursorProperty)?.ToString() == made.ToString() && made.ToString() != "Hand", $"FerroUI has the cursor of a picture: {made}");
        border.Cursor = null;
        Assert(OfFerro(border, InputElement.CursorProperty) is null, "FerroUI has no cursor any more");
    }

    private static void TestValuesFerroOwns()
    {
        var border = new Border { BoxShadow = BoxShadows.Parse("5 6 7 0 #FF102030, inset 1 1 1 0 Red") };
        Assert(OfFerro(border, Border.BoxShadowProperty) is BoxShadows { Count: 2 } shadows && shadows == border.BoxShadow, $"FerroUI has the shadows: {OfFerro(border, Border.BoxShadowProperty)}");

        var text = new TextBlock { FontVariations = FontVariationSettings.Parse("wght=650") };
        Assert(text.FontVariations.Equals(OfFerro(text, TextElement.FontVariationsProperty)), $"FerroUI has the variations of the font: {OfFerro(text, TextElement.FontVariationsProperty)}");
        double Width(string? features)
        {
            var shown = new TextBlock { Text = "AVAVAVAVAVAV", FontSize = 40, FontFeatures = features is null ? null : FontFeatureCollection.Parse(features) };
            shown.Measure(Size.Infinity);
            return shown.DesiredSize.Width;
        }
        Assert(Width("kern=0") > Width(null) && Width("kern") == Width(null), $"The features of a font reach the text: {Width("kern=0")}, {Width("kern")}, {Width(null)}");

        var look = Typeface.Default.GlyphTypeface;
        var glyphs = new GlyphRun(look, 20, "Hi".AsMemory(), "Hi".Select(letter => look.CharacterToGlyphMap[letter]).ToArray(), new Point(1, 2));
        var drawing = new GlyphRunDrawing { GlyphRun = glyphs, Foreground = Brushes.Black };
        Assert(drawing.GetBounds().Width > 10 && OfFerro(drawing, GlyphRunDrawing.GlyphRunProperty) is GlyphRun { FontRenderingEmSize: 20 }, $"FerroUI has the glyphs of a drawing: {drawing.GetBounds()}");
    }

    /// <summary>What finds glyphs for an application, which FerroUI does itself.</summary>
    private sealed class NoFonts : IFontManagerImpl
    {
        public string GetDefaultFontFamilyName() => "None";
        public string[] GetInstalledFontFamilyNames(bool checkForUpdates = false) => [];
        public bool TryMatchCharacter(int codepoint, FontStyle fontStyle, FontWeight fontWeight, FontStretch fontStretch, string? familyName, CultureInfo? culture, [NotNullWhen(true)] out IPlatformTypeface? platformTypeface) => (platformTypeface = null) != null;
        public bool TryCreateGlyphTypeface(string familyName, FontStyle style, FontWeight weight, FontStretch stretch, [NotNullWhen(true)] out IPlatformTypeface? platformTypeface) => (platformTypeface = null) != null;
        public bool TryCreateGlyphTypeface(Stream stream, FontSimulations fontSimulations, [NotNullWhen(true)] out IPlatformTypeface? platformTypeface) => (platformTypeface = null) != null;
        public bool TryGetFamilyTypefaces(string familyName, [NotNullWhen(true)] out IReadOnlyList<Typeface>? familyTypefaces) => (familyTypefaces = null) != null;
    }

    private static void TestAnswersOfClasses()
    {
        Assert(FontManager.Current.DefaultFontFamily is { Name.Length: > 0 }, $"The fonts have a default: {FontManager.Current.DefaultFontFamily}");
        Refused<NotSupportedException>(static () => _ = new FontManager(new NoFonts()), "a font manager of an application");

        var options = new GlyphDrawingOptions { PaletteIndex = 2 };
        Assert(options == new GlyphDrawingOptions { PaletteIndex = 2 } && options != GlyphDrawingOptions.Default && options with { PaletteIndex = null } == GlyphDrawingOptions.Default, "Options are equal by what they say");
        var colors = new PlatformColorValues { AccentColor1 = Colors.Green };
        Assert((colors.AccentColor2, colors.AccentColor3) == (Colors.Green, Colors.Green) && (colors with { AccentColor3 = Colors.Red }).AccentColor3 == Colors.Red, $"The other accents are the first until they are given: {colors}");
        Assert(new PlatformColorValues().AccentColor2 == Color.FromRgb(0, 120, 215), "There is an accent without a platform");
        Assert(default(OpenFilePickerResult).Files is { Count: 0 }, "No result has no files");

        var element = new Border { DataContext = true };
        using (StyledElementExtensions.BindClass(element, "chosen", new Binding(), null!))
        {
            Assert(element.Classes.Contains("chosen"), "A class follows its binding");
            element.DataContext = false;
            Assert(!element.Classes.Contains("chosen"), "A class leaves with its binding");
        }
        Assert(ReferenceEquals(StyledElementExtensions.GetClassProperty("chosen"), StyledElementExtensions.GetClassProperty("chosen")), "The property of a class is one");
    }

    /// <summary>Counts how often a text is asked: a cache of the shaped runs does not ask again.</summary>
    private static void TestCacheOfRuns()
    {
        var look = new GenericTextRunProperties(Typeface.Default, 20, foregroundBrush: Brushes.Black);
        var paragraph = new GenericTextParagraphProperties(look);
        using var cache = new TextRunCache();
        TextLine Line(string text, double width = double.PositiveInfinity, int from = 0) => TextFormatter.Current.FormatLine(new OneText(text, look), from, width, paragraph, null, cache)!;
        var first = Line("Hello World");
        Assert(Line("Hello World", 1000).Width == first.Width, "A cached line is as wide as the first");
        var known = Line("Hi").Width;
        cache.Invalidate();
        Assert(known == first.Width && Line("Hi").Width < first.Width / 2, $"Another text counts after the cache was cleared: {known}, {first.Width}");
        cache.InvalidateFrom(0);
        Assert(Line("Hello World").Width == first.Width, "What comes after a place is shaped again");

        var glyphs = TextShaper.Current.ShapeText("Hello", new TextShaperOptions(Typeface.Default.GlyphTypeface, 20));
        glyphs.Dispose();
        glyphs.Dispose();
        Refused<ObjectDisposedException>(() => _ = glyphs[0], "glyphs that are released");
    }
}
