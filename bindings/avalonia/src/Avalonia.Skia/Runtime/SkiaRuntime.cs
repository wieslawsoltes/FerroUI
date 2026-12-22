#nullable enable
using System;
using System.Runtime.CompilerServices;
using System.Threading.Tasks;
using Avalonia.Media;
using FerroUI.Avalonia.Interop;
using FerroUI.SkiaSharp.Interop;
using SkiaSharp;

[assembly: System.Runtime.InteropServices.TypeMap<FerroClassMap>("Avalonia.Skia.ISkiaSharpApiLeaseFeature", typeof(SkiaLeaseClass), typeof(ISkiaSharpApiLeaseFeature))]

namespace Avalonia.Skia
{
    public static unsafe partial class SkiaPlatform
    {
        /// <summary>SkiaSharp calls the Skia of FerroUI, and lends an application its canvas.</summary>
        [ModuleInitializer]
        internal static void Register()
        {
            // A program the library is linked into has both where it uses SkiaSharp.
            if (FerroNative.IsLinked) return;
            ImmediateDrawingContext.Features[typeof(ISkiaSharpApiLeaseFeature)] = static context => new SkiaLease(context);
            if (FerroNative.IsAvailable) FerroSkiaNative.BindApiTable((nint)FerroNative.Api->SkiaApiTable(), "unified:libferroui_avalonia");
        }
    }

    /// <summary>The lease in a program the library is linked into, which has it when it asks for one.</summary>
    internal sealed class SkiaLeaseClass : FerroClass
    {
        public override object Make() => (Func<ImmediateDrawingContext, IDisposable>)(static context => new SkiaLease(context));
    }

    /// <summary>The canvas of FerroUI for the time an operation draws: none can use it after that.</summary>
    internal sealed unsafe class SkiaLease(ImmediateDrawingContext context) : IDisposable, ISkiaSharpApiLeaseFeature, ISkiaSharpApiLease
    {
        private SKCanvas? _lent;
        private bool _isLent;

        public ISkiaSharpApiLease Lease()
        {
            ObjectDisposedException.ThrowIf(context.Canvas == 0, typeof(ISkiaSharpApiLeaseFeature));
            if (_lent is null) _lent = SKCanvas.CreateBorrowed(context.Canvas); else _lent.RebindBorrowed(context.Canvas);
            _isLent = true;
            return this;
        }

        public SKCanvas SkCanvas => _isLent ? _lent! : throw new ObjectDisposedException(nameof(ISkiaSharpApiLease));
        public double CurrentOpacity => context.Opacity;
        public GRContext? GrContext => null;
        public SKSurface? SkSurface => null;
        public ISkiaSharpPlatformGraphicsApiLease? TryLeasePlatformGraphicsApi() => null;

        public void Dispose()
        {
            if (!_isLent) return;
            _isLent = false;
            FerroSkiaRing.FlushCurrentIfCanvas((void*)context.Canvas);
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
