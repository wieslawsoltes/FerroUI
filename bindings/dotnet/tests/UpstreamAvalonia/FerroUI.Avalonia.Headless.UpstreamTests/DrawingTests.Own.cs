using System;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Media;
using Avalonia.Media.Immutable;
using Avalonia.Platform;
using Avalonia.Rendering.SceneGraph;
using Avalonia.Skia;
using SkiaSharp;

namespace Avalonia.Headless.UnitTests;

/// <summary>A renderer of FerroUI with Skia lends its canvas to an operation of an application, between the calls of the context around it.</summary>
public sealed class DrawingTests
{
    [AvaloniaFact]
    public unsafe void The_Canvas_Of_Skia_Is_Lent_Once_At_A_Time()
    {
        ImmutableSolidColorBrush red = new(Colors.Red), lime = new(Colors.Lime);
        Exception? failed = null;
        bool isLent = false;
        var operation = new Operation(new Rect(0, 0, 100, 100), context =>
        {
            context.FillRectangle(red, new Rect(20, 20, 20, 20));
            var feature = Assert.IsAssignableFrom<ISkiaSharpApiLeaseFeature>(context.TryGetFeature(typeof(ISkiaSharpApiLeaseFeature)));
            using (var lease = feature.Lease())
            {
                Assert.Throws<InvalidOperationException>(() => context.FillRectangle(red, default));
                Assert.Throws<InvalidOperationException>(() => feature.Lease());
                using var paint = new SKPaint { Color = SKColors.Blue };
                lease.SkCanvas.Translate(10, 0);
                lease.SkCanvas.DrawRect(20, 20, 10, 20, paint);
            }
            context.FillRectangle(lime, new Rect(35, 20, 5, 20));
            isLent = true;
        }, error => failed = error);
        var window = new Window { Width = 100, Height = 100, Background = Brushes.White, Content = new Drawn(operation) };
        window.Show();
        using (var frame = window.CaptureRenderedFrame()!)
        using (var pixels = frame.Lock())
        {
            uint At(int x, int y) => *(uint*)((byte*)pixels.Address + y * pixels.RowBytes + x * 4);
            uint first = At(25, 30), lent = At(32, 30), last = At(37, 30);
            Assert.Null(failed);
            Assert.True(isLent);
            bool isRgba = pixels.Format == PixelFormats.Rgba8888;
            Assert.Equal((isRgba ? 0xff0000ffu : 0xffff0000u, isRgba ? 0xffff0000u : 0xff0000ffu, 0xff00ff00u), (first, lent, last));
        }
        window.Close();
    }

    private sealed class Drawn(ICustomDrawOperation operation) : Control
    {
        public override void Render(DrawingContext context) => context.Custom(operation);
    }

    private sealed class Operation(Rect bounds, Action<ImmediateDrawingContext> draw, Action<Exception> fails) : ICustomDrawOperation
    {
        public Rect Bounds => bounds;
        public bool HitTest(Point point) => bounds.Contains(point);
        public bool Equals(ICustomDrawOperation? other) => ReferenceEquals(this, other);
        public void Dispose() { }
        public void Render(ImmediateDrawingContext context)
        {
            try { draw(context); }
            catch (Exception error) { fails(error); }
        }
    }
}
