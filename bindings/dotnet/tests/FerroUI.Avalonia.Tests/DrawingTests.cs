using System;
using System.Collections.Generic;
using System.Globalization;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Media.Immutable;
using Avalonia.Media.TextFormatting;
using Avalonia.Platform;
using Avalonia.Rendering.SceneGraph;
using Avalonia.Skia;
using FerroUI.Avalonia.Interop;
using SkiaSharp;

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
}
