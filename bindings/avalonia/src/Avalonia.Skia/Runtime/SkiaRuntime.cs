#nullable enable
using System;
using System.IO;
using System.Runtime.CompilerServices;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using Avalonia.Skia;
using FerroUI.Avalonia.Interop;
using FerroUI.SkiaSharp.Interop;
using SkiaSharp;

namespace Avalonia
{
    public static partial class SkiaApplicationExtensions
    {
        public static AppBuilder UseSkia(this AppBuilder builder)
        {
            SkiaPlatform.Initialize();
            FerroBackendHost.ConfiguredRenderer = FerroRenderingBackend.Skia;
            return builder.UseRenderingSubsystem(() =>
            {
                FerroBackendHost.Initialize(renderer: FerroRenderingBackend.Skia);
                SkiaPlatform.EnsureUnifiedSkiaBound();
            }, "FerroUI.Skia");
        }
    }
}

namespace Avalonia.Skia
{
    public static unsafe partial class SkiaPlatform
    {
        private static bool s_initialized;
        public static Vector DefaultDpi { get; } = new Vector(96, 96);

#pragma warning disable CA2255
        [ModuleInitializer]
        internal static void RegisterSkiaLeaseBridge()
        {
            Initialize();
        }
#pragma warning restore CA2255

        public static void Initialize() => Initialize(new SkiaOptions());

        public static void Initialize(SkiaOptions options)
        {
            EnsureUnifiedSkiaBound();
            if (s_initialized) return;
            s_initialized = true;
            FerroCustomDrawBridge.RegisterFeatureResolver(
                typeof(ISkiaSharpApiLeaseFeature),
                static (skCanvasPtr, opacity) => skCanvasPtr != IntPtr.Zero
                    ? FerroSkiaSharpApiLeaseFeature.RentForThread(skCanvasPtr, opacity)
                    : null);
        }

        internal static void EnsureUnifiedSkiaBound()
        {
            try
            {
                if (FerroNative.IsAvailable && FerroNative.HasV3)
                {
                    var tablePtr = (nint)FerroNative.Api->SkiaApiTable();
                    if (tablePtr != IntPtr.Zero)
                        FerroSkiaNative.BindApiTable(tablePtr, "unified:libferroui_avalonia");
                }
            }
            catch
            {
                // Standalone fallback handled automatically by FerroSkiaNative.EnsureLoaded()
            }
        }
    }

    /// <summary>
    /// Zero-allocation thread-local pooled `ISkiaSharpApiLeaseFeature` + `ISkiaSharpApiLease`
    /// wrapping FerroUI's live borrowed `skia_safe::Canvas*` with `FerroSkiaRing` attached.
    /// Zero framebuffer copies, zero P/Invoke per SKCanvas draw call, flushed in ONE native call
    /// on `lease.Dispose()`.
    /// </summary>
    internal sealed unsafe class FerroSkiaSharpApiLeaseFeature : ISkiaSharpApiLeaseFeature, ISkiaSharpApiLease
    {
        [ThreadStatic]
        private static FerroSkiaSharpApiLeaseFeature? s_tlsInstance;

        private SKCanvas? _borrowedCanvas;
        private nint _canvasPtr;
        private double _currentOpacity = 1.0;

        internal static FerroSkiaSharpApiLeaseFeature RentForThread(nint skCanvasPtr, double currentOpacity)
        {
            var inst = s_tlsInstance ??= new FerroSkiaSharpApiLeaseFeature();
            inst._canvasPtr = skCanvasPtr;
            inst._currentOpacity = currentOpacity;
            return inst;
        }

        public ISkiaSharpApiLease Lease()
        {
            if (_borrowedCanvas == null)
                _borrowedCanvas = SKCanvas.CreateBorrowed(_canvasPtr);
            else
                _borrowedCanvas.RebindBorrowed(_canvasPtr);
            return this;
        }

        public SKCanvas SkCanvas => _borrowedCanvas!;
        public GRContext? GrContext => null;
        public SKSurface? SkSurface => null;
        public double CurrentOpacity => _currentOpacity;
        public ISkiaSharpPlatformGraphicsApiLease? TryLeasePlatformGraphicsApi() => null;

        public void Dispose()
        {
            if (_canvasPtr != IntPtr.Zero)
            {
                FerroSkiaRing.Current.FlushIfCanvas((void*)_canvasPtr);
                _borrowedCanvas?.RebindBorrowed(IntPtr.Zero);
            }
        }
    }

    public static partial class SkiaSharpExtensions
    {
        public static SKPath Clone(this SKPath src) => new(src);
        public static SKColor ToSKColor(this Color c) => new(c.R, c.G, c.B, c.A);
        public static SKPoint ToSKPoint(this Point p) => new((float)p.X, (float)p.Y);
        public static SKPoint ToSKPoint(this Vector p) => new((float)p.X, (float)p.Y);
        public static SKRect ToSKRect(this Rect r) => new((float)r.X, (float)r.Y, (float)(r.X + r.Width), (float)(r.Y + r.Height));
        public static SKRectI ToSKRectI(this PixelRect r) => new(r.X, r.Y, r.X + r.Width, r.Y + r.Height);
        public static Rect ToAvaloniaRect(this SKRect r) => new(r.Left, r.Top, r.Width, r.Height);
        public static PixelRect ToAvaloniaPixelRect(this SKRectI r) => new(r.Left, r.Top, r.Width, r.Height);

        public static SKRoundRect ToSKRoundRect(this RoundedRect r)
        {
            var rr = new SKRoundRect();
            rr.SetRectRadii(r.Rect.ToSKRect(), [
                new SKPoint((float)r.RadiiTopLeft.X, (float)r.RadiiTopLeft.Y),
                new SKPoint((float)r.RadiiTopRight.X, (float)r.RadiiTopRight.Y),
                new SKPoint((float)r.RadiiBottomRight.X, (float)r.RadiiBottomRight.Y),
                new SKPoint((float)r.RadiiBottomLeft.X, (float)r.RadiiBottomLeft.Y),
            ]);
            return rr;
        }

        public static SKMatrix ToSKMatrix(this Matrix m) => new(
            (float)m.M11, (float)m.M21, (float)m.M31,
            (float)m.M12, (float)m.M22, (float)m.M32,
            (float)m.M13, (float)m.M23, (float)m.M33);

        public static SKMatrix44 ToSKMatrix44(this Matrix m) => new(m.ToSKMatrix());

        public static SKStrokeCap ToSKStrokeCap(this PenLineCap cap) => cap switch
        {
            PenLineCap.Round => SKStrokeCap.Round,
            PenLineCap.Square => SKStrokeCap.Square,
            _ => SKStrokeCap.Butt,
        };

        public static SKStrokeJoin ToSKStrokeJoin(this PenLineJoin join) => join switch
        {
            PenLineJoin.Round => SKStrokeJoin.Round,
            PenLineJoin.Bevel => SKStrokeJoin.Bevel,
            _ => SKStrokeJoin.Miter,
        };

        public static SKShaderTileMode ToSKShaderTileMode(this GradientSpreadMethod m) => m switch
        {
            GradientSpreadMethod.Reflect => SKShaderTileMode.Mirror,
            GradientSpreadMethod.Repeat => SKShaderTileMode.Repeat,
            _ => SKShaderTileMode.Clamp,
        };

        public static SKBlendMode ToSKBlendMode(this BitmapBlendingMode blendingMode) => (SKBlendMode)(int)blendingMode;

        public static SKSamplingOptions ToSKSamplingOptions(this BitmapInterpolationMode interpolationMode) => interpolationMode switch
        {
            BitmapInterpolationMode.None => new SKSamplingOptions(SKFilterMode.Nearest, SKMipmapMode.None),
            BitmapInterpolationMode.LowQuality => new SKSamplingOptions(SKFilterMode.Linear, SKMipmapMode.None),
            BitmapInterpolationMode.HighQuality => new SKSamplingOptions(SKCubicResampler.Mitchell),
            _ => new SKSamplingOptions(SKFilterMode.Linear, SKMipmapMode.Linear),
        };

        public static SKColorType ToSkColorType(this PixelFormat fmt)
        {
            if (fmt == PixelFormats.Rgba8888) return SKColorType.Rgba8888;
            if (fmt == PixelFormats.Bgra8888) return SKColorType.Bgra8888;
            if (fmt == PixelFormats.Rgb565) return SKColorType.Rgb565;
            if (fmt == PixelFormats.Gray8) return SKColorType.Gray8;
            return SKColorType.Bgra8888;
        }

        public static SKAlphaType ToSkAlphaType(this AlphaFormat fmt) => fmt switch
        {
            AlphaFormat.Opaque => SKAlphaType.Opaque,
            AlphaFormat.Unpremul => SKAlphaType.Unpremul,
            _ => SKAlphaType.Premul,
        };

        public static PixelFormat? ToAvalonia(this SKColorType colorType) => colorType switch
        {
            SKColorType.Rgba8888 => PixelFormats.Rgba8888,
            SKColorType.Bgra8888 => PixelFormats.Bgra8888,
            SKColorType.Rgb565 => PixelFormats.Rgb565,
            SKColorType.Gray8 => PixelFormats.Gray8,
            _ => null,
        };

        public static PixelFormat ToPixelFormat(this SKColorType fmt) => fmt.ToAvalonia() ?? PixelFormats.Bgra8888;

        public static AlphaFormat ToAlphaFormat(this SKAlphaType fmt) => fmt switch
        {
            SKAlphaType.Opaque => AlphaFormat.Opaque,
            SKAlphaType.Unpremul => AlphaFormat.Unpremul,
            _ => AlphaFormat.Premul,
        };

        public static SKTextAlign ToSKTextAlign(this TextAlignment a) => a switch
        {
            TextAlignment.Center => SKTextAlign.Center,
            TextAlignment.Right => SKTextAlign.Right,
            _ => SKTextAlign.Left,
        };

        public static TextAlignment ToAvalonia(this SKTextAlign a) => a switch
        {
            SKTextAlign.Center => TextAlignment.Center,
            SKTextAlign.Right => TextAlignment.Right,
            _ => TextAlignment.Left,
        };

        public static SKFontStyleSlant ToSkia(this FontStyle style) => style switch
        {
            FontStyle.Italic => SKFontStyleSlant.Italic,
            FontStyle.Oblique => SKFontStyleSlant.Oblique,
            _ => SKFontStyleSlant.Upright,
        };

        public static FontStyle ToAvalonia(this SKFontStyleSlant slant) => slant switch
        {
            SKFontStyleSlant.Italic => FontStyle.Italic,
            SKFontStyleSlant.Oblique => FontStyle.Oblique,
            _ => FontStyle.Normal,
        };
    }
}

namespace Avalonia.Skia.Helpers
{
    public static partial class PixelFormatHelper
    {
        public static SKColorType ResolveColorType(PixelFormat? format)
            => format?.ToSkColorType() ?? SKImageInfo.PlatformColorType;
    }

    public static partial class ImageSavingHelper
    {
        public static void SaveImage(SKImage image, string fileName, int? quality = null)
        {
            using var fs = File.Create(fileName);
            SaveImage(image, fs, quality);
        }

        public static void SaveImage(SKImage image, Stream stream, int? quality = null)
        {
            using var data = image.Encode(SKEncodedImageFormat.Png, quality ?? 100);
            data?.SaveTo(stream);
        }
    }

    public static partial class DrawingContextHelper
    {
        public static bool TryCreateDashEffect(IPen? pen, out SKPathEffect? effect)
        {
            effect = null;
            if (pen?.DashStyle?.Dashes is not { Count: > 0 } dashes) return false;
            int count = dashes.Count;
            int len = (count & 1) == 0 ? count : count * 2;
            var intervals = new float[len];
            float thickness = (float)Math.Max(1.0, pen.Thickness);
            for (int i = 0; i < len; i++)
                intervals[i] = (float)dashes[i % count] * thickness;
            effect = SKPathEffect.CreateDash(intervals, (float)pen.DashStyle.Offset * thickness);
            return effect != null;
        }
    }
}
