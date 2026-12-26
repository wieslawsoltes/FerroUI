using System;
using System.Collections.Generic;
using System.Diagnostics.CodeAnalysis;
using System.Globalization;
using System.IO;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Media.Fonts;
using Avalonia.Media.Imaging;
using Avalonia.Media.TextFormatting;
using Avalonia.Platform;
using Avalonia.Platform.Storage;
using Avalonia.Themes.Fluent;
using Avalonia.Threading;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Tests;

/// <summary>Members that answer with what FerroUI has: cursors, values whose object is FerroUI's, and what a class says as long as nothing is set.</summary>
internal static partial class Program
{
    /// <summary>The value FerroUI has for a property, which .NET reads from it again.</summary>
    private static object? OfFerro(AvaloniaObject target, AvaloniaProperty property) => OwnOf(null, target, FerroIdOf(property));

    [System.Runtime.CompilerServices.UnsafeAccessor(System.Runtime.CompilerServices.UnsafeAccessorKind.StaticMethod, Name = "Own")]
    private static extern object? OwnOf([System.Runtime.CompilerServices.UnsafeAccessorType("Avalonia.Controls.NativeResources, Avalonia.Base")] object? type, AvaloniaObject target, long property);
    [System.Runtime.CompilerServices.UnsafeAccessor(System.Runtime.CompilerServices.UnsafeAccessorKind.Method, Name = "get_FerroPropertyId")]
    private static extern long FerroIdOf(AvaloniaProperty property);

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

    /// <summary>The dialog of the package has its content from the document that is in the assembly, and can be shown.</summary>
    private static void TestAboutDialog()
    {
        Application.Current!.Styles.Add(new FluentTheme());
        var dialog = new global::Avalonia.Dialogs.AboutAvaloniaDialog();
        Assert(dialog.Content is Grid && dialog.Title == "About Avalonia", $"The dialog has {dialog.Content ?? "nothing"} and is called {dialog.Title ?? "nothing"}");
        dialog.Show();
        var texts = dialog.GetVisualDescendants().OfType<TextBlock>().Where(static one => one.Bounds.Width > 0).ToArray();
        dialog.Close();
        Assert(texts.Length > 3, $"The dialog shows {texts.Length} texts");
    }

    /// <summary>An element of a template that hears only the event has its first data context told too, which FerroUI gives what shows the template.</summary>
    private static void TestDataOfATemplate()
    {
        List<object?> heard = [];
        var made = new Border();
        made.DataContextChanged += (_, _) => heard.Add(made.DataContext);
        var control = new ContentControl { ContentTemplate = new FuncDataTemplate<object>((_, _) => made, true) };
        var window = new Window { Content = control };
        window.Show();
        foreach (string? one in new[] { "1", "2", null })
        {
            control.Content = one;
            Dispatcher.UIThread.RunJobs();
        }
        window.Close();
        Assert(heard is ["1", "2", null], $"The element of the template hears {string.Join(", ", heard.Select(static one => one ?? "none"))}");
    }

    /// <summary>An element that gives itself the brush it has from above already keeps it when another one comes from above, and FerroUI draws with it: as a current value, and as its own one
    /// beside many others. So does one whose handler gives another value while it is told (<see cref="GivenMeanwhile"/>).</summary>
    private static void TestSameAsAbove()
    {
        foreach (bool isCurrent in new[] { true, false })
        {
            var text = new TextBlock();
            if (!isCurrent) (text.Width, text.Height, text.MinWidth, text.MinHeight, text.MaxWidth, text.MaxHeight, text.Opacity, text.FontSize) = (50, 50, 10, 10, 90, 90, 0.5, 20);
            var above = new Border { Child = text };
            TextElement.SetForeground(above, Brushes.Red);
            if (isCurrent) text.SetCurrentValue(TextBlock.ForegroundProperty, Brushes.Red);
            else text.Foreground = Brushes.Red;
            TextElement.SetForeground(above, Brushes.Blue);
            string? drawn = OfFerro(text, TextBlock.ForegroundProperty)?.ToString();
            Assert(ReferenceEquals(text.Foreground, Brushes.Red) && drawn == Brushes.Red.ToString(), $"The text has {text.Foreground} and is drawn with {drawn}, as a current value: {isCurrent}");
        }

        string said = GivenMeanwhile.Say(OfFerro);
        Assert(said == GivenMeanwhile.Expected, $"The elements say {said}");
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

    /// <summary>Settings of an application, in which a tap may move far.</summary>
    private sealed class WideTaps : DefaultPlatformSettings
    {
        public int Asked;
        public override Size GetTapSize(PointerType type) { Asked++; return base.GetTapSize(type) * 50; }
    }

    /// <summary>FerroUI goes by the key gestures an application changes, and by the settings it has instead of those of the platform.</summary>
    private static void TestSettingsOfAnApplication()
    {
        int taps = 0;
        var box = new TextBox { Text = "one two", Width = 100, Height = 30, HorizontalAlignment = HorizontalAlignment.Left };
        var border = new Border { Width = 100, Height = 100, Background = Brushes.Red, HorizontalAlignment = HorizontalAlignment.Left };
        border.Tapped += (_, _) => taps++;
        var window = new Window { Width = 200, Height = 200, Content = new StackPanel { Children = { box, border } } };
        window.Show();
        box.Focus();
        var keys = Application.Current!.PlatformSettings!.HotkeyConfiguration;
        Assert(ReferenceEquals(keys, Application.Current.PlatformSettings.HotkeyConfiguration), "The key gestures are one object");
        var own = new KeyGesture(Key.J, KeyModifiers.Control);
        keys.SelectAll.Add(own);
        window.KeyPress(Key.J, RawInputModifiers.Control, PhysicalKey.J, null);
        Assert(box.SelectedText == "one two", $"A gesture an application adds selects all: '{box.SelectedText}'");
        keys.SelectAll.Remove(own);
        box.ClearSelection();
        window.KeyPress(Key.J, RawInputModifiers.Control, PhysicalKey.J, null);
        Assert(box.SelectedText is null or "", $"One it takes away does not: '{box.SelectedText}'");

        // Each begins elsewhere: a press at the place of the last one is the second of a double tap.
        void Drag(double y)
        {
            window.MouseMove(new Point(10, y));
            window.MouseDown(new Point(10, y), MouseButton.Left);
            window.MouseMove(new Point(80, y));
            window.MouseUp(new Point(80, y), MouseButton.Left);
        }

        Drag(60);
        Assert(taps == 0, "A pointer that moves far does not tap");
        var settings = new WideTaps();
        using (AvaloniaLocator.EnterScope())
        {
            AvaloniaLocator.CurrentMutable.Bind<IPlatformSettings>().ToConstant(settings);
            Drag(90);
            Assert(taps == 1 && settings.Asked > 0, $"The settings of an application say how far: {taps}, {settings.Asked}");
        }
        Drag(120);
        Assert(taps == 1, "Without them those of the platform do");
        window.Close();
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

    /// <summary>An element that measures and places itself: ten units inside of what it is given, and with a width of its own where it has one.</summary>
    private sealed class PlacesItself : Border
    {
        public int Measured { get; private set; }
        public double OwnWidth { get; init; } = double.NaN;
        public bool Fails { get; init; }

        protected override Size MeasureCore(Size availableSize)
        {
            Measured++;
            if (Fails) throw new InvalidOperationException("An element that cannot be measured");
            return base.MeasureCore(availableSize.Deflate(new Thickness(10))).Inflate(new Thickness(10));
        }

        protected override void ArrangeCore(Rect finalRect)
        {
            base.ArrangeCore(finalRect.Deflate(10));
            if (!double.IsNaN(OwnWidth)) Bounds = Bounds.WithWidth(OwnWidth);
        }
    }

    private sealed class CountingWindow : Window
    {
        public int Measured { get; private set; }
        public int Arranged { get; private set; }
        protected override Type StyleKeyOverride => typeof(Window);

        protected override Size MeasureCore(Size availableSize)
        {
            Measured++;
            return base.MeasureCore(availableSize);
        }

        protected override void ArrangeCore(Rect finalRect)
        {
            Arranged++;
            base.ArrangeCore(finalRect);
        }
    }

    /// <summary>An element that makes its child when its template is applied.</summary>
    private sealed class MakesItsChild : Decorator
    {
        public int Applied;

        public override void ApplyTemplate()
        {
            base.ApplyTemplate();
            Applied++;
            Child ??= new Border { Width = 30, Height = 20 };
        }
    }

    /// <summary>The layout calls an override of <c>MeasureCore</c> and of <c>ArrangeCore</c>, and what the class of FerroUI does is behind <c>base</c>.</summary>
    private static void TestLayoutCores()
    {
        var placed = new PlacesItself { Child = new Border { Width = 30, Height = 20 } };
        placed.Measure(new Size(200, 100));
        Assert(placed.DesiredSize == new Size(50, 40) && placed.Measured == 1, $"An element measures itself: {placed.DesiredSize}, {placed.Measured}");
        placed.Measure(new Size(45, 100));
        Assert(placed.DesiredSize == new Size(45, 40) && placed.Measured == 2, $"What its base says of other sizes is not said of it: {placed.DesiredSize}, {placed.Measured}");
        placed.Arrange(new Rect(5, 5, 100, 60));
        Assert(placed.Bounds == new Rect(15, 15, 80, 40), $"An element places itself: {placed.Bounds}");

        var told = new List<Rect>();
        var narrow = new PlacesItself { OwnWidth = 7, Child = new Border { Width = 30, Height = 20 } };
        narrow.PropertyChanged += (_, e) => { if (e.Property == Visual.BoundsProperty) told.Add((Rect)e.NewValue!); };
        narrow.Measure(new Size(200, 100));
        narrow.Arrange(new Rect(0, 0, 100, 60));
        Assert(narrow.Bounds == new Rect(10, 10, 7, 40), $"The bounds an element gives itself are its bounds: {narrow.Bounds}");
        Assert(told.SequenceEqual([new Rect(10, 10, 80, 40), new Rect(10, 10, 7, 40)]), $"Both changes of the bounds are told: {string.Join(" ", told)}");
        Refuses<InvalidOperationException>(() => new PlacesItself { Fails = true }.Measure(new Size(200, 100)), "What an override throws comes to who measures");

        var makes = new MakesItsChild();
        makes.Measure(new Size(200, 100));
        Assert(makes.DesiredSize == new Size(30, 20) && makes.Applied == 1, $"An element makes its children before it is measured: {makes.DesiredSize}, {makes.Applied}");

        var window = new CountingWindow { Width = 100, Height = 80, Content = new Button() };
        window.Show();
        window.UpdateLayout();
        Assert(window is { Measured: > 0, Arranged: > 0 } && window.Bounds.Size == new Size(100, 80), $"A window too: {window.Measured}, {window.Arranged}, {window.Bounds}");
        window.Close();
    }

    /// <summary>A button that says where the focus goes from it.</summary>
    private sealed class Steers : Button
    {
        public InputElement? Next, Previous, First, Last;
        public bool Takes;
        public (IInputElement? Focused, IInputElement? Candidate, bool IsReverse) Asked, AskedAsCandidate;
        protected override Type StyleKeyOverride => typeof(Button);

        protected override InputElement? GetNextTabStopOverride() => Next ?? base.GetNextTabStopOverride();
        protected override InputElement? GetPreviousTabStopOverride() => Previous ?? base.GetPreviousTabStopOverride();
        protected override InputElement? GetFirstFocusableElementOverride() => First ?? base.GetFirstFocusableElementOverride();
        protected override InputElement? GetLastFocusableElementOverride() => Last ?? base.GetLastFocusableElementOverride();

        protected override bool ProcessTabStopOverride(IInputElement? focusedElement, IInputElement? candidateTabStopElement, bool isReverse, bool didCycleFocusAtRootVisual, ref IInputElement? newTabStop)
        {
            Asked = (focusedElement, candidateTabStopElement, isReverse);
            var isTaken = base.ProcessTabStopOverride(focusedElement, candidateTabStopElement, isReverse, didCycleFocusAtRootVisual, ref newTabStop);
            if (Takes) newTabStop = this;
            return isTaken || Takes;
        }

        protected override bool ProcessCandidateTabStopOverride(IInputElement? focusedElement, IInputElement? candidateTabStopElement, IInputElement? overridenCandidateTabStopElement, bool isReverse, ref IInputElement? newTabStop)
        {
            AskedAsCandidate = (focusedElement, candidateTabStopElement, isReverse);
            return base.ProcessCandidateTabStopOverride(focusedElement, candidateTabStopElement, overridenCandidateTabStopElement, isReverse, ref newTabStop);
        }
    }

    /// <summary>The focus asks the members with which a class of an application steers it.</summary>
    private static void TestTabStops()
    {
        var (first, second, third) = (new Steers(), new Steers(), new Button());
        var window = new Window { Content = new StackPanel { Children = { first, second, third } } };
        window.Show();
        var focus = window.FocusManager!;
        focus.Focus(first);
        Assert(focus.FindNextElement(NavigationDirection.Next) == second, "The focus goes on where nobody says otherwise");
        Assert(first.Asked == (first, second, false) && second.AskedAsCandidate == (first, second, false), "The element with the focus is asked, and the one that would get it");
        first.Next = third;
        Assert(focus.FindNextElement(NavigationDirection.Next) == third, "An element says which is the next");
        first.Takes = true;
        Assert(focus.FindNextElement(NavigationDirection.Next) is null, "An element keeps the focus");
        focus.Focus(second);
        Assert(focus.FindNextElement(NavigationDirection.Previous) == first && second.Asked == (second, first, true), "The focus goes back");
        second.Previous = third;
        Assert(focus.FindNextElement(NavigationDirection.Previous) == third, "An element says which is the previous");
        (second.First, second.Last) = (third, first);
        Assert(FocusManager.FindFirstFocusableElement(second) == third && FocusManager.FindLastFocusableElement(second) == first, "An element says which are the first and the last in it");
        window.Close();
    }
}
