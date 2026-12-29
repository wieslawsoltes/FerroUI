using System;
using System.Globalization;
using System.Linq;
using System.Threading;
using FerroUI;
using FerroUI.Animation;
using FerroUI.Controls;
using FerroUI.Headless;
using FerroUI.Media;
using FerroUI.Media.Imaging;
using FerroUI.Media.TextFormatting;
using FerroUI.Platform;
using FerroUI.Styling;
using FerroUI.Threading;

namespace FerroUI.DotNet.Budgets;

/// <summary>What an application does with text, glyphs, bitmaps, brushes, drawings and animations. Shapes have no cases here: the headless platform of
/// the official packages has none of its own, it takes the bounds for them.</summary>
internal static partial class Operations
{
    private const string Sentence = "The quick brown fox jumps over the lazy dog, and then it sleeps for a while in the sun. ";
    private static readonly Typeface s_typeface = new("fonts:Inter#Inter");

    /// <summary>Texts of which none was formatted in the round before.</summary>
    private static string[] Texts(int n) => Enumerable.Range(s_value, n).Select(static i => "Item " + i).ToArray();

    private static TextLayout Lines(int sentences) => new(string.Concat(Enumerable.Repeat(Sentence, sentences)), s_typeface, 12, Brushes.Black, textWrapping: TextWrapping.Wrap, maxWidth: 300);

    private static Case OfTexts(int n, Action<string> run)
    {
        string[] texts = [];
        return new(() => { foreach (string text in texts) run(text); }, static () => { }) { Before = () => { s_value += n; texts = Texts(n); } };
    }

    /// <summary>A control that draws itself, <paramref name="n"/> things each time.</summary>
    private sealed class Drawn(int n, Action<DrawingContext, int> draw) : Control
    {
        public override void Render(DrawingContext context) { for (int i = 0; i < n; i++) draw(context, i); }
    }

    /// <summary>A frame in which a control draws all it shows again.</summary>
    private static Case Drawing(int n, Action<DrawingContext, int> draw)
    {
        var control = new Drawn(n, draw) { Width = 700, Height = 500 };
        var (window, _) = Show([control]);
        return new(() => { control.InvalidateVisual(); Frame(); }, Close(window));
    }

    private static Case Bitmaps(int n, int size) => new(() =>
    {
        for (int i = 0; i < n; i++) using (var made = new WriteableBitmap(new PixelSize(size, size), new Vector(96, 96), PixelFormat.Bgra8888, AlphaFormat.Premul)) s_sink += made.PixelSize.Width;
    }, static () => { });

    private static void Frame()
    {
        Dispatcher.UIThread.RunJobs();
        FerroHeadlessPlatform.ForceRenderTimerTick();
    }

    /// <summary>Lets the clock go on, which FerroUI reads in milliseconds: a frame at the time of the one before has nothing to move.</summary>
    private static void Wait() { for (long at = Environment.TickCount64; Environment.TickCount64 - at < 2;) Thread.SpinWait(20); }

    /// <summary>A frame of a window whose borders are all in an animation that ends long after it was measured.</summary>
    private static Case Animating(int n, Action<Border, CancellationToken> start)
    {
        var borders = Borders(n);
        // The official packages play a frame only where the one before had something to draw, or once their timer comes: the mark is drawn anew for each.
        var mark = new Border { Background = Brushes.Red, Opacity = 0.5 };
        var (window, _) = Show([.. borders, mark]);
        var end = new CancellationTokenSource();
        foreach (var border in borders) start(border, end.Token);
        Frame();
        return new(Frame, () => { end.Cancel(); Close(window)(); }) { Before = () => { Wait(); mark.Opacity = 1.5 - mark.Opacity; } };
    }

    private static readonly Operation[] s_media =
    [
        new("text: a line that is formatted", static n => OfTexts(n, static text => s_sink += new FormattedText(text, CultureInfo.InvariantCulture, FlowDirection.LeftToRight, s_typeface, 12, Brushes.Black).Width)),
        new("text: a line that is laid out", static n => OfTexts(n, static text => { using var layout = new TextLayout(text, s_typeface, 12, Brushes.Black); s_sink += layout.Width; })),
        new("text: a line that is too long and ends with an ellipsis", static n => OfTexts(n, static text =>
        {
            using var layout = new TextLayout(text, s_typeface, 12, Brushes.Black, textTrimming: TextTrimming.CharacterEllipsis, maxWidth: 30);
            s_sink += layout.Width;
        })),
        new("text: a character of a page that wraps", static n => new Case(() => { using var layout = Lines(n / 10); s_sink += layout.Height; }, static () => { }), Sentence.Length / 10d),
        new("text: the character at a point", static n =>
        {
            var layout = Lines(10);
            return new Case(() => { for (int i = 0; i < n; i++) s_sink += layout.HitTestPoint(new Point(i % 300, i % 100)).TextPosition; }, layout.Dispose);
        }),
        new("text: the place of a character", static n =>
        {
            var layout = Lines(10);
            return new Case(() => { for (int i = 0; i < n; i++) s_sink += layout.HitTestTextPosition(i % 800).X; }, layout.Dispose);
        }),
        new("text: a text block that gets another one, and is laid out", static n =>
        {
            var blocks = Enumerable.Range(0, n).Select(static _ => new TextBlock { FontFamily = s_typeface.FontFamily }).ToArray();
            var (window, _) = Show(blocks);
            string[] texts = [];
            return new(() => { for (int i = 0; i < n; i++) blocks[i].Text = texts[i]; window.UpdateLayout(); }, Close(window)) { Before = () => { s_value += n; texts = Texts(n); } };
        }),
        new("glyphs: that of a character", static n =>
        {
            var map = s_typeface.GlyphTypeface.CharacterToGlyphMap;
            return new Case(() => { for (int i = 0; i < n; i++) s_sink += map[' ' + i % 90]; }, static () => { });
        }),
        new("glyphs: the advance of one", static n =>
        {
            var typeface = s_typeface.GlyphTypeface;
            return new Case(() => { for (int i = 0; i < n; i++) if (typeface.TryGetHorizontalGlyphAdvance((ushort)(1 + i % 90), out ushort advance)) s_sink += advance; }, static () => { });
        }),
        new("glyphs: a run of ten", static n =>
        {
            var typeface = s_typeface.GlyphTypeface;
            ushort[] glyphs = [.. "ten glyphs".Select(c => typeface.CharacterToGlyphMap[c])];
            return new Case(() => { for (int i = 0; i < n; i++) { using var run = new GlyphRun(typeface, 12, "ten glyphs".AsMemory(), glyphs); s_sink += run.Bounds.Width; } }, static () => { });
        }),
        new("bitmap: one that is made and given back", static n => new Case(() =>
        {
            for (int i = 0; i < n; i++) using (var made = new WriteableBitmap(new PixelSize(16, 16), new Vector(96, 96), PixelFormat.Bgra8888, AlphaFormat.Premul)) s_sink += made.PixelSize.Width;
        }, static () => { })),
        new("bitmap: one of 16 x 16 with Skia, made and given back", static n => Bitmaps(n, 16)) { IsDrawn = true },
        new("bitmap: one of 256 x 256 with Skia, made and given back", static n => Bitmaps(n, 256)) { IsDrawn = true },
        new("bitmap: its pixels, held and given back", static n =>
        {
            var bitmap = new WriteableBitmap(new PixelSize(16, 16), new Vector(96, 96), PixelFormat.Bgra8888, AlphaFormat.Premul);
            return new Case(() => { for (int i = 0; i < n; i++) using (var held = bitmap.Lock()) s_sink += held.RowBytes; }, bitmap.Dispose);
        }),
        new("brush: a new one", static n =>
        {
            var made = new SolidColorBrush[n];
            return new Case(() => { for (int i = 0; i < n; i++) made[i] = new SolidColorBrush(Colors.Red); }, () => Array.Clear(made));
        }),
        new("brush: another color for all who paint with it", static n => InWindow(n, static (_, _, borders) =>
        {
            var brush = new SolidColorBrush(Colors.Red);
            foreach (var border in borders) border.Background = brush;
            Frame();
            return () => { s_value++; brush.Color = Color.FromUInt32(0xff000000 | (uint)s_value); };
        })),
        new("draw: a rectangle", static n => Drawing(n, static (context, i) => context.DrawRectangle(Brushes.Red, null, new Rect(i % 700, i % 500, 10, 5)))),
        new("draw: a line", static n =>
        {
            var pen = new Pen(Brushes.Red, 2);
            return Drawing(n, (context, i) => context.DrawLine(pen, new Point(i % 700, 0), new Point(i % 500, 500)));
        }),
        new("draw: a formatted text", static n =>
        {
            var text = new FormattedText("A label", CultureInfo.InvariantCulture, FlowDirection.LeftToRight, s_typeface, 12, Brushes.Black);
            return Drawing(n, (context, i) => context.DrawText(text, new Point(i % 700, i % 500)));
        }),
        new("draw: a transform for one rectangle", static n => Drawing(n, static (context, i) =>
        {
            using (context.PushTransform(Matrix.CreateTranslation(i % 700, i % 500))) context.DrawRectangle(Brushes.Red, null, new Rect(0, 0, 10, 5));
        })),
        new("animate: a frame of a transition", static n => Animating(n, static (border, _) =>
        {
            border.Transitions = [new DoubleTransition { Property = Visual.OpacityProperty, Duration = TimeSpan.FromMinutes(5) }];
            border.Opacity = 0;
        })),
        new("animate: a frame of an animation with key frames", static n => Animating(n, static (border, end) => new FerroUI.Animation.Animation
        {
            Duration = TimeSpan.FromMinutes(5),
            IterationCount = IterationCount.Infinite,
            Children =
            {
                new KeyFrame { Cue = new Cue(0), Setters = { new Setter(Visual.OpacityProperty, 0.5d) } },
                new KeyFrame { Cue = new Cue(1), Setters = { new Setter(Visual.OpacityProperty, 1d) } },
            },
        }.RunAsync(border, end))),
        new("animate: a transition that starts", static n =>
        {
            var borders = Borders(n);
            foreach (var border in borders) border.Transitions = [new DoubleTransition { Property = Visual.OpacityProperty, Duration = TimeSpan.FromMinutes(5) }];
            var (window, _) = Show(borders);
            return new(() => { s_value++; foreach (var border in borders) border.Opacity = s_value & 1; }, Close(window)) { Before = static () => { Wait(); Frame(); } };
        }),
    ];
}
