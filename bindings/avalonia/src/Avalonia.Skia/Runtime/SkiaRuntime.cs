#nullable enable
using System;
using System.Threading.Tasks;
using Avalonia.Media;
using FerroUI.Avalonia.Interop;
using FerroUI.SkiaSharp.Interop;
using SkiaSharp;

namespace Avalonia
{
    public partial class SkiaOptions : IRendererOptions
    {
        void IRendererOptions.Give() => FerroNative.Check(FerroImports.SkiaOptions(MaxGpuResourceSizeBytes ?? -1, UseOpacitySaveLayer, UseStencilBuffers is { } use ? use ? 1 : 0 : -1));
    }
}

namespace Avalonia.Skia
{
    public static unsafe partial class SkiaPlatform
    {
        public static void Initialize(SkiaOptions options) => ((IRendererOptions)options).Give();
    }

    [LentBy(typeof(SkiaLease)), Metadata.Unstable]
    public partial interface ISkiaSharpApiLeaseFeature;

    /// <summary>The canvas of FerroUI from <see cref="Lease"/> until its end, for which FerroUI is asked then.</summary>
    internal sealed unsafe class SkiaLease(ImmediateDrawingContext context) : IDisposable, ISkiaSharpApiLeaseFeature, ISkiaSharpApiLease
    {
        private SKCanvas? _lent;
        private void* _canvas;

        public ISkiaSharpApiLease Lease()
        {
            double opacity;
            var canvas = FerroImports.ImmediateLease(context.Records.Drawing, &opacity);
            if (canvas == null) throw new InvalidOperationException("The underlying graphics API is currently leased");
            if (_lent is null) _lent = SKCanvas.CreateBorrowed((nint)canvas); else _lent.RebindBorrowed((nint)canvas);
            (_canvas, CurrentOpacity) = (canvas, opacity);
            return this;
        }

        public SKCanvas SkCanvas => _canvas != null ? _lent! : throw new ObjectDisposedException(nameof(ISkiaSharpApiLease));
        public double CurrentOpacity { get; private set; }
        public GRContext? GrContext => null;
        public SKSurface? SkSurface => null;
        public ISkiaSharpPlatformGraphicsApiLease? TryLeasePlatformGraphicsApi() => null;

        public void Dispose()
        {
            if (_canvas == null) return;
            FerroSkiaRing.FlushCurrentIfCanvas(_canvas);
            _lent!.InvalidateBorrowed();
            _canvas = null;
            FerroImports.ImmediateLeaseEnd(context.Records.Drawing);
        }
    }
}

namespace Avalonia.Skia.Helpers
{
    public static unsafe partial class DrawingContextHelper
    {
        public static Task RenderAsync(SKCanvas canvas, Visual visual, Rect clipRect, Vector dpi)
        {
            canvas.Flush();
            FerroCalls.CanvasRender((void*)canvas.Handle, visual.FerroHandle, (double*)&clipRect, dpi.X, dpi.Y);
            return Task.CompletedTask;
        }
    }
}
