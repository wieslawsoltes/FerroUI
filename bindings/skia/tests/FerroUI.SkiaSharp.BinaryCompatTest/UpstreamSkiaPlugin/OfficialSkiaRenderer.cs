using System;
using SkiaSharp;

namespace UpstreamSkiaPlugin;

/// <summary>
/// Precompiled strictly against official NuGet SkiaSharp 3.119.4 (PKT=0738eb9f132ed756).
/// Loaded and executed unmodified on FerroUI.SkiaSharp without recompilation.
/// </summary>
public static class OfficialSkiaRenderer
{
    public static (byte[] PngBytes, uint CenterArgb, uint GradientRightArgb, float TextWidth) RenderBanner()
    {
        using var surface = SKSurface.Create(new SKImageInfo(240, 120, SKColorType.Rgba8888, SKAlphaType.Premul))
            ?? throw new InvalidOperationException("SKSurface.Create returned null");
        var canvas = surface.Canvas;
        canvas.Clear(new SKColor(15, 25, 35, 255));

        using (var gradPaint = new SKPaint { IsAntialias = true, Style = SKPaintStyle.Fill })
        using (var shader = SKShader.CreateLinearGradient(
            new SKPoint(0, 0), new SKPoint(240, 0),
            new[] { new SKColor(20, 60, 220, 255), new SKColor(240, 180, 20, 255) },
            SKShaderTileMode.Clamp))
        {
            gradPaint.Shader = shader;
            canvas.DrawRect(0, 0, 240, 40, gradPaint);
        }

        using (var rectPaint = new SKPaint { IsAntialias = false, Style = SKPaintStyle.Fill, Color = new SKColor(220, 50, 90, 255) })
        {
            canvas.DrawRect(80, 50, 80, 50, rectPaint);
        }

        using var path = new SKPath();
        path.MoveTo(10, 110);
        path.LineTo(120, 102);
        path.LineTo(230, 110);
        using (var linePaint = new SKPaint { IsAntialias = true, Style = SKPaintStyle.Stroke, StrokeWidth = 3f, Color = SKColors.White })
        {
            canvas.DrawPath(path, linePaint);
        }

        using var font = new SKFont(SKTypeface.Default, 18f);
        float tw = font.MeasureText("Binary Compat");

        using var pm = surface.PeekPixels() ?? throw new InvalidOperationException("PeekPixels failed");
        var center = pm.GetPixelColor(120, 75);
        var gradRight = pm.GetPixelColor(230, 20);

        using var img = surface.Snapshot();
        using var data = img.Encode(SKEncodedImageFormat.Png, 100);
        return (data.ToArray(), (uint)center, (uint)gradRight, tw);
    }
}
