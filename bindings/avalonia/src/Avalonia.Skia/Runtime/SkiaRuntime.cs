#nullable enable
using System;
using System.Threading.Tasks;
using Avalonia.Media;
using Avalonia.Skia;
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

    /// <summary>The canvas of FerroUI for the time an operation draws: none can use it after that.</summary>
    internal sealed unsafe class SkiaLease : CanvasFeature, ISkiaSharpApiLeaseFeature, ISkiaSharpApiLease
    {
        private nint _canvas;
        private SKCanvas? _lent;
        private bool _isLent;

        internal override void Begin(nint canvas, double opacity) => (_canvas, CurrentOpacity) = (canvas, opacity);
        internal override void End() { Dispose(); _canvas = 0; }

        public ISkiaSharpApiLease Lease()
        {
            ObjectDisposedException.ThrowIf(_canvas == 0, typeof(ISkiaSharpApiLeaseFeature));
            if (_lent is null) _lent = SKCanvas.CreateBorrowed(_canvas); else _lent.RebindBorrowed(_canvas);
            _isLent = true;
            return this;
        }

        public SKCanvas SkCanvas => _isLent ? _lent! : throw new ObjectDisposedException(nameof(ISkiaSharpApiLease));
        public double CurrentOpacity { get; private set; }
        public GRContext? GrContext => null;
        public SKSurface? SkSurface => null;
        public ISkiaSharpPlatformGraphicsApiLease? TryLeasePlatformGraphicsApi() => null;

        public void Dispose()
        {
            if (!_isLent) return;
            _isLent = false;
            FerroSkiaRing.FlushCurrentIfCanvas((void*)_canvas);
            _lent!.InvalidateBorrowed();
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
