using System;
using System.IO;
using System.Runtime.InteropServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Media;
using Avalonia.Media.Imaging;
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

        // 10. Round 2: Previously shadowed overloads, SKBitmap direct DrawBitmap / Resize / Copy / Formats
        RunTest("Round2_ShadowedOverloadsAndBitmapOps", () =>
        {
            // ZeroPixels flag
            using var zeroBmp = new SKBitmap(new SKImageInfo(16, 16, SKColorType.Rgba8888, SKAlphaType.Premul), SKBitmapAllocFlags.ZeroPixels);
            Assert(zeroBmp.GetPixel(8, 8) == new SKColor(0, 0, 0, 0), "ZeroPixels");

            // SetPixel + GetPixel across Rgba8888, Bgra8888, Rgb565, Alpha8, Gray8, Premul
            using var bgra = new SKBitmap(16, 16, SKColorType.Bgra8888, SKAlphaType.Premul);
            bgra.SetPixel(2, 2, new SKColor(200, 100, 50, 128));
            var readBgra = bgra.PeekPixels().GetPixelColor(2, 2);
            AssertColorClose(readBgra, new SKColor(200, 100, 50, 128), 3, "Bgra8888 premul roundtrip");

            using var rgb565 = new SKBitmap(8, 8, SKColorType.Rgb565, SKAlphaType.Opaque);
            rgb565.SetPixel(1, 1, new SKColor(255, 0, 0, 255));
            AssertColorClose(rgb565.PeekPixels().GetPixelColor(1, 1), new SKColor(255, 0, 0, 255), 8, "Rgb565");

            using var alpha8 = new SKBitmap(8, 8, SKColorType.Alpha8, SKAlphaType.Premul);
            alpha8.SetPixel(1, 1, new SKColor(0, 0, 0, 180));
            Assert(alpha8.PeekPixels().GetPixelColor(1, 1).Alpha == 180, "Alpha8");

            // SKBitmap.FromImage (previously broken by shadowed 3-arg SKImage.ReadPixels!)
            using var srcBmp = new SKBitmap(32, 32, SKColorType.Rgba8888, SKAlphaType.Premul);
            srcBmp.Erase(new SKColor(40, 160, 220, 255));
            using var srcImg = SKImage.FromBitmap(srcBmp)!;
            using var roundTripBmp = SKBitmap.FromImage(srcImg);
            Assert(roundTripBmp != null && roundTripBmp.Width == 32, "SKBitmap.FromImage");
            AssertColorClose(roundTripBmp!.GetPixel(16, 16), new SKColor(40, 160, 220, 255), 1, "FromImage pixel");

            // SKBitmap.ToShader() (previously shadowed!), SKShader.CreateBitmap(src), SKShader.CreateImage(img)
            using var bmpShader = srcBmp.ToShader();
            Assert(bmpShader != null && bmpShader.Handle != IntPtr.Zero, "SKBitmap.ToShader()");
            using var bmpShader2 = SKShader.CreateBitmap(srcBmp);
            Assert(bmpShader2 != null && bmpShader2.Handle != IntPtr.Zero, "SKShader.CreateBitmap(bmp)");
            using var imgShader = SKShader.CreateImage(srcImg);
            Assert(imgShader != null && imgShader.Handle != IntPtr.Zero, "SKShader.CreateImage(img)");

            // SKImageFilter exact-arity overloads (previously shadowed!)
            using var blur3 = SKImageFilter.CreateBlur(2f, 2f, SKShaderTileMode.Clamp);
            Assert(blur3 != null && blur3.Handle != IntPtr.Zero, "CreateBlur(3)");
            using var shadow5 = SKImageFilter.CreateDropShadow(2, 2, 1, 1, SKColors.Black);
            Assert(shadow5 != null && shadow5.Handle != IntPtr.Zero, "CreateDropShadow(5)");
            using var shadowOnly5 = SKImageFilter.CreateDropShadowOnly(2, 2, 1, 1, SKColors.Black);
            Assert(shadowOnly5 != null && shadowOnly5.Handle != IntPtr.Zero, "CreateDropShadowOnly(5)");
            using var offset2 = SKImageFilter.CreateOffset(3, 4);
            Assert(offset2 != null && offset2.Handle != IntPtr.Zero, "CreateOffset(2)");
            using var cf = SKColorFilter.CreateBlendMode(SKColors.Red, SKBlendMode.SrcIn)!;
            using var cfFilter1 = SKImageFilter.CreateColorFilter(cf);
            Assert(cfFilter1 != null && cfFilter1.Handle != IntPtr.Zero, "CreateColorFilter(1)");

            // SKBitmap.Copy, Resize, DecodeBounds, direct DrawBitmap ring ops
            using var copied = srcBmp.Copy(SKColorType.Bgra8888);
            Assert(copied != null && copied.ColorType == SKColorType.Bgra8888, "SKBitmap.Copy");
            using var resized = srcBmp.Resize(new SKSizeI(16, 16), SKSamplingOptions.Default);
            Assert(resized != null && resized.Width == 16 && resized.Height == 16, "SKBitmap.Resize");
            AssertColorClose(resized!.GetPixel(8, 8), new SKColor(40, 160, 220, 255), 2, "Resize pixel");

            using var png = srcImg.Encode(SKEncodedImageFormat.Png, 100)!;
            var boundsInfo = SKBitmap.DecodeBounds(png);
            Assert(boundsInfo.Width == 32 && boundsInfo.Height == 32, "DecodeBounds");

            using var surf = SKSurface.Create(new SKImageInfo(64, 64, SKColorType.Rgba8888, SKAlphaType.Premul))!;
            surf.Canvas.Clear(SKColors.Black);
            surf.Canvas.DrawBitmap(srcBmp, 4, 4);
            surf.Canvas.DrawBitmap(srcBmp, new SKRect(0, 0, 16, 16), new SKRect(40, 40, 60, 60));
            using var pm = surf.PeekPixels()!;
            AssertColorClose(pm.GetPixelColor(16, 16), new SKColor(40, 160, 220, 255), 1, "DrawBitmap at");
            AssertColorClose(pm.GetPixelColor(50, 50), new SKColor(40, 160, 220, 255), 1, "DrawBitmap rect");
        });

        // 11. Round 2: Paint eager sk_sp retention, Clone, FlagReuseLastPaint, SKCanvas(SKBitmap) dispose, SKNoDrawCanvas
        RunTest("Round2_PaintRetentionCloneReuseAndNoDrawCanvas", () =>
        {
            using var surf = SKSurface.Create(new SKImageInfo(100, 100, SKColorType.Rgba8888, SKAlphaType.Premul))!;
            surf.Canvas.Clear(SKColors.Black);

            // Eager native retention: dispose SKShader immediately after assigning paint.Shader!
            using var paint = new SKPaint { Style = SKPaintStyle.Fill };
            using (var s = SKShader.CreateColor(new SKColor(10, 240, 80, 255)))
            {
                paint.Shader = s;
            }
            using var cloned = paint.Clone();
            surf.Canvas.DrawRect(0, 0, 50, 50, paint);
            surf.Canvas.DrawRect(50, 0, 50, 50, cloned);

            // FlagReuseLastPaint: consecutive rects with identical inline POD
            using var solid = new SKPaint { Color = new SKColor(240, 200, 20, 255), Style = SKPaintStyle.Fill };
            for (int x = 0; x < 100; x += 10)
                surf.Canvas.DrawRect(x, 60, 8, 30, solid);

            using var pm = surf.PeekPixels()!;
            AssertColorClose(pm.GetPixelColor(25, 25), new SKColor(10, 240, 80, 255), 1, "Eager retained shader");
            AssertColorClose(pm.GetPixelColor(75, 25), new SKColor(10, 240, 80, 255), 1, "Cloned retained shader");
            AssertColorClose(pm.GetPixelColor(4, 75), new SKColor(240, 200, 20, 255), 1, "Reused POD rect 0");
            AssertColorClose(pm.GetPixelColor(94, 75), new SKColor(240, 200, 20, 255), 1, "Reused POD rect 9");

            // SKCanvas(SKBitmap) deterministic dispose flushes ring into bitmap!
            using var targetBmp = new SKBitmap(40, 40, SKColorType.Rgba8888, SKAlphaType.Premul);
            using (var bmpCanvas = new SKCanvas(targetBmp))
            {
                bmpCanvas.Clear(new SKColor(99, 11, 222, 255));
            }
            AssertColorClose(targetBmp.GetPixel(20, 20), new SKColor(99, 11, 222, 255), 1, "SKCanvas(SKBitmap) flushed on Dispose");

            // SKNoDrawCanvas constructs cleanly
            using var noDraw = new SKNoDrawCanvas(64, 64);
            noDraw.DrawRect(0, 0, 32, 32, solid);
            noDraw.Flush();
        });

        // 12. Round 2: Path v2, Canvas v2 (DrawRoundRectDifference & ClipRegion), Typography v2, Data safety
        RunTest("Round2_PathCanvasTypographyV2AndDataSafety", () =>
        {
            using var path = new SKPath { FillType = SKPathFillType.EvenOdd };
            path.AddPoly([new SKPoint(0, 0), new SKPoint(40, 0), new SKPoint(40, 40)], close: true);
            Assert(path.PointCount == 3 && path.GetPoint(1) == new SKPoint(40, 0), "AddPoly/GetPoint");
            path.Rewind();
            Assert(path.FillType == SKPathFillType.EvenOdd && path.PointCount == 0, "Rewind preserves FillType");
            path.Reset();
            Assert(path.FillType == SKPathFillType.Winding, "Reset restores Winding");

            // Promoted path mutations (QuadTo/CubicTo/Close/ArcTo/AddRoundRect(SKRoundRect))
            path.AddRect(new SKRect(0, 0, 20, 20));
            path.QuadTo(30, 10, 40, 20);
            path.CubicTo(45, 25, 50, 30, 60, 40);
            path.Close();
            path.ArcTo(new SKRect(0, 0, 50, 50), 0, 90, forceMoveTo: true);
            Assert(path.Points.Length > 4, $"Promoted path points={path.Points.Length}");

            using var rrOuter = new SKRoundRect();
            rrOuter.SetRectRadii(new SKRect(5, 5, 95, 95), [new SKPoint(4, 4), new SKPoint(12, 12), new SKPoint(20, 20), new SKPoint(8, 8)]);
            using var rrInner = new SKRoundRect(new SKRect(25, 25, 75, 75), 6, 6);
            using var rrPath = new SKPath();
            rrPath.AddRoundRect(rrOuter);
            Assert(rrPath.PointCount > 4, "AddRoundRect(SKRoundRect)");

            using var surf = SKSurface.Create(new SKImageInfo(100, 100, SKColorType.Rgba8888, SKAlphaType.Premul))!;
            surf.Canvas.Clear(SKColors.Black);
            using var orange = new SKPaint { Color = new SKColor(255, 140, 0, 255), Style = SKPaintStyle.Fill };
            surf.Canvas.DrawRoundRectDifference(rrOuter, rrInner, orange);
            using var clipReg = new SKRegion(new SKRectI(0, 0, 50, 50));
            surf.Canvas.Save();
            surf.Canvas.ClipRegion(clipReg);
            using var blue = new SKPaint { Color = SKColors.Blue, Style = SKPaintStyle.Fill };
            surf.Canvas.DrawRect(0, 0, 100, 100, blue);
            surf.Canvas.Restore();
            using var pm = surf.PeekPixels()!;
            AssertColorClose(pm.GetPixelColor(15, 15), SKColors.Blue, 1, "ClipRegion inside");
            AssertColorClose(pm.GetPixelColor(85, 85), new SKColor(255, 140, 0, 255), 1, "DrawRoundRectDifference ring");
            AssertColorClose(pm.GetPixelColor(55, 55), SKColors.Black, 1, "DrawRoundRectDifference hole");

            // Typography v2: GetGlyphPositions, BreakText, SKTextBlob origin, Typeface.Default IgnorePublicDispose
            var defTf = SKTypeface.Default;
            defTf.Dispose(); // Must be ignored!
            Assert(defTf.Handle != IntPtr.Zero, "SKTypeface.Default IgnorePublicDispose");
            using var font = new SKFont(defTf, 20f);
            var positions = font.GetGlyphPositions("ABC", new SKPoint(10, 20));
            Assert(positions.Length == 3 && MathF.Abs(positions[0].X - 10f) < 0.01f && positions[2].X > positions[0].X, "GetGlyphPositions");
            int broken = font.BreakText("Hello World", 25f, out float measuredW);
            Assert(broken > 0 && broken < "Hello World".Length && measuredW <= 25.01f, $"BreakText={broken} w={measuredW}");
            using var zeroBlob = SKTextBlob.Create("Hi", font);
            using var originBlob = SKTextBlob.Create("Hi", font, new SKPoint(50, 30));
            Assert(zeroBlob != null && originBlob != null
                && MathF.Abs((originBlob!.Bounds.Left - zeroBlob!.Bounds.Left) - 50f) < 0.5f
                && MathF.Abs((originBlob.Bounds.Top - zeroBlob.Bounds.Top) - 30f) < 0.5f,
                $"Origin blob bounds={originBlob?.Bounds} vs zero={zeroBlob?.Bounds}");

            // Data safety
            Assert(SKData.Create("/nonexistent/ferroui_missing.bin") == null, "Missing file SKData.Create null");
            var ownedData = SKData.CreateCopy(new byte[] { 1, 2, 3, 4 });
            using (var st = ownedData.AsStream(streamDisposesData: true))
            {
                Assert(st.Length == 4, "AsStream length");
            }
            Assert(ownedData.Handle == IntPtr.Zero, "AsStream(true) disposed SKData");
        });

        // 13. Round 2: Math, EncoderOptions, and Avalonia.Skia Extensions
        RunTest("Round2_MathAndAvaloniaSkiaExtensions", () =>
        {
            var r = new SKRect(10, 20, 30, 40);
            Assert(SKRect.Union(SKRect.Empty, r) == r && SKRect.Union(r, SKRect.Empty) == r, "SKRect.Union empty");
            var ri = new SKRectI(10, 20, 30, 40);
            Assert(SKRectI.Union(SKRectI.Empty, ri) == ri && SKRectI.Union(ri, SKRectI.Empty) == ri, "SKRectI.Union empty");
            Assert(!SKColor.TryParse("#12 3456", out _), "Reject inner whitespace in SKColor.TryParse");

            var tiny = SKMatrix.CreateScale(1e-4f, 1e-4f);
            Assert(tiny.TryInvert(out var invTiny) && MathF.Abs(invTiny.ScaleX - 1e4f) < 1f, "SKMatrix tiny scale invert");
            var pts = tiny.MapPoints([new SKPoint(10000, 20000)]);
            Assert(MathF.Abs(pts[0].X - 1f) < 0.01f && MathF.Abs(pts[0].Y - 2f) < 0.01f, "SKMatrix.MapPoints");
            Assert(MathF.Abs(SKMatrix.CreateScale(4f, 9f).MapRadius(2f) - 12f) < 0.01f, "SKMatrix.MapRadius");

            var m44 = SKMatrix44.CreateTranslation(5, 6, 7) * SKMatrix44.CreateScale(2, 3, 4);
            Assert(m44.IsInvertible && m44.TryInvert(out var inv44), "SKMatrix44 TryInvert");
            var mp3 = m44.MapPoint(1, 1, 1);
            Assert(MathF.Abs(mp3.X - 7f) < 0.01f && MathF.Abs(mp3.Y - 9f) < 0.01f && MathF.Abs(mp3.Z - 11f) < 0.01f, "SKMatrix44 MapPoint");

            var jpegOpts = new SKJpegEncoderOptions(85);
            Assert(jpegOpts.Quality == 85, "SKJpegEncoderOptions");
            var webpOpts = new SKWebpEncoderOptions(SKWebpEncoderCompression.Lossless, 90f);
            Assert(webpOpts.Quality == 90f && webpOpts.Compression == SKWebpEncoderCompression.Lossless, "SKWebpEncoderOptions");

            Assert(BitmapBlendingMode.Unspecified.ToSKBlendMode() == SKBlendMode.SrcOver, "Unspecified -> SrcOver");
            Assert(BitmapBlendingMode.SourceOver.ToSKBlendMode() == SKBlendMode.SrcOver, "SourceOver -> SrcOver");
            Assert(BitmapBlendingMode.Source.ToSKBlendMode() == SKBlendMode.Src, "Source -> Src");
            Assert(BitmapBlendingMode.Multiply.ToSKBlendMode() == SKBlendMode.Multiply, "Multiply -> Multiply");
            Assert(BitmapBlendingMode.Luminosity.ToSKBlendMode() == SKBlendMode.Luminosity, "Luminosity -> Luminosity");

            using var s = SKSurface.Create(new SKImageInfo(16, 16))!;
            var renderTask = DrawingContextHelper.RenderAsync(s.Canvas, new Control());
            Assert(renderTask != null && renderTask.IsCompletedSuccessfully, "DrawingContextHelper.RenderAsync");
        });

        // 14. Round 3: Panic safety, REUSE_LAST_PAINT after skip, sequential Lease(), borrowed SaveCount clamp, non-4bpp SetPixel, SKCanvas(SKBitmap) auto-flush
        RunTest("Round3_SafetyMemoryAndLeaseRegressions", () =>
        {
            // Non-panicking null-surface snapshot & NaN color matrix
            using var nullSurf = SKSurface.CreateNull(32, 32)!;
            Assert(nullSurf.Snapshot() == null, "Null surface Snapshot returns null safely");
            Assert(nullSurf.Snapshot(new SKRectI(0, 0, 16, 16)) == null, "Null surface Snapshot(bounds) returns null safely");
            float[] nanMatrix = new float[20];
            nanMatrix[0] = float.NaN;
            Assert(SKColorFilter.CreateColorMatrix(nanMatrix) == null, "NaN ColorMatrix returns null safely");

            // REUSE_LAST_PAINT after skipped empty DrawPoints must still apply paint color
            using var reuseSurf = SKSurface.Create(new SKImageInfo(32, 32, SKColorType.Rgba8888, SKAlphaType.Premul))!;
            reuseSurf.Canvas.Clear(SKColors.Black);
            using var redPaint = new SKPaint { Color = SKColors.Red, Style = SKPaintStyle.Fill };
            using var limePaint = new SKPaint { Color = new SKColor(0, 255, 0, 255), Style = SKPaintStyle.Fill };
            reuseSurf.Canvas.DrawRect(0, 0, 16, 32, redPaint);
            reuseSurf.Canvas.DrawPoints(SKPointMode.Polygon, Array.Empty<SKPoint>(), limePaint); // skipped op, must still update last_paint!
            reuseSurf.Canvas.DrawRect(16, 0, 16, 32, limePaint); // reuses last_paint!
            using (var pm = reuseSurf.PeekPixels()!)
            {
                AssertColorClose(pm.GetPixelColor(8, 16), SKColors.Red, 1, "Pre-skip red rect");
                AssertColorClose(pm.GetPixelColor(24, 16), new SKColor(0, 255, 0, 255), 1, "Post-skip REUSE_LAST_PAINT green rect");
            }

            // Borrowed SKCanvas SaveCount clamp + sequential ISkiaSharpApiLeaseFeature.Lease() via public ICustomDrawOperation!
            using var leaseSurf = SKSurface.Create(new SKImageInfo(64, 64, SKColorType.Rgba8888, SKAlphaType.Premul))!;
            leaseSurf.Canvas.Clear(SKColors.Black);
            int baseSave = leaseSurf.Canvas.Save();
            leaseSurf.Canvas.Translate(10, 10);
            var seqControl = new SequentialLeaseTestControl { Width = 64, Height = 64 };
            var leaseTask = DrawingContextHelper.RenderAsync(leaseSurf.Canvas, seqControl);
            Assert(leaseTask != null && leaseTask.IsCompletedSuccessfully, "Sequential lease RenderAsync");
            leaseSurf.Canvas.RestoreToCount(baseSave);
            Assert(seqControl.LeasesCompleted == 2, $"Expected 2 sequential leases, got {seqControl.LeasesCompleted}");
            using (var pm = leaseSurf.PeekPixels()!)
            {
                AssertColorClose(pm.GetPixelColor(15, 15), SKColors.Cyan, 1, "Sequential Lease 1 + borrowed save clamp");
                AssertColorClose(pm.GetPixelColor(35, 35), SKColors.Magenta, 1, "Sequential Lease 2");
                AssertColorClose(pm.GetPixelColor(2, 2), SKColors.Black, 1, "Host translate preserved");
            }

            // Non-4bpp SetPixel / GetPixelColor boundary check (last pixel must not OOB write!)
            using var gray8 = new SKBitmap(4, 4, SKColorType.Gray8, SKAlphaType.Opaque);
            gray8.Erase(SKColors.Black);
            gray8.SetPixel(3, 3, new SKColor(180, 180, 180, 255));
            AssertColorClose(gray8.GetPixel(3, 3), new SKColor(180, 180, 180, 255), 2, "Gray8 last pixel");
            using var rg88 = new SKBitmap(4, 4, SKColorType.Rg88, SKAlphaType.Opaque);
            rg88.Erase(SKColors.Black);
            rg88.SetPixel(3, 3, new SKColor(200, 100, 0, 255));
            var rgRead = rg88.GetPixel(3, 3);
            Assert(Math.Abs(rgRead.Red - 200) <= 2 && Math.Abs(rgRead.Green - 100) <= 2, $"Rg88 last pixel={rgRead}");
            using var r8 = new SKBitmap(4, 4, SKColorType.R8Unorm, SKAlphaType.Opaque);
            r8.Erase(SKColors.Black);
            r8.SetPixel(3, 3, new SKColor(210, 0, 0, 255));
            Assert(Math.Abs(r8.GetPixel(3, 3).Red - 210) <= 2, $"R8Unorm last pixel={r8.GetPixel(3, 3)}");

            // SKCanvas(SKBitmap) auto-flush on GetPixel & SKImage.FromBitmap BEFORE Dispose!
            using var liveBmp = new SKBitmap(24, 24, SKColorType.Rgba8888, SKAlphaType.Premul);
            using (var liveCanvas = new SKCanvas(liveBmp))
            {
                liveCanvas.Clear(new SKColor(12, 34, 200, 255));
                AssertColorClose(liveBmp.GetPixel(12, 12), new SKColor(12, 34, 200, 255), 1, "SKCanvas(SKBitmap) auto-flush on GetPixel");
                using var snapImg = SKImage.FromBitmap(liveBmp)!;
                using var snapBmp = SKBitmap.FromImage(snapImg)!;
                AssertColorClose(snapBmp.GetPixel(12, 12), new SKColor(12, 34, 200, 255), 1, "SKCanvas(SKBitmap) auto-flush on FromBitmap");
            }

            // SKBitmap.CopyTo(self) + SKPath.Transform(m, self) preserves FillType
            Assert(liveBmp.CopyTo(liveBmp), "SKBitmap.CopyTo(self)");
            AssertColorClose(liveBmp.GetPixel(12, 12), new SKColor(12, 34, 200, 255), 1, "CopyTo(self) preserved pixels");
            using var eoPath = new SKPath { FillType = SKPathFillType.EvenOdd };
            eoPath.AddRect(new SKRect(0, 0, 10, 10));
            eoPath.Transform(SKMatrix.CreateTranslation(5, 5), eoPath);
            Assert(eoPath.FillType == SKPathFillType.EvenOdd && MathF.Abs(eoPath.Bounds.Left - 5f) < 0.01f, "Path.Transform(m, self) FillType & bounds");

            // SKRect.Contains(Empty) == false, SKColorF clamp/NaN, SKData.Create(MemoryStream) position advance
            var nonEmpty = new SKRect(0, 0, 20, 20);
            Assert(!nonEmpty.Contains(SKRect.Empty), "SKRect.Contains(Empty) must be false");
            Assert(!new SKRectI(0, 0, 20, 20).Contains(SKRectI.Empty), "SKRectI.Contains(Empty) must be false");
            var nanColor = (SKColor)new SKColorF(float.NaN, -5f, 5f, float.PositiveInfinity);
            Assert(nanColor.Red == 0 && nanColor.Green == 0 && nanColor.Blue == 255 && nanColor.Alpha == 255, $"SKColorF clamp={nanColor}");
            new SKColorF(0f, 0f, 0f, 1f).ToHsl(out float h0, out float s0, out float l0);
            Assert(float.IsFinite(h0) && float.IsFinite(s0) && float.IsFinite(l0), "SKColorF.ToHsl finite at black");
            using var ms = new MemoryStream(new byte[] { 10, 20, 30, 40, 50 });
            ms.Position = 2;
            using var msData = SKData.Create(ms)!;
            Assert(msData.Size == 3 && ms.Position == 5 && msData.ToArray()[0] == 30, "SKData.Create(MemoryStream) advances Position");
        });

        // 15. Round 4: Polyline snapshot reuse, color-only fast-path paint diff, DrawText REUSE_LAST_PAINT, and ring ReserveSlow auto-flush
        RunTest("Round4_PolylineSnapshotColorFastPathDrawTextAndColdSplit", () =>
        {
            using var surf = SKSurface.Create(new SKImageInfo(200, 120, SKColorType.Rgba8888, SKAlphaType.Premul))!;
            var canvas = surf.Canvas;
            canvas.Clear(SKColors.Black);

            // Repeated polyline draws exercising snapshot() buffer reuse (no detach realloc per call)
            using var strokePaint = new SKPaint
            {
                Color = new SKColor(20, 220, 120, 255),
                Style = SKPaintStyle.Stroke,
                StrokeWidth = 3f,
                IsAntialias = false,
            };
            using var poly = new SKPath();
            for (int run = 0; run < 8; run++)
            {
                poly.Rewind();
                float y = 10f + run * 8f;
                poly.MoveTo(10f, y);
                poly.LineTo(60f, y);
                poly.LineTo(110f, y);
                canvas.DrawPath(poly, strokePaint);
            }

            // Color-only fast-path paint diff: same Style/StrokeWidth/AA, only Color changes across 256 draws
            using var barPaint = new SKPaint { Style = SKPaintStyle.Fill, IsAntialias = false };
            for (int i = 0; i < 64; i++)
            {
                barPaint.Color = i == 63
                    ? new SKColor(250, 40, 90, 255)
                    : new SKColor((byte)(20 + i * 3), 80, (byte)(255 - i * 3), 255);
                canvas.DrawRect(130, 10, 50, 40, barPaint);
            }

            // DrawText with consecutive identical paint (REUSE_LAST_PAINT) & non-null font
            using var textPaint = new SKPaint { Color = SKColors.White, IsAntialias = true };
            using var font = new SKFont(SKTypeface.Default, 16f);
            canvas.DrawText("R4", 10, 105, SKTextAlign.Left, font, textPaint);
            canvas.DrawText("OK", 45, 105, SKTextAlign.Left, font, textPaint);

            // Force ring wrap/auto-flush through ReserveWithPaintSlow (> 1024 records in one batch)
            using var fill = new SKPaint { Color = new SKColor(15, 180, 240, 255), Style = SKPaintStyle.Fill };
            for (int i = 0; i < 2000; i++)
                canvas.DrawRect(130, 70, 50, 35, fill);

            using var pm = surf.PeekPixels()!;
            AssertColorClose(pm.GetPixelColor(60, 10), new SKColor(20, 220, 120, 255), 2, "Polyline snapshot pixel");
            AssertColorClose(pm.GetPixelColor(155, 30), new SKColor(250, 40, 90, 255), 1, "Color-only fast path final rect");
            AssertColorClose(pm.GetPixelColor(155, 85), new SKColor(15, 180, 240, 255), 1, "Post-ReserveSlow auto-flush rect");
        });

        // 16. Round 6: Ring v2 fast paths (SKOP_DRAW_RAW_PATH curves, Save+Translate+Rotate/Scale fusion, inline paint SaveLayer/DrawImage/DrawBitmap/DrawSurface, direct SKPixmap, header-only DecodeBounds, zero-copy SKData.AsStream)
        RunTest("Round6_RingV2FastPathsAndDirectInterop", () =>
        {
            Assert(FerroSkiaNative.HasV3, "Expected FerroSkia C ABI v3");

            using var surf = SKSurface.Create(new SKImageInfo(240, 160, SKColorType.Rgba8888, SKAlphaType.Premul))!;
            var canvas = surf.Canvas;
            canvas.Clear(SKColors.Black);

            // (a) SKOP_DRAW_RAW_PATH cubic + quadratic + conic + close streaming (no native SKPath creation)
            using (var curvePath = new SKPath())
            using (var fillPaint = new SKPaint { Color = new SKColor(240, 100, 30, 255), Style = SKPaintStyle.Fill, IsAntialias = true })
            {
                curvePath.MoveTo(10, 10);
                curvePath.CubicTo(30, 5, 50, 5, 70, 10);
                curvePath.QuadTo(75, 35, 70, 60);
                curvePath.ConicTo(40, 68, 10, 60, 0.707f);
                curvePath.Close();
                canvas.DrawPath(curvePath, fillPaint);
            }

            // (b) Save + Translate + RotateDegrees peephole fusion (90° rotation maps (0,0)-(20,10) to (-10,0)-(0,20) around pivot)
            using (var rotPaint = new SKPaint { Color = new SKColor(40, 210, 240, 255), Style = SKPaintStyle.Fill, IsAntialias = false })
            {
                canvas.Save();
                canvas.Translate(120, 30);
                canvas.RotateDegrees(90f);
                canvas.DrawRect(0, 0, 20, 10, rotPaint);
                canvas.Restore();
            }

            // (c) Save + Translate + Scale peephole fusion (2x scale maps (0,0)-(15,15) to (140,10)-(170,40))
            using (var scalePaint = new SKPaint { Color = new SKColor(180, 60, 230, 255), Style = SKPaintStyle.Fill, IsAntialias = false })
            {
                canvas.Save();
                canvas.Translate(140, 10);
                canvas.Scale(2f, 2f);
                canvas.DrawRect(0, 0, 15, 15, scalePaint);
                canvas.Restore();
            }

            // (d) Inline-paint SaveLayer alpha compositing over solid background
            using (var bgPaint = new SKPaint { Color = new SKColor(0, 0, 200, 255), Style = SKPaintStyle.Fill })
                canvas.DrawRect(10, 80, 50, 50, bgPaint);
            using (var layerPaint = new SKPaint { Color = new SKColor(255, 255, 255, 128) })
            using (var fgPaint = new SKPaint { Color = new SKColor(200, 0, 0, 255), Style = SKPaintStyle.Fill })
            {
                canvas.SaveLayer(new SKRect(10, 80, 60, 130), layerPaint);
                canvas.DrawRect(10, 80, 50, 50, fgPaint);
                canvas.Restore();
            }

            // (e) Inline-paint DrawImage + DrawSurface(SKSamplingOptions)
            using (var tileSurf = SKSurface.Create(new SKImageInfo(32, 32, SKColorType.Rgba8888, SKAlphaType.Premul))!)
            {
                tileSurf.Canvas.Clear(new SKColor(20, 220, 80, 255));
                using var tileImg = tileSurf.Snapshot()!;
                using var imgPaint = new SKPaint { Color = SKColors.White };
                canvas.DrawImage(tileImg, 80, 80, new SKSamplingOptions(SKFilterMode.Linear), imgPaint);
                canvas.DrawSurface(tileSurf, 125, 80, new SKSamplingOptions(SKFilterMode.Nearest), imgPaint);
            }

            // (f) DrawRoundRectDifference (outer ring filled, inner hole untouched black)
            using (var drrPaint = new SKPaint { Color = new SKColor(250, 220, 40, 255), Style = SKPaintStyle.Fill, IsAntialias = false })
            using (var outerRr = new SKRoundRect(new SKRect(175, 80, 225, 130), 4f, 4f))
            using (var innerRr = new SKRoundRect(new SKRect(190, 95, 210, 115), 2f, 2f))
            {
                canvas.DrawRoundRectDifference(outerRr, innerRr, drrPaint);
            }

            // (g) DrawVertices colored triangle
            using (var verts = SKVertices.CreateCopy(
                SKVertexMode.Triangles,
                new[] { new SKPoint(180, 10), new SKPoint(230, 10), new SKPoint(205, 60) },
                new[] { SKColors.Lime, SKColors.Lime, SKColors.Lime })!)
            using (var vPaint = new SKPaint { Style = SKPaintStyle.Fill })
            {
                canvas.DrawVertices(verts, SKBlendMode.Dst, vPaint);
            }

            using (var pm = surf.PeekPixels()!)
            {
                AssertColorClose(pm.GetPixelColor(40, 35), new SKColor(240, 100, 30, 255), 2, "Raw-path cubic/quad/conic interior");
                AssertColorClose(pm.GetPixelColor(115, 40), new SKColor(40, 210, 240, 255), 2, "Fused Save+Translate+Rotate90 pixel");
                AssertColorClose(pm.GetPixelColor(165, 35), new SKColor(180, 60, 230, 255), 2, "Fused Save+Translate+Scale2x pixel");
                var blended = pm.GetPixelColor(35, 105);
                Assert(blended.Red > 70 && blended.Red < 140 && blended.Blue > 70 && blended.Blue < 140, $"Inline-paint SaveLayer blend={blended}");
                AssertColorClose(pm.GetPixelColor(96, 96), new SKColor(20, 220, 80, 255), 2, "Inline-paint DrawImage pixel");
                AssertColorClose(pm.GetPixelColor(140, 96), new SKColor(20, 220, 80, 255), 2, "Inline-paint DrawSurface pixel");
                AssertColorClose(pm.GetPixelColor(180, 105), new SKColor(250, 220, 40, 255), 2, "DrawRoundRectDifference outer ring");
                AssertColorClose(pm.GetPixelColor(200, 105), SKColors.Black, 2, "DrawRoundRectDifference inner hole");
                AssertColorClose(pm.GetPixelColor(205, 25), SKColors.Lime, 4, "DrawVertices triangle interior");

                // Direct C ABI v3 SKPixmap Encode + ScalePixels + ReadPixels + SKBitmap.DecodeBounds + zero-copy SKData.AsStream
                using var png = pm.Encode(SKEncodedImageFormat.Png, 100)!;
                Assert(png.Size > 100, "SKPixmap.Encode PNG non-empty");
                var boundsInfo = SKBitmap.DecodeBounds(png);
                Assert(boundsInfo.Width == 240 && boundsInfo.Height == 160, $"DecodeBounds={boundsInfo.Width}x{boundsInfo.Height}");

                using var stream = png.AsStream();
                Assert(stream.CanSeek && stream.Length == png.Size, "SKData.AsStream zero-copy seek/length");
                Span<byte> sig = stackalloc byte[4];
                Assert(stream.Read(sig) == 4 && sig[0] == 0x89 && sig[1] == 0x50, "SKData.AsStream PNG signature");
                using var subset = png.Subset(0, 8)!;
                Assert(subset.Size == 8 && subset.AsSpan()[0] == 0x89, "SKData.Subset");

                using var scaledBmp = new SKBitmap(60, 40, SKColorType.Rgba8888, SKAlphaType.Premul);
                using var scaledPm = scaledBmp.PeekPixels()!;
                Assert(pm.ScalePixels(scaledPm, new SKSamplingOptions(SKFilterMode.Linear)), "SKPixmap.ScalePixels");
                AssertColorClose(scaledPm.GetPixelColor(10, 8), new SKColor(240, 100, 30, 255), 15, "Scaled pixmap color");
            }

            // SKColor.Parse / TryParse ReadOnlySpan<char>
            Assert(SKColor.TryParse("#FF112233".AsSpan(), out var parsedSpan) && parsedSpan == new SKColor(0x11, 0x22, 0x33, 0xFF), "SKColor.TryParse(ReadOnlySpan)");
            Assert(SKColor.Parse("#00FF80".AsSpan()) == new SKColor(0x00, 0xFF, 0x80, 0xFF), "SKColor.Parse(ReadOnlySpan)");
        });

        // 17. Round 6: Full SkiaSharp v3 & v4 + Skia Graphite API verification
        RunTest("Round6_FullV3V4AndSkiaGraphiteAPIs", () =>
        {
            // (a) SKPathBuilder + Detach/Snapshot + SKPaint.GetFillPath(SKPathBuilder) + GetFastBounds + SKPathMeasure
            using var pb = new SKPathBuilder();
            pb.MoveTo(10, 10);
            pb.LineTo(90, 10);
            pb.LineTo(90, 50);
            pb.Close();
            using var snapPath = pb.Snapshot();
            Assert(snapPath.PointCount >= 3 && MathF.Abs(snapPath.Bounds.Width - 80f) < 0.5f, "SKPathBuilder.Snapshot");
            using var detachedPath = pb.Detach();
            using var postDetachSnap = pb.Snapshot();
            Assert(postDetachSnap.IsEmpty && detachedPath.PointCount >= 3, "SKPathBuilder.Detach resets builder");

            using var meas = new SKPathMeasure(detachedPath, forceClosed: true);
            Assert(meas.Length > 180f && meas.IsClosed, $"SKPathMeasure length={meas.Length}");
            Assert(meas.GetPositionAndTangent(40f, out var pos, out var tan) && MathF.Abs(pos.X - 50f) < 1f && tan.X > 0.9f, "SKPathMeasure.GetPositionAndTangent");
            using var segBuilder = new SKPathBuilder();
            Assert(meas.GetSegment(0f, 80f, segBuilder, true), "SKPathMeasure.GetSegment(SKPathBuilder)");
            using (var segPath = segBuilder.Detach()) Assert(!segPath.IsEmpty, "Segment path non-empty");

            using var strokeForFill = new SKPaint { Style = SKPaintStyle.Stroke, StrokeWidth = 6f };
            using var fillOutBuilder = new SKPathBuilder();
            Assert(strokeForFill.GetFillPath(detachedPath, fillOutBuilder), "SKPaint.GetFillPath(SKPathBuilder)");
            using (var fillPath = fillOutBuilder.Detach()) Assert(!fillPath.IsEmpty, "Fill path non-empty");
            Assert(strokeForFill.GetFastBounds(new SKRect(0, 0, 20, 20), out var fastB) && fastB.Width > 20f, "SKPaint.GetFastBounds");

            // (b) SKRuntimeEffect (SkSL shader + colorFilter + blender + uniform/children builders) + SKBlender
            const string solidSksl = "uniform half4 uColor; half4 main(float2 p) { return uColor; }";
            using var shaderEff = SKRuntimeEffect.CreateShader(solidSksl, out string? shErr)!;
            Assert(shaderEff != null && shErr == null, $"SKRuntimeEffect.CreateShader err={shErr}");
            using var rtBuilder = new SKRuntimeShaderBuilder(shaderEff!);
            rtBuilder.Uniforms["uColor"] = new SKColor(30, 170, 240, 255);
            using var rtShader = rtBuilder.Build()!;
            Assert(rtShader != null, "SKRuntimeShaderBuilder.Build");

            const string cfSksl = "half4 main(half4 c) { return half4(1.0 - c.r, 1.0 - c.g, 1.0 - c.b, c.a); }";
            using var cfEff = SKRuntimeEffect.CreateColorFilter(cfSksl, out string? cfErr)!;
            Assert(cfEff != null && cfErr == null, $"SKRuntimeEffect.CreateColorFilter err={cfErr}");
            using var rtCf = cfEff!.ToColorFilter()!;

            const string blSksl = "half4 main(half4 src, half4 dst) { return half4(src.r, dst.g, 0.5, 1.0); }";
            using var blEff = SKRuntimeEffect.CreateBlender(blSksl, out string? blErr)!;
            Assert(blEff != null && blErr == null, $"SKRuntimeEffect.CreateBlender err={blErr}");
            using var rtBl = blEff!.ToBlender()!;
            using var arithBl = SKBlender.CreateArithmetic(0f, 0.5f, 0.5f, 0f, true)!;
            Assert(arithBl != null, "SKBlender.CreateArithmetic");

            using (var rtSurf = SKSurface.Create(new SKImageInfo(80, 40, SKColorType.Rgba8888, SKAlphaType.Premul))!)
            {
                rtSurf.Canvas.Clear(SKColors.Black);
                using var p1 = new SKPaint { Shader = rtShader };
                rtSurf.Canvas.DrawRect(0, 0, 40, 40, p1);
                using var p2 = new SKPaint { Shader = rtShader, ColorFilter = rtCf };
                rtSurf.Canvas.DrawRect(40, 0, 40, 40, p2);
                using var pm = rtSurf.PeekPixels()!;
                AssertColorClose(pm.GetPixelColor(20, 20), new SKColor(30, 170, 240, 255), 3, "RuntimeEffect shader pixel");
                AssertColorClose(pm.GetPixelColor(60, 20), new SKColor(225, 85, 15, 255), 3, "RuntimeEffect colorFilter invert pixel");
            }

            // (c) Full SKMesh* pipeline + SKCanvas.DrawMesh pixel verification
            var specBuilder = SKMeshSpecification.CreateBuilder(
                "Varyings main(const Attributes a) { Varyings v; v.position = a.pos; return v; }",
                "float2 main(const Varyings v) { return v.position; }");
            specBuilder.AddAttribute("pos", SKMeshSpecificationAttributeType.Float2);
            specBuilder.AddAttribute("color", SKMeshSpecificationAttributeType.Ubyte4Unorm);
            using var meshSpec = specBuilder.Build(out string? meshSpecErr)!;
            Assert(meshSpec != null && meshSpecErr == null && meshSpec.VertexStride == 12, $"SKMeshSpecification err={meshSpecErr}");
            byte[] vbytes = new byte[3 * 12];
            static void WriteV(byte[] dst, int idx, float x, float y, byte r, byte g, byte b, byte a)
            {
                int o = idx * 12;
                BitConverter.TryWriteBytes(dst.AsSpan(o, 4), x);
                BitConverter.TryWriteBytes(dst.AsSpan(o + 4, 4), y);
                dst[o + 8] = r; dst[o + 9] = g; dst[o + 10] = b; dst[o + 11] = a;
            }
            WriteV(vbytes, 0, 0, 0, 255, 0, 128, 255);
            WriteV(vbytes, 1, 60, 0, 255, 0, 128, 255);
            WriteV(vbytes, 2, 30, 60, 255, 0, 128, 255);
            using var vb = SKMeshVertexBuffer.Create(vbytes)!;
            using var meshBuilder = meshSpec!.CreateMeshBuilder();
            meshBuilder.Mode = SKMeshMode.Triangles;
            meshBuilder.Bounds = new SKRect(0, 0, 60, 60);
            meshBuilder.SetVertexBuffer(vb);
            using var mesh = meshBuilder.Build(out string? meshErr)!;
            Assert(mesh != null && mesh.IsValid && meshErr == null, $"SKMesh build err={meshErr}");
            using (var mSurf = SKSurface.Create(new SKImageInfo(64, 64, SKColorType.Rgba8888, SKAlphaType.Premul))!)
            {
                mSurf.Canvas.Clear(SKColors.Black);
                using var mp = new SKPaint();
                mSurf.Canvas.DrawMesh(mesh!, SKBlender.CreateBlendMode(SKBlendMode.Dst), mp);
                using var pm = mSurf.PeekPixels()!;
                AssertColorClose(pm.GetPixelColor(30, 20), new SKColor(255, 0, 128, 255), 4, "SKCanvas.DrawMesh pixel");
            }

            // (d) v3/v4 ColorFilter, ImageFilter, MaskFilter, PathEffect, Shader factories
            using var cfOverdraw = SKColorFilter.CreateOverdraw(new[] { SKColors.Black, SKColors.Blue, SKColors.Green, SKColors.Yellow, SKColors.Orange, SKColors.Red })!;
            using var cfHc = SKColorFilter.CreateHighContrast(true, SKHighContrastConfigInvertStyle.InvertBrightness, 0.2f)!;
            using var cfLin = SKColorFilter.CreateLinearToSrgbGamma()!;
            using var cfSrgb = SKColorFilter.CreateSrgbToLinearGamma()!;
            Assert(cfOverdraw != null && cfHc != null && cfLin != null && cfSrgb != null, "SKColorFilter v3/v4 factories");

            using var ifCrop = SKImageFilter.CreateCrop(new SKRect(0, 0, 32, 32))!;
            using var ifEmpty = SKImageFilter.CreateEmpty()!;
            using var ifDilate = SKImageFilter.CreateDilate(2f, 2f)!;
            using var ifErode = SKImageFilter.CreateErode(1f, 1f)!;
            using var ifArith = SKImageFilter.CreateArithmetic(0f, 1f, 1f, 0f, true, ifDilate, ifErode)!;
            using var ifMerge = SKImageFilter.CreateMerge(ifDilate, ifErode)!;
            Assert(ifCrop != null && ifEmpty != null && ifDilate != null && ifErode != null && ifArith != null && ifMerge != null, "SKImageFilter v3/v4 factories");

            using var emptySh = SKShader.CreateEmpty()!;
            using var perlinSh = SKShader.CreatePerlinNoiseFractalNoise(0.05f, 0.05f, 3, 1f)!;
            using var mfSh = SKMaskFilter.CreateShader(perlinSh)!;
            using var peTrim = SKPathEffect.CreateTrim(0.1f, 0.9f)!;
            Assert(emptySh != null && perlinSh != null && mfSh != null && peTrim != null, "SKShader/SKMaskFilter/SKPathEffect v4 factories");

            // (e) SKColorSpace CICP / gamma / transferFn / profile
            using var csRec709 = SKColorSpace.CreateCicp(SKColorspacePrimariesCicp.Rec709, SKColorspaceTransferFnCicp.Iec6196621)!;
            using var csLinear = csRec709.ToLinearGamma()!;
            Assert(csRec709 != null && csLinear != null && csLinear.GammaIsLinear && csRec709.GetNumericalTransferFunction(out var tf), "SKColorSpace CICP & gamma");
            using var icc = csRec709.ToProfile();
            Assert(icc != null && icc.Size > 0, "SKColorSpace.ToProfile ICC data");

            // (f) Variable Fonts, Typeface tables, SKFont.GetGlyphPath, SKTextBlobBuilder
            Assert(SKTypeface.Empty.IsEmpty, "SKTypeface.Empty");
            var defTf = SKTypeface.Default;
            Assert(defTf.TableCount > 0 && defTf.GetTableTags().Length == defTf.TableCount, "SKTypeface table APIs");
            var wghtTag = SKFourByteTag.Parse("wght");
            Assert(wghtTag.ToString() == "wght", $"SKFourByteTag={wghtTag}");
            var fontArgs = new SKFontArguments { VariationDesignPosition = new[] { new SKFontVariationPositionCoordinate { Axis = wghtTag, Value = 600f } } };
            using var clonedTf = defTf.Clone(fontArgs);
            Assert(clonedTf != null, "SKTypeface.Clone(SKFontArguments)");
            using (var font = new SKFont(defTf, 20f))
            {
                ushort gid = font.GetGlyph('A');
                using var gp = font.GetGlyphPath(gid);
                Assert(gp != null, "SKFont.GetGlyphPath");
                using var tbb = new SKTextBlobBuilder();
                var run = tbb.AllocatePositionedRun(font, 2);
                run.Glyphs[0] = gid; run.Glyphs[1] = gid;
                run.Positions[0] = new SKPoint(0, 20); run.Positions[1] = new SKPoint(15, 20);
                using var blob = tbb.Build()!;
                Assert(blob != null, "SKTextBlobBuilder.Build");
            }

            // (g) SKCodec, SKWebpEncoder, SKDocument.CreatePdf, SKSvgCanvas, SKPicture serialize/deserialize, SKImage/SKSurface.RequestReadPixels, SKNWayCanvas, SKGraphics
            using var srcSurf = SKSurface.Create(new SKImageInfo(32, 32, SKColorType.Rgba8888, SKAlphaType.Premul))!;
            srcSurf.Canvas.Clear(new SKColor(10, 120, 230, 255));
            using var srcImg = srcSurf.Snapshot()!;
            using var srcPng = srcImg.Encode(SKEncodedImageFormat.Png, 100)!;
            using (var codec = SKCodec.Create(srcPng)!)
            {
                Assert(codec != null && codec.Info.Width == 32 && codec.Info.Height == 32 && codec.EncodedFormat == SKEncodedImageFormat.Png, "SKCodec.Create & Info");
                byte[] decPixels = new byte[32 * 32 * 4];
                unsafe
                {
                    fixed (byte* dp = decPixels)
                        Assert(codec.GetPixels(new SKImageInfo(32, 32, SKColorType.Rgba8888, SKAlphaType.Premul), (nint)dp) == SKCodecResult.Success, "SKCodec.GetPixels");
                }
                Assert(decPixels[0] == 10 && decPixels[1] == 120 && decPixels[2] == 230, "SKCodec decoded RGB matches");
            }

            using (var srcPm = srcSurf.PeekPixels()!)
            using (var webp = SKWebpEncoder.Encode(srcPm, new SKWebpEncoderOptions(SKWebpEncoderCompression.Lossless, 100f))!)
            {
                Assert(webp != null && webp.Size > 12, "SKWebpEncoder.Encode");
                var ws = webp!.AsSpan();
                Assert(ws[0] == (byte)'R' && ws[1] == (byte)'I' && ws[2] == (byte)'F' && ws[3] == (byte)'F'
                    && ws[8] == (byte)'W' && ws[9] == (byte)'E' && ws[10] == (byte)'B' && ws[11] == (byte)'P', "WebP RIFF/WEBP signature");
                var frames = new[] { new SKWebpEncoderFrame(srcPm, TimeSpan.FromMilliseconds(100)) };
                using var animWebp = SKWebpEncoder.EncodeAnimated(frames, new SKWebpEncoderOptions(SKWebpEncoderCompression.Lossy, 80f))!;
                Assert(animWebp != null && animWebp.Size > 12, "SKWebpEncoder.EncodeAnimated");
            }

            using (var pdfMs = new MemoryStream())
            {
                using (var doc = SKDocument.CreatePdf(pdfMs, new SKDocumentPdfMetadata(72f) { Title = "FerroUI Test" })!)
                {
                    var page = doc.BeginPage(200, 100)!;
                    using var p = new SKPaint { Color = SKColors.Navy, Style = SKPaintStyle.Fill };
                    page.DrawRect(10, 10, 180, 80, p);
                    doc.EndPage();
                    doc.Close();
                }
                var pdfBytes = pdfMs.ToArray();
                Assert(pdfBytes.Length > 100 && pdfBytes[0] == (byte)'%' && pdfBytes[1] == (byte)'P' && pdfBytes[2] == (byte)'D' && pdfBytes[3] == (byte)'F', "SKDocument.CreatePdf %PDF header");
            }

            using (var svgMs = new MemoryStream())
            {
                using (var svgCanvas = SKSvgCanvas.Create(new SKRect(0, 0, 64, 64), svgMs))
                {
                    svgCanvas.Clear(SKColors.Coral);
                }
                string svgXml = System.Text.Encoding.UTF8.GetString(svgMs.ToArray());
                Assert(svgXml.Contains("<svg") && svgXml.Contains("</svg>"), "SKSvgCanvas XML output");
            }

            // SKPicture.Serialize / Deserialize + ToShader
            using (var rec = new SKPictureRecorder())
            {
                var rc = rec.BeginRecording(new SKRect(0, 0, 32, 32));
                using var rp = new SKPaint { Color = SKColors.Orange, Style = SKPaintStyle.Fill };
                rc.DrawRect(0, 0, 32, 32, rp);
                using var pic = rec.EndRecording()!;
                Assert(pic.ApproximateOperationCount >= 1, "SKPicture.ApproximateOperationCount");
                using var ser = pic.Serialize()!;
                Assert(ser != null && ser.Size > 0, "SKPicture.Serialize");
                using var deser = SKPicture.Deserialize(ser)!;
                Assert(deser != null, "SKPicture.Deserialize");
                using var psh = deser!.ToShader(SKShaderTileMode.Repeat, SKShaderTileMode.Repeat)!;
                Assert(psh != null, "SKPicture.ToShader");
            }

            // RequestReadPixels on SKSurface and SKImage
            SKColor? asyncSurfPx = null;
            srcSurf.RequestReadPixels(new SKImageInfo(32, 32, SKColorType.Rgba8888, SKAlphaType.Premul), new SKRectI(0, 0, 32, 32), res =>
            {
                if (res != null)
                {
                    var span = res.GetPlaneData(0);
                    asyncSurfPx = new SKColor(span[0], span[1], span[2], span[3]);
                }
            });
            Assert(asyncSurfPx.HasValue && asyncSurfPx.Value.Blue == 230, $"SKSurface.RequestReadPixels={asyncSurfPx}");

            // SKNWayCanvas fan-out
            using (var s1 = SKSurface.Create(new SKImageInfo(16, 16, SKColorType.Rgba8888, SKAlphaType.Premul))!)
            using (var s2 = SKSurface.Create(new SKImageInfo(16, 16, SKColorType.Rgba8888, SKAlphaType.Premul))!)
            using (var nway = new SKNWayCanvas(16, 16))
            {
                nway.AddCanvas(s1.Canvas);
                nway.AddCanvas(s2.Canvas);
                nway.Clear(SKColors.Teal);
                AssertColorClose(s1.PeekPixels()!.GetPixelColor(8, 8), SKColors.Teal, 1, "SKNWayCanvas target 1");
                AssertColorClose(s2.PeekPixels()!.GetPixelColor(8, 8), SKColors.Teal, 1, "SKNWayCanvas target 2");
            }

            // SKGraphics cache control
            long prevLimit = SKGraphics.GetResourceCacheTotalByteLimit();
            Assert(prevLimit > 0, $"SKGraphics limit={prevLimit}");
            SKGraphics.PurgeAllCaches();

            // Full Skia Graphite GPU API probing & option/handle lifecycle (C ABI v3)
            bool vkGraphite = SKGraphiteContext.IsBackendAvailable(SKGraphiteBackend.Vulkan);
            bool mtlGraphite = SKGraphiteContext.IsBackendAvailable(SKGraphiteBackend.Metal);
            bool dawnGraphite = SKGraphiteContext.IsBackendAvailable(SKGraphiteBackend.Dawn);
            Console.WriteLine($"    [Graphite probe] Vulkan={vkGraphite} Metal={mtlGraphite} Dawn={dawnGraphite}");
            var gOpts = new SKGraphiteContextOptions { InternalMultisampleCount = 4, GpuBudgetInBytes = 128L * 1024 * 1024, RequireOrderedRecordings = true };
            Assert(gOpts.GpuBudgetInBytes == 128L * 1024 * 1024 && gOpts.InternalMultisampleCount == 4, "SKGraphiteContextOptions");
            using var vkCtxCfg = new SKGraphiteVkBackendContext { MaxApiVersion = 0x00403000, GraphicsQueueIndex = 0 };
            Assert(SKGraphiteContext.CreateVulkan(vkCtxCfg, gOpts) is null, "CreateVulkan null device safely returns null");
            using var mtlCtxCfg = new SKGraphiteMtlBackendContext();
            Assert(SKGraphiteContext.CreateMetal(mtlCtxCfg, gOpts) is null, "CreateMetal null device safely returns null");
            using var dawnCtxCfg = new SKGraphiteDawnBackendContext();
            Assert(SKGraphiteContext.CreateDawn(dawnCtxCfg, gOpts) is null, "CreateDawn null device safely returns null");
            Assert(SKGraphiteContext.CreateDawn(default(SKGraphiteDawnBackendContextInit), gOpts) is null, "CreateDawn(init) null device safely returns null");
            var dawnTexInfo = new SKGraphiteDawnTextureInfo { SampleCount = 1, Format = 0x1B, Usage = 0x17 };
            Assert(dawnTexInfo.SampleCount == 1 && dawnTexInfo.Format == 0x1B, "SKGraphiteDawnTextureInfo");
            Assert(SKGraphiteBackendTexture.CreateDawn(IntPtr.Zero) is null, "CreateDawn null texture safely returns null");
            Assert(SKGraphiteBackendTexture.CreateDawn(64, 64, dawnTexInfo, IntPtr.Zero) is null, "CreateDawn(with info) null texture safely returns null");
            Assert(SKGraphiteBackendTexture.CreateDawnView(64, 64, dawnTexInfo, IntPtr.Zero) is null, "CreateDawnView null view safely returns null");
            using var gCache = new SKGraphiteImageCache();
            Assert(gCache.FindOrCreate(null!, srcImg, false) is null, "SKGraphiteImageCache null-safe");
        });

        Console.WriteLine($"=== Summary: {s_passed} passed, {s_failed} failed ===");
        return s_failed == 0 ? 0 : 1;
    }

    private sealed class SequentialLeaseTestControl : Control
    {
        public int LeasesCompleted { get; private set; }

        public override void Render(DrawingContext context)
        {
            context.Custom(new SequentialLeaseOp(this, new Rect(0, 0, 64, 64)));
        }

        private sealed class SequentialLeaseOp(SequentialLeaseTestControl owner, Rect bounds) : ICustomDrawOperation
        {
            public Rect Bounds => bounds;
            public void Dispose() { }
            public bool Equals(ICustomDrawOperation? other) => ReferenceEquals(this, other);
            public bool HitTest(Point p) => bounds.Contains(p);

            public void Render(ImmediateDrawingContext context)
            {
                var feat = context.TryGetFeature(typeof(ISkiaSharpApiLeaseFeature)) as ISkiaSharpApiLeaseFeature;
                if (feat == null) return;

                using (var lease1 = feat.Lease())
                {
                    lease1.SkCanvas.Save();
                    lease1.SkCanvas.RestoreToCount(0); // Must clamp to borrowed minSaveCount
                    lease1.SkCanvas.Restore();         // Must also clamp
                    using var cyan = new SKPaint { Color = SKColors.Cyan, Style = SKPaintStyle.Fill };
                    lease1.SkCanvas.DrawRect(0, 0, 10, 10, cyan);
                    owner.LeasesCompleted++;
                }

                // Sequential second Lease() on same feature must succeed!
                using (var lease2 = feat.Lease())
                {
                    using var mag = new SKPaint { Color = SKColors.Magenta, Style = SKPaintStyle.Fill };
                    lease2.SkCanvas.DrawRect(20, 20, 10, 10, mag);
                    owner.LeasesCompleted++;
                }
            }
        }
    }
}
