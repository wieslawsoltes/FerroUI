#nullable enable
using System;
using System.Runtime.CompilerServices;
using System.Threading.Tasks;
using Avalonia.Media;
using Avalonia.Skia;
using FerroUI.Avalonia.Interop;
using FerroUI.SkiaSharp.Interop;
using SkiaSharp;

[assembly: System.Runtime.InteropServices.TypeMap<FerroClassMap>("Avalonia.Skia.ISkiaSharpApiLeaseFeature", typeof(SkiaLeaseClass), typeof(ISkiaSharpApiLeaseFeature))]

namespace Avalonia
{
    public static partial class SkiaApplicationExtensions
    {
        public static AppBuilder UseSkia(this AppBuilder builder)
        {
            FerroBackendHost.ConfiguredRenderer = FerroRenderers.Skia;
            return builder.UseRenderingSubsystem(static () =>
            {
                FerroBackendHost.Initialize(renderer: FerroRenderingBackend.Skia);
                SkiaPlatform.Initialize();
            }, "Skia");
        }
    }
}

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
            CanvasFeature.All[typeof(ISkiaSharpApiLeaseFeature)] = static () => new SkiaLease();
            if (FerroNative.IsAvailable) FerroSkiaNative.BindApiTable((nint)FerroNative.Api->SkiaApiTable(), "unified:libferroui_avalonia");
        }

        /// <summary>FerroUI has the options of its renderer.</summary>
        public static void Initialize(SkiaOptions options) { }
    }

    /// <summary>The lease in a program the library is linked into, which has it when it asks for one.</summary>
    internal sealed class SkiaLeaseClass : FerroClass
    {
        public override object Make() => new SkiaLease();
    }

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
