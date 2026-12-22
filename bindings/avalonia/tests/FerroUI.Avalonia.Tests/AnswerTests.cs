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
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Media;
using Avalonia.Media.Fonts;
using Avalonia.Media.Imaging;
using Avalonia.Media.TextFormatting;
using Avalonia.Platform;
using Avalonia.Platform.Storage;

namespace FerroUI.Avalonia.Tests;

/// <summary>Members that answer with what FerroUI has: cursors, values whose object is FerroUI's, and what a class says as long as nothing is set.</summary>
internal static partial class Program
{
    /// <summary>The value FerroUI has for a property, which .NET reads from it again.</summary>
    private static object? OfFerro(AvaloniaObject target, AvaloniaProperty property) => NativeResources.Own(target, property.FerroPropertyId);

    private static void TestCursors()
    {
        using var hand = new Cursor(StandardCursorType.Hand);
        Assert((hand.ToString(), Cursor.Parse("hand").ToString(), Cursor.Parse("Ibeam").ToString()) == ("Hand", "Hand", "Ibeam"), $"A cursor has its name: {hand}, {Cursor.Parse("Ibeam")}");
        Assert(Cursor.Parse(((int)StandardCursorType.Cross).ToString()).ToString() == "Cross", "A cursor has a number");
        Assert(Refuses<ArgumentException>(static () => Cursor.Parse("none such")), "Nothing refused a cursor that is none");
        Assert(Refuses<ArgumentOutOfRangeException>(static () => _ = new GlyphDrawingOptions { PixelSize = 0 }), "Nothing refused a size of no pixels");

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
        Assert(Refuses<NotSupportedException>(static () => _ = new FontManager(new NoFonts())), "Nothing refused a font manager of an application");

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
        Assert(Refuses<ObjectDisposedException>(() => _ = glyphs[0]), "Nothing refused glyphs that are released");
    }
    /// <summary>The outline of a glyph is a geometry of the renderer, which can be asked, transformed and drawn.</summary>
    private static void TestOutlines()
    {
        var typeface = Typeface.Default.GlyphTypeface;
        var outline = typeface.GetGlyphOutline(typeface.CharacterToGlyphMap['H'])!;
        Assert(outline.Bounds is { Width: > 100, Height: > 100 } && outline.ContourLength > outline.Bounds.Height, $"The outline of a glyph has a size: {outline.Bounds}, {outline.ContourLength}");
        Assert(typeface.GetGlyphOutline(ushort.MaxValue) is null, "A glyph that is none has no outline");

        double scale = 80 / outline.Bounds.Height;
        var shown = outline.WithTransform(Matrix.CreateTranslation(-outline.Bounds.X, -outline.Bounds.Y) * Matrix.CreateScale(scale, scale) * Matrix.CreateTranslation(10, 10));
        Assert(shown.SourceGeometry.Bounds == outline.Bounds && Math.Abs(shown.Transform.M11 - scale) < 1e-6 && Math.Abs(shown.Bounds.Height - 80) < 0.1, $"A geometry is transformed: {shown.Bounds}, {shown.Transform}");
        // The bar of the letter goes through the middle; above it there is nothing.
        Point middle = shown.Bounds.Center, above = middle.WithY(15);
        Assert(shown.FillContains(middle) && !shown.FillContains(above) && shown.StrokeContains(new Pen(Brushes.Black, 200), above), "A geometry has points");
        Assert(shown.TryGetPointAndTangentAtDistance(1, out var at, out var along) && shown.TryGetPointAtDistance(1, out var same) && at == same && along != default, $"A geometry has a way: {at}, {along}");
        Assert(shown.TryGetSegment(0, 40, true, out var part) && Math.Abs(part.ContourLength - 40) < 1, "A geometry has parts");
        Assert(shown.Intersect(outline.WithTransform(Matrix.CreateTranslation(1e6, 0))) is not { ContourLength: > 0 } && shown.WithTransform(Matrix.CreateScale(2, 2)).Bounds.Height > 159, "Two geometries have something in common");

        var window = ShowDrawn(context => context.DrawGeometry(Brushes.Red, null, shown));
        Assert(PixelAt(window, (int)middle.X, (int)middle.Y) == Colors.Red && PixelAt(window, (int)above.X, (int)above.Y) == Colors.White, $"The outline is drawn: {PixelAt(window, (int)middle.X, (int)middle.Y)}");
        window.Close();
    }

    private static void TestPlatformTypefaces()
    {
        var typeface = Typeface.Default.GlyphTypeface;
        var platform = typeface.PlatformTypeface;
        Assert(platform.FamilyName.Length > 0 && (platform.Weight, platform.Style, platform.Stretch) == (typeface.Weight, typeface.Style, typeface.Stretch), $"A typeface is one of the platform: {platform.FamilyName}, {platform.Weight}");
        Assert(platform.TryGetTable(OpenTypeTag.Parse("head"), out var head) && head.Length == 54, $"A font has tables: {head.Length}");
        Assert(!platform.TryGetTable(OpenTypeTag.Parse("none"), out head) && head.IsEmpty, "A font has not every table");
        Assert(platform.TryGetStream(out var file) && file.Length > head.Length, "A font is a file");
        Assert(typeface.TextShaperTypeface is not null, "A typeface is one of the shaper");
        Assert(new GlyphTypeface(platform, FontSimulations.None).GlyphCount == typeface.GlyphCount, "A typeface is made of one of the platform");
    }
    private sealed class KeyedButton : Button
    {
        public int Keys { get; private set; }
        protected override Type StyleKeyOverride => typeof(Button);

        protected override void OnAccessKey(RoutedEventArgs e)
        {
            Keys++;
            base.OnAccessKey(e);
        }
    }

    /// <summary>The access key of an element comes to the member its class overrides, and what the class of FerroUI does by it is behind <c>base</c>.</summary>
    private static void TestAccessKeys()
    {
        int clicks = 0;
        var (button, box) = (new KeyedButton { Content = "_Own" }, new TextBox());
        button.Click += (_, _) => clicks++;
        var window = new Window { Content = new StackPanel { Children = { button, new Label { Content = "_Text", Target = box }, box } } };
        window.Show();
        window.KeyPress(Key.O, RawInputModifiers.Alt, PhysicalKey.O, "o");
        Assert((button.Keys, clicks) == (1, 1), $"An access key comes to the member and clicks: {button.Keys}, {clicks}");
        window.KeyPress(Key.T, RawInputModifiers.Alt, PhysicalKey.T, "t");
        Assert(box.IsFocused && button.Keys == 1, "The access key of a label is for its target");
        window.Close();
    }
}
