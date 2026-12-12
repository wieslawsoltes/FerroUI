using System;
using System.IO;
using System.Runtime.InteropServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Media;
using Avalonia.Platform;
using Avalonia.Rendering.SceneGraph;
using Avalonia.Skia;
using Avalonia.Skia.Helpers;
using FerroUI.Avalonia.Interop;
using FerroUI.SkiaSharp.Interop;
using SkiaSharp;

internal static class Program
{
    private static int s_passed;
    private static int s_failed;

    private static void RunTest(string name, Action body)
    {
        try
        {
            body();
            s_passed++;
            Console.WriteLine($"  [PASS] {name}");
        }
        catch (Exception ex)
        {
            s_failed++;
            Console.Error.WriteLine($"  [FAIL] {name}: {ex}");
        }
    }

    private static void Assert(bool cond, string msg)
    {
        if (!cond) throw new Exception($"Assertion failed: {msg}");
    }

    private static void AssertColorClose(SKColor actual, SKColor expected, int tol, string label)
    {
        if (Math.Abs(actual.Red - expected.Red) > tol ||
            Math.Abs(actual.Green - expected.Green) > tol ||
            Math.Abs(actual.Blue - expected.Blue) > tol ||
            Math.Abs(actual.Alpha - expected.Alpha) > tol)
        {
            throw new Exception($"{label}: expected RGBA({expected.Red},{expected.Green},{expected.Blue},{expected.Alpha}) +/-{tol}, got RGBA({actual.Red},{actual.Green},{actual.Blue},{actual.Alpha})");
        }
    }

    private sealed class SkiaVerificationDrawOp : ICustomDrawOperation
    {
        public Rect Bounds { get; }
        public int RenderCalls { get; private set; }
        public bool LeaseAcquired { get; private set; }
        public ulong RingFlushesBefore { get; private set; }
        public ulong RingFlushesAfter { get; private set; }

        public SkiaVerificationDrawOp(Rect bounds) => Bounds = bounds;

        public void Dispose() { }
        public bool Equals(ICustomDrawOperation? other) => ReferenceEquals(this, other);
        public bool HitTest(Point p) => Bounds.Contains(p);

        public void Render(ImmediateDrawingContext context)
        {
            RenderCalls++;
            var leaseFeature = context.TryGetFeature<ISkiaSharpApiLeaseFeature>();
            if (leaseFeature == null) return;

            using var lease = leaseFeature.Lease();
            var canvas = lease.SkCanvas;
            if (canvas == null) return;
            LeaseAcquired = true;

            var ring = FerroSkiaRing.Current;
            RingFlushesBefore = ring.TotalFlushes;

            // 1. Solid red rectangle at (10,10)-(110,110) via inline POD (0 native paint objects!)
            using var paint = new SKPaint { IsAntialias = false, Style = SKPaintStyle.Fill, Color = new SKColor(255, 20, 40, 255) };
            canvas.DrawRect(10, 10, 100, 100, paint);

            // 2. Solid green circle centered at (180, 60) radius 40
            paint.Color = new SKColor(10, 230, 60, 255);
            canvas.DrawCircle(180, 60, 40, paint);

            // 3. Linear gradient bar at (10, 130)-(230, 190) (blue -> yellow)
            using (var gradPaint = new SKPaint { IsAntialias = true, Style = SKPaintStyle.Fill })
            using (var shader = SKShader.CreateLinearGradient(
                new SKPoint(10, 160),
                new SKPoint(230, 160),
                new[] { new SKColor(0, 0, 255, 255), new SKColor(255, 255, 0, 255) },
                SKShaderTileMode.Clamp))
            {
                gradPaint.Shader = shader;
                canvas.DrawRect(10, 130, 220, 60, gradPaint);
            }

            // 4. Polyline sparkline at y=215 across x=20..220 (stroke width 6, opaque white)
            using (var linePaint = new SKPaint
            {
                IsAntialias = false,
                Style = SKPaintStyle.Stroke,
                StrokeWidth = 6f,
                Color = new SKColor(255, 255, 255, 255)
            })
            {
                using var poly = new SKPath();
                poly.MoveTo(20, 215);
                poly.LineTo(120, 215);
                poly.LineTo(220, 215);
                canvas.DrawPath(poly, linePaint);
            }

            // 5. Transform + Clip check: clipped cyan square inside (250, 20, 50, 50)
            canvas.Save();
            canvas.ClipRect(new SKRect(250, 20, 300, 70));
            canvas.Translate(240, 10);
            paint.Color = new SKColor(0, 240, 250, 255);
            canvas.DrawRect(0, 0, 100, 100, paint);
            canvas.Restore();

            RingFlushesAfter = ring.TotalFlushes;
        }
    }

    private sealed class CustomSkiaChartControl : Control
    {
        public SkiaVerificationDrawOp? LastOp { get; private set; }

        public override void Render(DrawingContext context)
        {
            base.Render(context);
            LastOp = new SkiaVerificationDrawOp(new Rect(0, 0, 320, 240));
            context.Custom(LastOp);
        }
    }

    private static unsafe int Main()
    {
        Console.WriteLine("=== FerroUI.SkiaSharp Comprehensive Test Suite ===");
        Console.WriteLine($"SkiaSharp Assembly: {typeof(SKCanvas).Assembly.FullName}");

        // 1. Assembly Identity Check (exact official SkiaSharp 3.119.4 strong name)
        RunTest("AssemblyIdentity_MatchesOfficialSkiaSharp3119", () =>
        {
            var asmName = typeof(SKCanvas).Assembly.GetName();
            Assert(asmName.Name == "SkiaSharp", $"Name={asmName.Name}");
            Assert(asmName.Version == new Version(3, 119, 0, 0), $"Version={asmName.Version}");
            var pkt = Convert.ToHexString(asmName.GetPublicKeyToken()!).ToLowerInvariant();
            Assert(pkt == "0738eb9f132ed756", $"PKT={pkt}");
        });

        // 2. Math, Color, Matrix, Rect
        RunTest("MathAndColor_StructsAndMatrix", () =>
        {
            var c = SKColor.Parse("#FF336699");
            Assert(c.Alpha == 0xFF && c.Red == 0x33 && c.Green == 0x66 && c.Blue == 0x99, $"Parsed={c}");
            var c2 = c.WithAlpha(128);
            Assert(c2.Alpha == 128 && c2.Red == 0x33, "WithAlpha");

            var m = SKMatrix.CreateTranslation(10, 20);
            var pt = m.MapPoint(new SKPoint(5, 7));
            Assert(MathF.Abs(pt.X - 15) < 0.001f && MathF.Abs(pt.Y - 27) < 0.001f, $"MapPoint={pt}");

            var s = SKMatrix.CreateScale(2, 3);
            var combined = m.PreConcat(s);
            var pt2 = combined.MapPoint(new SKPoint(4, 5));
            Assert(MathF.Abs(pt2.X - 18) < 0.001f && MathF.Abs(pt2.Y - 35) < 0.001f, $"PreConcat={pt2}");

            var r = new SKRect(10, 20, 50, 80);
            Assert(r.Width == 40 && r.Height == 60 && r.Contains(25, 40) && !r.Contains(5, 40), "SKRect");
        });

        // 3. SKSurface + Shared-Memory FerroSkiaRing drawing + zero-copy PeekPixels
        RunTest("SurfaceAndRing_BatchDrawsAndZeroCopyPeekPixels", () =>
        {
            using var surface = SKSurface.Create(new SKImageInfo(200, 150, SKColorType.Rgba8888, SKAlphaType.Premul));
            Assert(surface != null, "SKSurface.Create returned null");
            var canvas = surface!.Canvas;
            var ring = FerroSkiaRing.Current;
            ulong flushesBefore = ring.TotalFlushes;

            canvas.Clear(new SKColor(10, 20, 30, 255));
            using var paint = new SKPaint { Style = SKPaintStyle.Fill, IsAntialias = false, Color = new SKColor(220, 40, 80, 255) };
            canvas.DrawRect(20, 20, 60, 60, paint);
            paint.Color = new SKColor(40, 200, 90, 255);
            canvas.DrawCircle(140, 75, 30, paint);
            canvas.Save();
            canvas.Translate(10, 100);
            paint.Color = new SKColor(50, 90, 240, 255);
            canvas.DrawRoundRect(0, 0, 80, 30, 8, 8, paint);
            canvas.Restore();

            // Zero flushes should have occurred during pure ring recording!
            ulong flushesMid = ring.TotalFlushes;
            Assert(flushesMid == flushesBefore, $"Expected 0 flushes during batching, got {flushesMid - flushesBefore}");

            // PeekPixels auto-flushes ring once and returns zero-copy pointer!
            using var pixmap = surface.PeekPixels();
            Assert(pixmap != null && pixmap.GetPixels() != IntPtr.Zero, "PeekPixels failed");
            Assert(ring.TotalFlushes == flushesBefore + 1, $"Expected exactly 1 flush on PeekPixels, got {ring.TotalFlushes - flushesBefore}");

            AssertColorClose(pixmap!.GetPixelColor(5, 5), new SKColor(10, 20, 30, 255), 0, "bg");
            AssertColorClose(pixmap.GetPixelColor(50, 50), new SKColor(220, 40, 80, 255), 0, "rect");
            AssertColorClose(pixmap.GetPixelColor(140, 75), new SKColor(40, 200, 90, 255), 1, "circle");
            AssertColorClose(pixmap.GetPixelColor(50, 115), new SKColor(50, 90, 240, 255), 1, "roundrect");
        });

        // 4. Shaders (Linear/Radial/Sweep), ColorFilter, ImageFilter, MaskFilter, PathEffect
        RunTest("ShadersAndFilters_GradientBlurDashBlend", () =>
        {
            using var surface = SKSurface.Create(new SKImageInfo(200, 100, SKColorType.Rgba8888, SKAlphaType.Premul))!;
            var canvas = surface.Canvas;
            canvas.Clear(SKColors.Black);

            using (var paint = new SKPaint { IsAntialias = true })
            using (var grad = SKShader.CreateLinearGradient(
                new SKPoint(0, 0), new SKPoint(200, 0),
                new[] { SKColors.Red, SKColors.Blue }, SKShaderTileMode.Clamp))
            {
                paint.Shader = grad;
                canvas.DrawRect(0, 0, 200, 50, paint);
            }

            using (var paint = new SKPaint
            {
                Style = SKPaintStyle.Stroke,
                StrokeWidth = 6,
                Color = SKColors.Lime,
                PathEffect = SKPathEffect.CreateDash(new[] { 12f, 6f }, 0f),
                ImageFilter = SKImageFilter.CreateBlur(1.5f, 1.5f),
                ColorFilter = SKColorFilter.CreateBlendMode(new SKColor(255, 255, 0, 255), SKBlendMode.SrcIn),
            })
            {
                canvas.DrawLine(10, 75, 190, 75, paint);
            }

            using var pm = surface.PeekPixels()!;
            var left = pm.GetPixelColor(5, 25);
            var right = pm.GetPixelColor(195, 25);
            Assert(left.Red > 220 && left.Blue < 35, $"Gradient left={left}");
            Assert(right.Blue > 220 && right.Red < 35, $"Gradient right={right}");
            var dashed = pm.GetPixelColor(16, 75);
            Assert(dashed.Red > 100 && dashed.Green > 100, $"Filtered dashed stroke={dashed}");
        });

        // 5. SKPath batching, polyline fast path, SVG round-trip, boolean Op
        RunTest("SKPath_BatchingSvgAndBooleanOps", () =>
        {
            using var p1 = new SKPath();
            p1.AddRect(new SKRect(0, 0, 60, 60));
            using var p2 = new SKPath();
            p2.AddRect(new SKRect(30, 30, 90, 90));

            using var union = p1.Op(p2, SKPathOp.Union);
            Assert(union != null, "Union returned null");
            Assert(union!.Contains(10, 10) && union.Contains(45, 45) && union.Contains(80, 80) && !union.Contains(10, 80), "Union contains");

            string svg = p1.ToSvgPathData();
            Assert(!string.IsNullOrWhiteSpace(svg), "ToSvgPathData empty");
            using var parsed = SKPath.ParseSvgPathData(svg);
            Assert(parsed != null && parsed.Contains(30, 30), "ParseSvgPathData round-trip");

            // Polyline streaming fast path test
            using var surface = SKSurface.Create(new SKImageInfo(120, 60, SKColorType.Rgba8888, SKAlphaType.Premul))!;
            surface.Canvas.Clear(SKColors.Black);
            using var poly = new SKPath();
            poly.MoveTo(10, 30);
            for (int x = 20; x <= 110; x += 10) poly.LineTo(x, 30);
            using var stroke = new SKPaint { Style = SKPaintStyle.Stroke, StrokeWidth = 4, Color = SKColors.Yellow };
            surface.Canvas.DrawPath(poly, stroke);
            using var pm = surface.PeekPixels()!;
            AssertColorClose(pm.GetPixelColor(60, 30), SKColors.Yellow, 5, "polyline center");
        });

        // 6. SKBitmap zero-copy + SKImage PNG/JPEG encode & decode round-trip
        RunTest("BitmapAndImage_ZeroCopyAndPngJpegRoundTrip", () =>
        {
            using var bmp = new SKBitmap(64, 64, SKColorType.Rgba8888, SKAlphaType.Premul);
            bmp.Erase(new SKColor(12, 180, 240, 255));
            bmp.SetPixel(10, 10, new SKColor(250, 30, 40, 255));
            AssertColorClose(bmp.GetPixel(10, 10), new SKColor(250, 30, 40, 255), 0, "SetPixel");
            AssertColorClose(bmp.GetPixel(40, 40), new SKColor(12, 180, 240, 255), 0, "Erase");

            using var img = SKImage.FromBitmap(bmp);
            Assert(img != null && img.Width == 64 && img.Height == 64, "FromBitmap");

            using var pngData = img!.Encode(SKEncodedImageFormat.Png, 100);
            Assert(pngData != null && pngData.Size > 32, "PNG encode");
            using var decodedPng = SKImage.FromEncodedData(pngData!);
            Assert(decodedPng != null && decodedPng.Width == 64 && decodedPng.Height == 64, "PNG decode");

            using var checkSurf = SKSurface.Create(new SKImageInfo(64, 64, SKColorType.Rgba8888, SKAlphaType.Premul))!;
            checkSurf.Canvas.DrawImage(decodedPng!, 0, 0);
            using var pm = checkSurf.PeekPixels()!;
            AssertColorClose(pm.GetPixelColor(10, 10), new SKColor(250, 30, 40, 255), 1, "PNG pixel (10,10)");
            AssertColorClose(pm.GetPixelColor(40, 40), new SKColor(12, 180, 240, 255), 1, "PNG pixel (40,40)");

            using var jpgData = img.Encode(SKEncodedImageFormat.Jpeg, 90);
            Assert(jpgData != null && jpgData.Size > 32, "JPEG encode");
            using var decodedJpg = SKImage.FromEncodedData(jpgData!);
            Assert(decodedJpg != null && decodedJpg.Width == 64 && decodedJpg.Height == 64, "JPEG decode");
        });

        // 7. SKTypeface, SKFont, SKTextBlob, DrawText
        RunTest("Typography_TypefaceFontTextBlobDrawText", () =>
        {
            var tf = SKTypeface.Default;
            Assert(tf != null, "SKTypeface.Default null");
            using var font = new SKFont(tf, 24f);
            float width = font.MeasureText("FerroUI Skia");
            Assert(width > 20f, $"Expected positive text width, got {width}");
            Assert(font.Metrics.Descent > 0f && font.Metrics.Ascent < 0f, "FontMetrics invalid");

            using var blob = SKTextBlob.Create("FerroUI", font);
            Assert(blob != null, "SKTextBlob.Create null");

            using var surf = SKSurface.Create(new SKImageInfo(200, 60, SKColorType.Rgba8888, SKAlphaType.Premul))!;
            surf.Canvas.Clear(SKColors.Black);
            using var paint = new SKPaint { Color = SKColors.White, IsAntialias = true };
            surf.Canvas.DrawText(blob!, 10, 40, paint);
            using var pm = surf.PeekPixels()!;
            int lit = 0;
            for (int y = 10; y < 50; y++)
                for (int x = 10; x < 180; x++)
                    if (pm.GetPixelColor(x, y).Red > 64) lit++;
            Assert(lit > 30, $"Expected >30 lit glyph pixels, got {lit}");
        });

        // 8. SKPictureRecorder + SKPicture playback + SKRegion
        RunTest("PictureRecorder_And_SKRegion", () =>
        {
            using var rec = new SKPictureRecorder();
            var rc = rec.BeginRecording(new SKRect(0, 0, 100, 100));
            using var p = new SKPaint { Color = new SKColor(255, 128, 0, 255), Style = SKPaintStyle.Fill };
            rc.DrawRect(10, 10, 80, 80, p);
            using var pic = rec.EndRecording();
            Assert(pic != null, "EndRecording null");

            using var surf = SKSurface.Create(new SKImageInfo(100, 100, SKColorType.Rgba8888, SKAlphaType.Premul))!;
            surf.Canvas.Clear(SKColors.Black);
            surf.Canvas.DrawPicture(pic!);
            using var pm = surf.PeekPixels()!;
            AssertColorClose(pm.GetPixelColor(50, 50), new SKColor(255, 128, 0, 255), 0, "Picture playback");

            using var r1 = new SKRegion(new SKRectI(0, 0, 40, 40));
            using var r2 = new SKRegion(new SKRectI(20, 20, 60, 60));
            Assert(r1.Op(r2, SKRegionOperation.Union), "Region Union");
            Assert(r1.Contains(10, 10) && r1.Contains(50, 50) && !r1.Contains(55, 5), "Region Contains");
            Assert(r1.Bounds == new SKRectI(0, 0, 60, 60), $"Region Bounds={r1.Bounds}");
        });

        // 9. Avalonia.Skia helpers + LIVE ICustomDrawOperation + ISkiaSharpApiLeaseFeature pixel verification!
        RunTest("AvaloniaSkia_LiveCustomDrawLeaseAndPixelVerification", () =>
        {
            // Verify SkiaSharpExtensions
            Assert(Colors.Red.ToSKColor() == new SKColor(255, 0, 0, 255), "ToSKColor");
            Assert(PixelFormatHelper.ResolveColorType(PixelFormat.Bgra8888) == SKColorType.Bgra8888, "ResolveColorType");

            // Boot FerroUI.Avalonia with Headless windowing + Skia renderer
            AppBuilder.Configure<Application>()
                .UseSkia()
                .UseHeadless(new AvaloniaHeadlessPlatformOptions { UseHeadlessDrawing = false })
                .SetupWithoutStarting();

            SkiaPlatform.Initialize();
            Assert(FerroNative.HasV3, "FerroNative v3 required");
            Assert(FerroSkiaNative.IsAvailable, "FerroSkiaNative must be available");
            Console.WriteLine($"    Unified Skia binding: {FerroSkiaNative.LoadedLibraryPath}");

            var customControl = new CustomSkiaChartControl { Width = 320, Height = 240 };
            var win = new Window
            {
                Width = 320,
                Height = 240,
                Background = Brushes.Black,
                Content = customControl
            };
            win.Show();
            FerroNative.Check(FerroNative.Api->WindowLayout(win.FerroHandle, 320, 240));

            FerroAvaloniaFramebufferNative fb = default;
            FerroNative.Check(FerroNative.Api->WindowRenderCapture(win.FerroHandle, &fb));

            Assert(customControl.LastOp != null, "CustomSkiaChartControl.Render did not run");
            Assert(customControl.LastOp!.RenderCalls >= 1, "ICustomDrawOperation.Render did not execute");
            Assert(customControl.LastOp.LeaseAcquired, "ISkiaSharpApiLeaseFeature.Lease() failed");
            Assert(fb.Width >= 320 && fb.Height >= 240 && fb.Data != null, $"Invalid framebuffer {fb.Width}x{fb.Height}");

            byte* fbData = fb.Data;
            int fbStride = (int)fb.Stride;

            // Helper reading RGBA8888 pixel from FerroUI headless Skia framebuffer (Skia N32 on Linux)
            SKColor ReadFb(int x, int y)
            {
                byte* px = fbData + (y * fbStride) + (x * 4);
                return new SKColor(px[0], px[1], px[2], px[3]);
            }

            // Verify EVERY custom-drawn Skia primitive hit FerroUI's live framebuffer!
            AssertColorClose(ReadFb(60, 60), new SKColor(255, 20, 40, 255), 2, "CustomDraw red rect");
            AssertColorClose(ReadFb(180, 60), new SKColor(10, 230, 60, 255), 2, "CustomDraw green circle");
            var gradLeft = ReadFb(20, 160);
            var gradRight = ReadFb(220, 160);
            Assert(gradLeft.Blue > 210 && gradLeft.Red < 40, $"CustomDraw gradient left={gradLeft}");
            Assert(gradRight.Red > 210 && gradRight.Green > 210 && gradRight.Blue < 40, $"CustomDraw gradient right={gradRight}");
            AssertColorClose(ReadFb(120, 215), new SKColor(255, 255, 255, 255), 2, "CustomDraw white polyline");
            AssertColorClose(ReadFb(275, 45), new SKColor(0, 240, 250, 255), 2, "CustomDraw clipped cyan");
            // Outside clip rect (305, 45) must NOT be cyan
            var outsideClip = ReadFb(308, 45);
            Assert(outsideClip.Green < 40 && outsideClip.Blue < 40, $"Outside clip expected dark, got {outsideClip}");
        });

        Console.WriteLine($"=== Summary: {s_passed} passed, {s_failed} failed ===");
        return s_failed == 0 ? 0 : 1;
    }
}
