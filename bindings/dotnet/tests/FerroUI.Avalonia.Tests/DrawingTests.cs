using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Animation;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Headless;
using Avalonia.Layout;
using Avalonia.Markup.Xaml.MarkupExtensions;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Media.Immutable;
using Avalonia.Media.TextFormatting;
using Avalonia.Platform;
using Avalonia.Rendering.SceneGraph;
using Avalonia.Skia;
using FerroUI.Avalonia.Interop;
using SkiaSharp;
using Rectangle = Avalonia.Controls.Shapes.Rectangle;

namespace FerroUI.Avalonia.Tests;

internal static partial class Program
{
    /// <summary>A control that draws what a test says.</summary>
    private sealed class Painted(Action<DrawingContext> draw) : Control
    {
        public override void Render(DrawingContext context) => draw(context);
    }

    /// <summary>An operation that draws what a test says.</summary>
    private sealed class Operation(Rect bounds, Action<ImmediateDrawingContext> draw) : ICustomDrawOperation
    {
        public Exception? Failed { get; private set; }
        public Rect Bounds => bounds;
        public bool HitTest(Point p) => bounds.Contains(p);
        public bool Equals(ICustomDrawOperation? other) => ReferenceEquals(this, other);
        public void Dispose() { }

        public void Render(ImmediateDrawingContext context)
        {
            try { draw(context); }
            catch (Exception e) { Failed = e; }
        }
    }

    /// <summary>An image of an application, which writes down what it is drawn with.</summary>
    private sealed class OwnImage : IImage
    {
        public readonly List<(Rect From, Rect To)> Drawn = [];
        public Size Size => new(20, 10);

        public void Draw(DrawingContext context, Rect sourceRect, Rect destRect)
        {
            Drawn.Add((sourceRect, destRect));
            context.DrawRectangle(Brushes.Red, null, destRect);
        }
    }

    private static void TestImagesOfAnApplication()
    {
        var image = new OwnImage();
        bool isRefused = false;
        var window = ShowDrawn(context =>
        {
            image.Drawn.Clear();
            context.DrawImage(image, new Rect(10, 10, 20, 20));
            context.DrawImage(image, new Rect(0, 0, 5, 5), new Rect(50, 50, 20, 20));
            isRefused = Refuses<ArgumentNullException>(() => context.DrawImage(null!, new Rect(0, 0, 5, 5))) && Refuses<ArgumentNullException>(() => context.DrawImage(null!, default, new Rect(0, 0, 5, 5)));
        });
        Assert(PixelAt(window, 20, 20) == Colors.Red && PixelAt(window, 60, 60) == Colors.Red && PixelAt(window, 40, 40) == Colors.White, $"An image draws where it is asked to: {PixelAt(window, 20, 20)}, {PixelAt(window, 60, 60)}");
        Assert(image.Drawn is [var whole, var part] && whole == (new Rect(0, 0, 20, 10), new Rect(10, 10, 20, 20)) && part == (new Rect(0, 0, 5, 5), new Rect(50, 50, 20, 20)), $"All of it is drawn unless a part is named: {string.Join(", ", image.Drawn)}");
        Assert(isRefused, "There is an image to draw");
        window.Close();
    }

    [System.Runtime.CompilerServices.UnsafeAccessor(System.Runtime.CompilerServices.UnsafeAccessorKind.Field, Name = "_ferro")]
    private static extern ref FerroOwned? OwnerOf(GlyphRun run);

    /// <summary>A run of glyphs is what its constructor was given until something needs the object of FerroUI. Nobody can see which of the two it is.</summary>
    private static void TestDescribedGlyphs()
    {
        var look = Typeface.Default.GlyphTypeface;
        ushort[] IndicesOf(string text) => Array.ConvertAll(text.ToCharArray(), letter => look.CharacterToGlyphMap.TryGetGlyph(letter, out ushort glyph) ? glyph : (ushort)0);
        GlyphRun Run(string text, bool byGlyphs, Point? origin, int level)
        {
            if (!byGlyphs) return new(look, 20, text.AsMemory(), IndicesOf(text), origin, level);
            var glyphs = new GlyphInfo[text.Length];
            for (int i = 0; i < glyphs.Length; i++) glyphs[i] = new(7, (level & 1) == 0 ? i : glyphs.Length - 1 - i, 3 + i / 7.0);
            return new(look, 20, text.AsMemory(), glyphs, origin, level);
        }
        static (Rect, GlyphRunMetrics, Point) Measured(GlyphRun run) => (run.Bounds, run.Metrics, run.BaselineOrigin);
        static string Said(GlyphRun run) => $"{run.FontRenderingEmSize} {run.BiDiLevel} {run.IsLeftToRight} {run.Characters} {string.Join(",", run.GlyphInfos)}";

        (string Name, Action<GlyphRun> Change)[] changes =
        [
            ("size", static run => run.FontRenderingEmSize = 41), ("origin", static run => run.BaselineOrigin = new(3, 4)), ("level", static run => run.BiDiLevel = 1),
            ("characters", static run => run.Characters = "a ".AsMemory()), ("glyphs", static run => run.GlyphInfos = [new(3, 0, 5), new(4, 1, 6.5)]),
        ];
        foreach (var text in new[] { "", "Hi", "Hi  ", " a b \r\n" })
            foreach (var origin in new Point?[] { null, new(5, 6) })
                foreach (int level in new[] { 0, 1 })
                    foreach (bool byGlyphs in new[] { false, true })
                        foreach (var (name, change) in changes)
                        {
                            string what = $"'{text}', {origin}, {level}, {byGlyphs}, {name}";
                            GlyphRun described = Run(text, byGlyphs, origin, level), made = Run(text, byGlyphs, origin, level);
                            made.FindGlyphIndex(0);
                            Assert(OwnerOf(made) is not null, $"A run finds a glyph without an object: {what}");
                            Assert(Measured(described) == Measured(made) && Measured(described) == Measured(made), $"A run that is described has other measures: {what}: {Measured(described)}, {Measured(made)}");
                            Assert(OwnerOf(described) is null, $"A run has an object to be measured: {what}");
                            described.Dispose();
                            Assert(OwnerOf(described) is null && Measured(described) == Measured(made), $"A run that is released is described no more: {what}");
                            change(described);
                            change(made);
                            Assert(Measured(described) == Measured(made) && Said(described) == Said(made), $"A run changes in another way after it was measured: {what}: {Said(described)}, {Said(made)}, {Measured(described)}, {Measured(made)}");
                            // Both can be used after they were released, and be released again.
                            made.Dispose();
                            Assert(Measured(described) == Measured(made) && made.InkBounds == described.InkBounds, $"A run that is released has other measures: {what}");
                            made.Dispose();
                            described.Dispose();
                        }

        var indices = IndicesOf("WWWW");
        var kept = new GlyphRun(look, 20, "WWWW".AsMemory(), indices);
        Array.Clear(indices);
        Assert(Measured(kept) == Measured(Run("WWWW", false, null, 0)), "A run reads its indices after it was made");
        var infos = new List<GlyphInfo> { new(3, 0, 5) };
        var given = new GlyphRun(look, 20, "a".AsMemory(), infos);
        Assert(ReferenceEquals(given.GlyphInfos, infos) && ReferenceEquals(given.GlyphTypeface, look) && OwnerOf(given) is null, "A run gives back what it was given");
        Assert(Refuses<ArgumentNullException>(() => _ = new GlyphRun(null!, 20, default, infos)) && Refuses<ArgumentNullException>(() => _ = new GlyphRun(look, 20, default, (ushort[])null!)), "Nothing refused a run of nothing");
    }

    /// <summary>Whatever paints with a brush shows what it becomes, though no element is told of it: each way an element can paint with one, in two windows.</summary>
    private static void TestBrushesAreSeen()
    {
        SolidColorBrush brush = new(Colors.Red), mask = new(Colors.Black);
        GradientStop start = new(Colors.Red, 0), end = new(Colors.Red, 1);
        int drawn = 0;
        var hidden = new Border { Background = brush };
        var moved = new StackPanel();
        for (int row = 0; row < 40; row++) moved.Children.Add(new Border { Height = 5, Background = brush });
        var parts = new (string Name, Control Shown)[]
        {
            ("a background", new Border { Background = brush }),
            ("a border", new Border { BorderBrush = brush, BorderThickness = new Thickness(20) }),
            ("the fill of a shape", new Rectangle { Fill = brush }),
            ("the stroke of a shape", new Rectangle { Stroke = brush, StrokeThickness = 20 }),
            ("a text", new TextBlock { Text = "HHH", FontSize = 40, Foreground = brush }),
            ("a drawing of a control", new Painted(context => { drawn++; context.DrawRectangle(brush, null, new Rect(0, 0, 40, 40)); })),
            ("a pen", new Painted(context => context.DrawLine(new Pen(brush, 40), new Point(0, 20), new Point(40, 20)))),
            ("a gradient", new Border { Background = new LinearGradientBrush { GradientStops = { start, end } } }),
            ("a brush that is looked up", new Border { [!Border.BackgroundProperty] = new DynamicResourceExtension("Paint") }),
            // Not as the official packages: the surface keeps the old color there (DEVIATIONS.md, "A visual with a `BitmapCache`").
            ("a surface that is kept", new Border { Background = brush, CacheMode = new BitmapCache() }),
            ("a visual that was hidden", hidden),
            ("rows that move", new Canvas { ClipToBounds = true, Children = { moved } }),
        };
        moved.Width = 40;
        var places = new Canvas { Resources = { ["Paint"] = brush } };
        for (int index = 0; index < parts.Length; index++)
        {
            var shown = parts[index].Shown;
            (shown.Width, shown.Height) = (40, 40);
            Canvas.SetLeft(shown, index * 40);
            places.Children.Add(shown);
        }
        // Not as the official packages: what is masked stays as it was drawn there (DEVIATIONS.md, "A server visual keeps the brush of `OpacityMaskBrush`").
        var masked = new Border { Width = 40, Height = 40, Background = Brushes.Purple, OpacityMask = mask };
        Canvas.SetTop(masked, 40);
        places.Children.Add(masked);
        var window = new Window { Width = parts.Length * 40, Height = 80, Background = Brushes.White, Content = places };
        var second = new Window { Width = 40, Height = 40, Background = Brushes.White, Content = new Border { Background = brush } };
        window.Show();
        second.Show();
        string Wrong(Color wanted, Color before) => string.Join(", ", parts.Select((part, index) => (part.Name, At: new PixelRect(index * 40, 0, 40, 40)))
            .Where(part => !Has(window, part.At, wanted) || Has(window, part.At, before)).Select(part => part.Name));

        Assert(Wrong(Colors.Red, Colors.Lime) == "", $"All is red at first, but {Wrong(Colors.Red, Colors.Lime)}");
        int drawings = drawn;
        var was = Colors.Red;
        foreach (var color in new[] { Colors.Lime, Colors.Blue, Colors.Red, Colors.Lime })
        {
            // Nobody sees the first of two colors. Rows move with the change, between two changes and without one.
            brush.Color = Colors.Black;
            brush.Color = start.Color = end.Color = color;
            mask.Color = color == Colors.Blue ? Colors.Transparent : Colors.Black;
            hidden.IsVisible = true;
            Canvas.SetTop(moved, color == Colors.Blue ? -20 : -45);
            Assert(Wrong(color, was) == "", $"All has the color {color}, but {Wrong(color, was)}");
            Assert(PixelAt(second, 20, 20) == color, $"And so has the other window: {PixelAt(second, 20, 20)}");
            Assert(PixelAt(window, 20, 60) == (color == Colors.Blue ? Colors.White : Colors.Purple), $"A mask of another color hides or shows: {PixelAt(window, 20, 60)}");
            hidden.IsVisible = color == Colors.Blue;
            Canvas.SetTop(moved, -30);
            Assert(PixelAt(window, 11 * 40 + 20, 20) == color, "Rows that move have the color they had");
            was = color;
        }
        Assert(drawn == drawings, $"No control draws anew for it: {drawn - drawings}");
        window.Close();
        second.Close();
    }

    /// <summary>What a brush draws that draws a drawing or an element: where it lies, with the values of the brush, until it is given back.</summary>
    private static void TestContentOfABrush()
    {
        static ISceneBrushContent? Of(TileBrush brush) => ((ISceneBrush)brush).CreateContent();
        var turned = new RotateTransform(30);
        var drawing = new GeometryDrawing { Geometry = new RectangleGeometry(new Rect(3, 4, 10, 20)), Brush = Brushes.Red };
        var brush = new DrawingBrush(drawing) { Opacity = 0.5, Transform = turned, TransformOrigin = RelativePoint.TopLeft };
        var content = Of(brush)!;
        Assert(content.Brush == brush && content.Rect == new Rect(3, 4, 10, 20), $"It is of the brush, and as large as what is drawn: {content.Rect}");
        Assert((content.Opacity, content.Transform, content.TransformOrigin, content.RelativeTransform) == (0.5, turned, RelativePoint.TopLeft, null), "It has the values of the brush");
        (brush.Opacity, drawing.Geometry) = (1, new RectangleGeometry(new Rect(0, 0, 5, 5)));
        Assert(content.Opacity == 1 && content.Rect == new Rect(3, 4, 10, 20), "It follows the brush, and stays the drawing that was recorded");
        using (var later = Of(brush)) Assert(later!.Rect == new Rect(0, 0, 5, 5), $"A later one is another: {later.Rect}");
        content.Dispose();
        content.Dispose();
        Assert(content.Brush == brush, "It is given back twice");
        Assert(Of(new DrawingBrush()) is null && Of(new DrawingBrush(new DrawingGroup())) is null && Of(new VisualBrush()) is null, "Nothing to draw is no content");

        var element = new Border { Width = 30, Height = 20, Background = Brushes.Blue };
        element.Measure(Size.Infinity);
        element.Arrange(new Rect(7, 8, 30, 20));
        using var shown = Of(new VisualBrush(element));
        Assert(shown!.Rect == new Rect(0, 0, 30, 20), $"An element is as large as it was laid out: {shown.Rect}");
    }

    /// <summary>The values of a brush, a pen and a transform that nothing paints with yet are seen by whoever does later, and each change after that is, whoever comes when.</summary>
    private static void TestFirstValuesAreSeen()
    {
        static Border Of(IBrush? brush) => new() { Width = 40, Height = 40, Background = brush };
        var places = new StackPanel { Orientation = Orientation.Horizontal };
        var window = new Window { Width = 400, Height = 40, Background = Brushes.White, Content = places };
        window.Show();
        int Add(Control shown)
        {
            (shown.Width, shown.Height) = (40, 40);
            places.Children.Add(shown);
            return places.Children.Count * 40 - 20;
        }

        // Several values before the first use; a second element later, and a change after each.
        var brush = new SolidColorBrush(Colors.Black) { Opacity = 0.5 };
        (brush.Color, brush.Opacity) = (Colors.Red, 1);
        Assert((brush.Color, brush.Opacity) == (Colors.Red, 1.0), "The values are there before anything is painted");
        int first = Add(Of(brush));
        Assert(PixelAt(window, first, 20) == Colors.Red, $"The first element has the last of them: {PixelAt(window, first, 20)}");
        brush.Color = Colors.Blue;
        int second = Add(Of(brush));
        Assert(PixelAt(window, first, 20) == Colors.Blue && PixelAt(window, second, 20) == Colors.Blue, "The second one has the color of then, as the first");
        brush.Color = Colors.Lime;
        Assert(PixelAt(window, first, 20) == Colors.Lime && PixelAt(window, second, 20) == Colors.Lime, "And both have the next");

        // A pen, a drawing and a tile that have the brush before they are used, and one that is given another brush.
        SolidColorBrush line = new(Colors.Black), fill = new(Colors.Black), other = new(Colors.Black);
        Pen pen = new(line, 2), replaced = new(new SolidColorBrush(Colors.Black), 40);
        var drawing = new GeometryDrawing { Geometry = new RectangleGeometry(new Rect(0, 0, 40, 40)), Brush = fill };
        (pen.Thickness, line.Color, fill.Color, replaced.Brush) = (40, Colors.Red, Colors.Red, other);
        other.Color = Colors.Red;
        int[] at =
        [
            Add(new Painted(context => context.DrawLine(pen, new Point(0, 20), new Point(40, 20)))),
            Add(new Painted(context => context.DrawLine(replaced, new Point(0, 20), new Point(40, 20)))),
            Add(Of(new DrawingBrush(drawing))),
        ];
        Assert(at.All(x => PixelAt(window, x, 20) == Colors.Red), $"What was changed before the first picture is in it: {string.Join(", ", at.Select(x => PixelAt(window, x, 20)))}");
        line.Color = fill.Color = other.Color = Colors.Blue;
        Assert(at.All(x => PixelAt(window, x, 20) == Colors.Blue), $"And what is changed after it is in the next: {string.Join(", ", at.Select(x => PixelAt(window, x, 20)))}");

        // Another color from the drawing of the first frame that has the brush.
        var during = new SolidColorBrush(Colors.Black);
        during.Color = Colors.Red;
        bool changes = true;
        int own = Add(new Painted(context =>
        {
            context.FillRectangle(during, new Rect(0, 0, 40, 40));
            if (changes) during.Color = Colors.Blue;
            changes = false;
        }));
        _ = PixelAt(window, own, 20);
        Assert(PixelAt(window, own, 20) == Colors.Blue, $"A color that is set while the brush is drawn first is shown: {PixelAt(window, own, 20)}");

        // A transform with values before its use, and after it.
        var moved = new TranslateTransform { X = 7 };
        moved.X = 40;
        var turned = new RotateTransform { Angle = 45 };
        turned.Angle = 180;
        var part = new Border { Width = 20, Height = 40, HorizontalAlignment = HorizontalAlignment.Left, Background = Brushes.Red, RenderTransform = turned, RenderTransformOrigin = new RelativePoint(1, 0.5, RelativeUnit.Relative) };
        int place = Add(new Border { Child = part, RenderTransform = moved });
        Assert(PixelAt(window, place + 50, 20) == Colors.Red && PixelAt(window, place + 30, 20) == Colors.White, "It is where both transforms say");
        (moved.X, turned.Angle) = (0, 0);
        Assert(PixelAt(window, place - 10, 20) == Colors.Red && PixelAt(window, place + 50, 20) == Colors.White, "And where they say later");

        // Whoever listens hears each change from then on, once, with what was before.
        var heard = new SolidColorBrush(Colors.Red);
        heard.Color = Colors.Blue;
        var told = new List<(object?, object?)>();
        heard.PropertyChanged += (_, e) => { if (e.Property == SolidColorBrush.ColorProperty) told.Add((e.OldValue, e.NewValue)); };
        heard.Color = Colors.Lime;
        var colors = new List<Color>();
        using (heard.GetObservable(SolidColorBrush.ColorProperty).Subscribe(new Each<Color>(colors.Add))) heard.Color = Colors.Red;
        heard.Color = Colors.Black;
        Assert(told.SequenceEqual([(Colors.Blue, Colors.Lime), (Colors.Lime, Colors.Red), (Colors.Red, Colors.Black)]), $"A listener hears: {string.Join(", ", told)}");
        Assert(colors.SequenceEqual([Colors.Lime, Colors.Red]), $"An observer hears: {string.Join(", ", colors)}");

        // A color that is bound or animated before the brush is used, and one that goes over in a transition.
        var source = new Border { Tag = Colors.Red };
        var bound = new SolidColorBrush(Colors.Black) { [!SolidColorBrush.ColorProperty] = source[!Control.TagProperty] };
        int last = Add(Of(bound));
        Assert(PixelAt(window, last, 20) == Colors.Red, $"A bound color: {PixelAt(window, last, 20)}");
        source.Tag = Colors.Blue;
        Assert(PixelAt(window, last, 20) == Colors.Blue, $"The next one: {PixelAt(window, last, 20)}");
        var animated = new SolidColorBrush(Colors.Red);
        var given = animated.SetValue(SolidColorBrush.ColorProperty, Colors.Lime, BindingPriority.Animation);
        animated.Color = Colors.Blue;
        places.Children.Clear();
        int alone = Add(Of(animated));
        Assert(PixelAt(window, alone, 20) == Colors.Lime, $"An animated color: {PixelAt(window, alone, 20)}");
        given!.Dispose();
        Assert(PixelAt(window, alone, 20) == Colors.Blue, $"The one below it, when that ends: {PixelAt(window, alone, 20)}");
        var slow = new SolidColorBrush(Colors.Red) { Transitions = [new ColorTransition { Property = SolidColorBrush.ColorProperty, Duration = TimeSpan.FromHours(1) }] };
        slow.Color = Colors.Blue;
        Assert(slow.Color == Colors.Red, $"A transition begins at the color of before: {slow.Color}");
        window.Close();
    }

    private static Window ShowDrawn(Action<DrawingContext> draw)
    {
        var window = new Window { Width = 100, Height = 100, Background = Brushes.White, Content = new Painted(draw) };
        window.Show();
        return window;
    }

    private static bool Refuses<T>(Action what) where T : Exception
    {
        try { what(); }
        catch (T) { return true; }
        return false;
    }

    /// <summary>What a control draws waits in the ring: an object that is changed after the call is drawn as it was, and one FerroUI follows is seen as it is.</summary>
    private static void TestDrawingsWait()
    {
        SolidColorBrush fill = new(Colors.Red), line = new(Colors.Lime);
        var pen = new Pen(line, 4);
        var shape = new RectangleGeometry(new Rect(0, 60, 20, 20));
        int kept = 0;
        bool waits = false;
        ulong wrong = FerroSharedRing.GetOrInit().ErrorCount;
        var window = ShowDrawn(context =>
        {
            var all = FerroSharedRing.GetOrInit().Kept;
            context.DrawRectangle(fill, null, new Rect(0, 0, 20, 20));
            context.DrawLine(pen, new Point(0, 40), new Point(20, 40));
            context.DrawGeometry(fill, pen, shape);
            context.DrawRectangle(new ImmutableLinearGradientBrush([new ImmutableGradientStop(0, Colors.Blue), new ImmutableGradientStop(1, Colors.Blue)]), null, new Rect(30, 0, 20, 20));
            var text = new FormattedText("HHHHHHHH", CultureInfo.InvariantCulture, FlowDirection.LeftToRight, Typeface.Default, 40, Brushes.Red);
            using (context.PushClip(new Rect(60, 0, 40, 40))) context.DrawText(text, new Point(60, -5));
            kept = all.Count;
            using (context.PushClip(new Rect(30, 25, 20, 30)))
            {
                var layout = new TextLayout("HHHH", Typeface.Default, 40, Brushes.Lime);
                layout.Draw(context, new Point(30, 15));
                int named = all.Count;
                layout.Dispose();
                waits = named > 0 && all.Count == named;
            }
            text.SetForegroundBrush(Brushes.Blue);
            using (context.PushClip(new Rect(60, 50, 40, 40))) context.DrawText(text, new Point(60, 45));
            using var bitmap = new WriteableBitmap(new PixelSize(8, 8), new Vector(96, 96), PixelFormat.Bgra8888, AlphaFormat.Opaque);
            using (var pixels = bitmap.Lock())
                unsafe { new Span<uint>((void*)pixels.Address, pixels.RowBytes / 4 * 8).Fill(0xFF00FF00); }
            context.DrawImage(bitmap, new Rect(30, 60, 20, 20));
        });
        Assert(PixelAt(window, 10, 10) == Colors.Red && PixelAt(window, 10, 40) == Colors.Lime && PixelAt(window, 10, 70) == Colors.Red && PixelAt(window, 1, 70) == Colors.Lime, "Shapes are drawn with brushes, a pen and a geometry of the property system");
        Assert(kept >= 5, $"What the records name waits with them: {kept}");
        Assert(PixelAt(window, 40, 10) == Colors.Blue, $"A gradient that does not change is drawn: {PixelAt(window, 40, 10)}");
        Assert(PixelAt(window, 40, 70) == Colors.Lime, $"A bitmap that is disposed after the call was drawn before that: {PixelAt(window, 40, 70)}");
        Assert(waits && Has(window, new PixelRect(30, 25, 20, 30), Colors.Lime), "A text that is disposed after the call is drawn with the others, and goes after that");
        Assert(Has(window, new PixelRect(60, 0, 40, 40), Colors.Red) && !Has(window, new PixelRect(60, 0, 40, 40), Colors.Blue), "A text is drawn with the brush it had");
        Assert(Has(window, new PixelRect(60, 50, 40, 40), Colors.Blue) && !Has(window, new PixelRect(60, 50, 40, 40), Colors.Red), "A text has its new brush after the change");
        // Nobody calls `InvalidateVisual`.
        (fill.Color, line.Color, pen.Thickness, shape.Rect) = (Colors.Blue, Colors.Red, 20, new Rect(0, 80, 20, 20));
        Assert(PixelAt(window, 10, 10) == Colors.Blue, $"A brush has another color where it was drawn: {PixelAt(window, 10, 10)}");
        Assert(PixelAt(window, 10, 47) == Colors.Red, $"A pen is wider where it was drawn: {PixelAt(window, 10, 47)}");
        Assert(PixelAt(window, 10, 61) == Colors.White, $"A geometry is somewhere else: {PixelAt(window, 10, 61)}");
        Assert(FerroSharedRing.GetOrInit().Kept.Count == 0 && FerroSharedRing.GetOrInit().ErrorCount == wrong, "Nothing is kept after a drawing, and no record was wrong");
        window.Close();
    }

    private static unsafe bool Has(Window window, PixelRect part, Color color)
    {
        using var frame = window.CaptureRenderedFrame()!;
        using var locked = frame.Lock();
        uint wanted = locked.Format == PixelFormats.Rgba8888 ? (uint)(color.A << 24 | color.B << 16 | color.G << 8 | color.R) : color.ToUInt32();
        for (int y = part.Y; y < part.Bottom; y++)
            if (new ReadOnlySpan<uint>((byte*)locked.Address + y * locked.RowBytes + part.X * 4, part.Width).Contains(wanted))
                return true;
        return false;
    }

    /// <summary>One thread has the pixels of a bitmap from the lock until it gives them back: the others wait, and what it wrote is drawn.</summary>
    private static unsafe void TestPixelsOfOneThread()
    {
        static WriteableBitmap New() => new(new PixelSize(16, 16), new Vector(96, 96), PixelFormats.Bgra8888, AlphaFormat.Premul);
        static void Fill(ILockedFramebuffer held, Color color) => new Span<uint>((void*)held.Address, held.RowBytes / 4 * held.Size.Height).Fill(color.ToUInt32());

        using (var bitmap = New())
        {
            ILockedFramebuffer first = bitmap.Lock(), second = bitmap.Lock();
            Assert(first.Address != 0 && first.Address == second.Address && (first.Size, first.RowBytes, first.Dpi) == (new PixelSize(16, 16), 64, new Vector(96, 96))
                && (first.Format, first.AlphaFormat) == (PixelFormats.Bgra8888, AlphaFormat.Premul), $"Where the pixels are: {first.Address}, {second.Address}, {first.Size}, {first.RowBytes}, {first.Dpi}, {first.Format}");
            uint seen = 0;
            var other = Task.Run(() => { using var held = bitmap.Lock(); seen = *(uint*)held.Address; });
            var copy = Task.Run(() => { var pixels = new uint[256]; fixed (uint* start = pixels) bitmap.CopyPixels(new PixelRect(0, 0, 16, 16), (nint)start, 1024, 64); return pixels[255]; });
            first.Dispose();
            Assert(!other.Wait(100) && !copy.Wait(0), "Other threads wait until the pixels are given back as often as they were locked");
            Fill(second, Colors.Blue);
            second.Dispose();
            Assert(other.Wait(10_000) && copy.Wait(10_000), "Then they go on");
            Assert(seen == Colors.Blue.ToUInt32() && copy.Result == seen, $"And find what was written: {seen:x}, {copy.Result:x}");
        }

        using (var bitmap = New())
        {
            var held = bitmap.Lock();
            Assert(Task.Run(() => Refuses<SynchronizationLockException>(held.Dispose)).Result, "Another thread gives the pixels back");
            held.Dispose();
            Assert(Refuses<NullReferenceException>(held.Dispose) && Task.Run(() => { using var _ = bitmap.Lock(); }).Wait(10_000), "Its own thread cannot, or can twice");
        }

        // Drawn, drawn into a bitmap and shown in a window that closes, while this thread has the pixels.
        var shown = New();
        var image = new Image { Source = shown, Width = 16, Height = 16 };
        var window = new Window { Width = 16, Height = 16, Background = Brushes.White, Content = image };
        window.Show();
        Assert(PixelAt(window, 8, 8) == Colors.White, $"Nothing was written: {PixelAt(window, 8, 8)}");
        using (var held = shown.Lock()) Fill(held, Colors.Red);
        Assert(PixelAt(window, 8, 8) == Colors.Red, $"What was written is drawn without another word: {PixelAt(window, 8, 8)}");
        var again = shown.Lock();
        Fill(again, Colors.Blue);
        image.InvalidateVisual();
        _ = PixelAt(window, 8, 8);
        using (var target = new RenderTargetBitmap(new PixelSize(16, 16))) target.Render(image);
        window.Close();
        again.Dispose();

        // The pixels stay until they are given back, also those of a bitmap that has gone: not as the official packages, whose program ends when it reads them
        // (DEVIATIONS.md, "The pixels of a `WriteableBitmap`"). That a lock is refused after that is read in the official code (Ref.Item), and not run there.
        var last = shown.Lock();
        shown.Dispose();
        Fill(last, Colors.Lime);
        last.Dispose();
        Assert(Refuses<ObjectDisposedException>(() => shown.Lock()), "A bitmap that has gone is locked");
    }

    /// <summary>The collector sees the small object of a bitmap alone: FerroUI tells it of the pixels, once when they come and once when they go.</summary>
    private static unsafe void TestPixelsAreTold()
    {
        const int Count = 400;
        static WriteableBitmap New() => new(new PixelSize(512, 512), new Vector(96, 96), PixelFormats.Bgra8888, AlphaFormat.Premul);
        // Nobody disposes them and nobody asks for a collection: 400 MB of pixels are a reason for one.
        int before = GC.CollectionCount(0);
        for (int i = 0; i < Count; i++) _ = New();
        Assert(GC.CollectionCount(0) > before, "The collector did not come for 400 MB of pixels nobody has any more");
        // Whoever makes one or lets one go tells it at once, and nobody else does now.
        GC.Collect();
        GC.WaitForPendingFinalizers();
        var one = New();
        long made = Volatile.Read(ref *FerroImports.PixelsUntold());
        one.Dispose();
        Assert(made == 0 && Volatile.Read(ref *FerroImports.PixelsUntold()) == 0, "The collector was not told of a bitmap");
    }

    /// <summary>What an object of .NET owns in FerroUI beside elements, a bitmap or a text, is given back once: by the first of the threads that release it, or
    /// after the collection that took the memory of the object, and no object gets what was another one's.</summary>
    private static void TestOwnedOnce()
    {
        static WriteableBitmap New(int width) => new(new PixelSize(width, 1), new Vector(96, 96), PixelFormats.Bgra8888, AlphaFormat.Premul);
        static int WidthOf(WriteableBitmap bitmap)
        {
            try { using var held = bitmap.Lock(); return held.Size.Width; }
            catch (ObjectDisposedException) { return 0; }
        }

        // Two threads release the same bitmaps and one reads them, while this one makes others in their places.
        const int Count = 256;
        for (int round = 0; round < 40; round++)
        {
            var bitmaps = Enumerable.Range(1, Count).Select(New).ToArray();
            using var start = new Barrier(4);
            int read = 0, wrong = 0;
            void Release() { start.SignalAndWait(); foreach (var one in bitmaps) one.Dispose(); }
            void Read()
            {
                start.SignalAndWait();
                for (int i = 0; i < Count; i++) if (WidthOf(bitmaps[i]) is not 0 and var width) { read++; if (width != i + 1) wrong++; }
            }
            var threads = new Action[] { Release, Release, Read }.Select(static run => new Thread(() => run())).ToArray();
            foreach (var thread in threads) thread.Start();
            start.SignalAndWait();
            var others = Enumerable.Range(1, Count).Select(static i => New(1000 + i)).ToArray();
            foreach (var thread in threads) thread.Join();
            Assert(wrong == 0 && bitmaps.All(static one => WidthOf(one) == 0), $"{wrong} of {read} bitmaps that were read are other ones, or were not released");
            Assert(others.Select(WidthOf).SequenceEqual(Enumerable.Range(1001, Count)), "A bitmap was released with another one");
            foreach (var one in others) one.Dispose();
        }

        // The finalizer of an object brings a bitmap back that nothing else had: it is as it was.
        BringsBack.Back.Clear();
        Leave();
        for (int i = 0; i < 3; i++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            _ = Enumerable.Range(1, Count).Select(static i => New(1000 + i)).ToArray();
        }
        var back = BringsBack.Back.Cast<WriteableBitmap>().Select(WidthOf).Order().ToArray();
        Assert(back.SequenceEqual(Enumerable.Range(1, Count)), $"{back.Length} bitmaps are back, {back.Count(static width => width != 0)} of them as they were");
        foreach (WriteableBitmap one in BringsBack.Back) one.Dispose();
        BringsBack.Back.Clear();

        // Objects that are made and dropped while no job runs: bitmaps of another thread, and texts of this one, which has the fonts. The young generation holds all
        // of them, so there is a collection after every step, and nobody waits for any but the last: what one step made is gone before the next but one ends where the
        // threads of the collector have a core, and a few later on a busy machine.
        Exception? failure = null;
        var other = new Thread(() =>
        {
            try { Drops("bitmaps of a thread", static i => New(1 + i % 16)); }
            catch (Exception e) { failure = e; }
            // The fonts are those of the UI thread (DEVIATIONS.md).
            try { _ = new global::Avalonia.Media.TextFormatting.TextLayout("text", Typeface.Default, 12, Brushes.Black); failure ??= new("a text of this thread"); }
            catch (InvalidOperationException e) when (e.Message.Contains("UI thread")) { }
        });
        other.Start();
        other.Join();
        Assert(failure == null, $"{failure}");
        Drops("texts", static _ => new global::Avalonia.Media.TextFormatting.TextLayout("text", Typeface.Default, 12, Brushes.Black));

        static void Drops(string what, Func<int, object> make)
        {
            const int Step = 10_000;
            long before = Owned(), most = 0;
            for (int i = 1; i <= 10 * Step; i++)
            {
                _ = make(i);
                if (i % 1000 == 0) most = Math.Max(most, Owned() - before);
                if (i % Step == 0) GC.Collect(0);
            }
            GC.WaitForPendingFinalizers();
            // What belongs to a thread goes when that makes its next one.
            _ = make(0);
            long left = Owned() - before;
            Assert(most <= 5 * Step && left <= 16, $"Of {10 * Step} {what} {most} were there at once, and {left} are left");
        }

        [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
        static void Leave() { for (int i = 1; i <= Count; i++) _ = new BringsBack(New(i)); }

        // The values objects of .NET own that belong to this thread or to none, as `ferro_avalonia_alive` counts them: the last of its numbers.
        static unsafe long Owned()
        {
            long* numbers = stackalloc long[32];
            return numbers[Alive(numbers, 32) - 1];
        }
    }

    /// <summary>What an operation of an application draws, with the calls of its context and on the canvas it leases.</summary>
    private static void TestOperations()
    {
        List<string> seen = [];
        ImmediateDrawingContext? after = null;
        ImmutableSolidColorBrush red = new(Colors.Red), blue = new(Colors.Blue), lime = new(Colors.Lime);
        var gradient = new ImmutableLinearGradientBrush([new ImmutableGradientStop(0, Colors.Blue), new ImmutableGradientStop(1, Colors.Blue)]);
        var bitmap = new RenderTargetBitmap(new PixelSize(8, 8));
        using (var into = bitmap.CreateDrawingContext()) into.DrawRectangle(Brushes.Lime, null, new Rect(0, 0, 8, 8));
        void Expect(bool isRight, string what) { if (!isRight) seen.Add(what); }

        var operation = new Operation(new Rect(0, 0, 100, 100), context =>
        {
            after = context;
            var start = context.CurrentTransform;
            context.FillRectangle(red, new Rect(0, 0, 20, 20));
            using (context.PushPreTransform(Matrix.CreateTranslation(20, 0)))
            {
                Expect(context.CurrentTransform == Matrix.CreateTranslation(20, 0) * start, $"the transform is {context.CurrentTransform}");
                context.DrawRectangle(gradient, new ImmutablePen(lime, 4, lineCap: PenLineCap.Round), new Rect(5, 2, 10, 16));
            }
            Expect(context.CurrentTransform == start, $"the transform is {context.CurrentTransform} afterwards");
            using (context.PushClip(new Rect(40, 0, 10, 20))) context.DrawEllipse(blue, null, new Point(50, 10), 10, 10);
            using (context.PushOpacity(0.5, new Rect(60, 0, 20, 20))) context.FillRectangle(red, new Rect(60, 0, 20, 20));
            context.DrawLine(new ImmutablePen(red, 6), new Point(80, 10), new Point(100, 10));
            context.DrawBitmap(bitmap, new Rect(0, 20, 20, 20));
            var outer = context.PushClip(new Rect(0, 0, 100, 100));
            var inner = context.PushOpacityMask(blue, new Rect(0, 0, 100, 100));
            Expect(Refuses<InvalidOperationException>(outer.Dispose), "a state ends before the one above it");
            inner.Dispose();
            outer.Dispose();
            Expect(context.TryGetFeature(typeof(Operation)) is null, "a feature nobody has");
            // The tests of the headless platform of upstream, which are drawn with Skia, have the lease (`DrawingTests.Own.cs` there).
            Expect(context.TryGetFeature(typeof(ISkiaSharpApiLeaseFeature)) is null, "a renderer without Skia lends a canvas");
            context.FillRectangle(red, new Rect(20, 20, 20, 20));
            context.FillRectangle(lime, new Rect(35, 20, 5, 20));
        });
        var window = ShowDrawn(context => context.Custom(operation));
        Color At(int x, int y) => PixelAt(window, x, y);
        Assert(At(10, 10) == Colors.Red, $"A rectangle is filled: {At(10, 10)}, {operation.Failed}");
        Assert(operation.Failed is null && seen.Count == 0, $"{operation.Failed}{string.Join("; ", seen)}");
        Assert(At(30, 10) == Colors.Blue && At(24, 10) == Colors.Lime, $"A gradient and a pen under a transform: {At(30, 10)}, {At(24, 10)}");
        Assert(At(45, 10) == Colors.Blue && At(55, 10) == Colors.White, $"A clip ends with its scope: {At(45, 10)}, {At(55, 10)}");
        Assert(At(70, 10) is { R: 255, G: > 100 and < 156 } && At(90, 10) == Colors.Red, $"An opacity and a line: {At(70, 10)}, {At(90, 10)}");
        Assert(At(10, 30) == Colors.Lime, $"A bitmap is drawn: {At(10, 30)}");
        Assert(At(25, 30) == Colors.Red && At(37, 30) == Colors.Lime, $"What comes later lies above: {At(25, 30)}, {At(37, 30)}");
        Assert(Refuses<ObjectDisposedException>(() => after!.FillRectangle(red, default)), "A context is used after its operation");
        window.Close();

        using var line = new TextLayout("HHHH", Typeface.Default, 40, red);
        var run = (line.TextLines[0].TextRuns[0] as ShapedTextRun)?.GlyphRun;
        if (run?.TryCreateImmutableGlyphRunReference() is not { } reference) return;
        window = ShowDrawn(context => context.Custom(new Operation(new Rect(0, 0, 100, 100), immediate => immediate.DrawGlyphRun(blue, reference))));
        Assert(Has(window, new PixelRect(0, 0, 100, 60), Colors.Blue), "The glyphs of a run are drawn");
        window.Close();
        reference.Dispose();
    }

    private static void TestKnownColors()
    {
        // What the official packages answer.
        const string expected = """
            AliceBlue=FFF0F8FF AntiqueWhite=FFFAEBD7 Aqua=FF00FFFF Aquamarine=FF7FFFD4 Azure=FFF0FFFF Beige=FFF5F5DC Bisque=FFFFE4C4 Black=FF000000
            BlanchedAlmond=FFFFEBCD Blue=FF0000FF BlueViolet=FF8A2BE2 Brown=FFA52A2A BurlyWood=FFDEB887 CadetBlue=FF5F9EA0 Chartreuse=FF7FFF00 Chocolate=FFD2691E
            Coral=FFFF7F50 CornflowerBlue=FF6495ED Cornsilk=FFFFF8DC Crimson=FFDC143C Cyan=FF00FFFF DarkBlue=FF00008B DarkCyan=FF008B8B DarkGoldenrod=FFB8860B
            DarkGray=FFA9A9A9 DarkGreen=FF006400 DarkKhaki=FFBDB76B DarkMagenta=FF8B008B DarkOliveGreen=FF556B2F DarkOrange=FFFF8C00 DarkOrchid=FF9932CC
            DarkRed=FF8B0000 DarkSalmon=FFE9967A DarkSeaGreen=FF8FBC8F DarkSlateBlue=FF483D8B DarkSlateGray=FF2F4F4F DarkTurquoise=FF00CED1 DarkViolet=FF9400D3
            DeepPink=FFFF1493 DeepSkyBlue=FF00BFFF DimGray=FF696969 DodgerBlue=FF1E90FF Firebrick=FFB22222 FloralWhite=FFFFFAF0 ForestGreen=FF228B22
            Fuchsia=FFFF00FF Gainsboro=FFDCDCDC GhostWhite=FFF8F8FF Gold=FFFFD700 Goldenrod=FFDAA520 Gray=FF808080 Green=FF008000 GreenYellow=FFADFF2F
            Honeydew=FFF0FFF0 HotPink=FFFF69B4 IndianRed=FFCD5C5C Indigo=FF4B0082 Ivory=FFFFFFF0 Khaki=FFF0E68C Lavender=FFE6E6FA LavenderBlush=FFFFF0F5
            LawnGreen=FF7CFC00 LemonChiffon=FFFFFACD LightBlue=FFADD8E6 LightCoral=FFF08080 LightCyan=FFE0FFFF LightGoldenrodYellow=FFFAFAD2 LightGray=FFD3D3D3
            LightGreen=FF90EE90 LightPink=FFFFB6C1 LightSalmon=FFFFA07A LightSeaGreen=FF20B2AA LightSkyBlue=FF87CEFA LightSlateGray=FF778899
            LightSteelBlue=FFB0C4DE LightYellow=FFFFFFE0 Lime=FF00FF00 LimeGreen=FF32CD32 Linen=FFFAF0E6 Magenta=FFFF00FF Maroon=FF800000
            MediumAquamarine=FF66CDAA MediumBlue=FF0000CD MediumOrchid=FFBA55D3 MediumPurple=FF9370DB MediumSeaGreen=FF3CB371 MediumSlateBlue=FF7B68EE
            MediumSpringGreen=FF00FA9A MediumTurquoise=FF48D1CC MediumVioletRed=FFC71585 MidnightBlue=FF191970 MintCream=FFF5FFFA MistyRose=FFFFE4E1
            Moccasin=FFFFE4B5 NavajoWhite=FFFFDEAD Navy=FF000080 OldLace=FFFDF5E6 Olive=FF808000 OliveDrab=FF6B8E23 Orange=FFFFA500 OrangeRed=FFFF4500
            Orchid=FFDA70D6 PaleGoldenrod=FFEEE8AA PaleGreen=FF98FB98 PaleTurquoise=FFAFEEEE PaleVioletRed=FFDB7093 PapayaWhip=FFFFEFD5 PeachPuff=FFFFDAB9
            Peru=FFCD853F Pink=FFFFC0CB Plum=FFDDA0DD PowderBlue=FFB0E0E6 Purple=FF800080 Red=FFFF0000 RosyBrown=FFBC8F8F RoyalBlue=FF4169E1 SaddleBrown=FF8B4513
            Salmon=FFFA8072 SandyBrown=FFF4A460 SeaGreen=FF2E8B57 SeaShell=FFFFF5EE Sienna=FFA0522D Silver=FFC0C0C0 SkyBlue=FF87CEEB SlateBlue=FF6A5ACD
            SlateGray=FF708090 Snow=FFFFFAFA SpringGreen=FF00FF7F SteelBlue=FF4682B4 Tan=FFD2B48C Teal=FF008080 Thistle=FFD8BFD8 Tomato=FFFF6347
            Transparent=00FFFFFF Turquoise=FF40E0D0 Violet=FFEE82EE Wheat=FFF5DEB3 White=FFFFFFFF WhiteSmoke=FFF5F5F5 Yellow=FFFFFF00 YellowGreen=FF9ACD32
            """;
        string wanted = expected.ReplaceLineEndings(" ");
        Assert(ColorTrace.Values() == wanted, $"The colors: {ColorTrace.Values()}");
        Assert(ColorTrace.OfBrushes() == wanted, $"The brushes: {ColorTrace.OfBrushes()}");
        Assert(ColorTrace.Others() == "Cyan:Aqua Magenta:Fuchsia", $"The names: {ColorTrace.Others()}");
    }
}
