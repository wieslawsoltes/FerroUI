#nullable enable
using System;
using System.IO;
using System.Runtime.CompilerServices;
using System.Threading.Tasks;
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
            FerroCustomDrawBridge.PostRenderCleanup = static skCanvasPtr =>
            {
                FerroSkiaSharpApiLeaseFeature.InvalidateAndRecycleForCanvas(skCanvasPtr);
                if (skCanvasPtr != IntPtr.Zero)
                    FerroSkiaRing.FlushCurrentIfCanvas((void*)skCanvasPtr);
            };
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
    /// Re-entrancy-safe, zero-allocation thread-local pooled `ISkiaSharpApiLeaseFeature` + `ISkiaSharpApiLease`
    /// wrapping FerroUI's live borrowed `skia_safe::Canvas*` with `FerroSkiaRing` attached.
    /// Supports sequential `using (var l1 = feat.Lease()) {} using (var l2 = feat.Lease()) {}` within one
    /// custom-draw render pass while unconditionally invalidating the borrowed `SKCanvas` in `PostRenderCleanup`
    /// so an undisposed lease can never dereference a dangling canvas pointer after `Render` returns.
    /// </summary>
    internal sealed unsafe class FerroSkiaSharpApiLeaseFeature : ISkiaSharpApiLeaseFeature, ISkiaSharpApiLease
    {
        [ThreadStatic]
        private static FerroSkiaSharpApiLeaseFeature? s_tlsPool;
        [ThreadStatic]
        private static FerroSkiaSharpApiLeaseFeature? s_activeHead;

        private FerroSkiaSharpApiLeaseFeature? _prevActive;
        private SKCanvas? _borrowedCanvas;
        private nint _canvasPtr;
        private double _currentOpacity = 1.0;
        private bool _leaseActive;

        internal static FerroSkiaSharpApiLeaseFeature RentForThread(nint skCanvasPtr, double currentOpacity)
        {
            // Reuse existing active feature for the same canvas within one custom-draw call
            if (s_activeHead is { } cur && cur._canvasPtr == skCanvasPtr)
            {
                cur._currentOpacity = currentOpacity;
                return cur;
            }
            var inst = s_tlsPool;
            s_tlsPool = null;
            inst ??= new FerroSkiaSharpApiLeaseFeature();
            inst._canvasPtr = skCanvasPtr;
            inst._currentOpacity = currentOpacity;
            inst._leaseActive = false;
            inst._prevActive = s_activeHead;
            s_activeHead = inst;
            return inst;
        }

        internal static void InvalidateAndRecycleForCanvas(nint skCanvasPtr)
        {
            if (skCanvasPtr == IntPtr.Zero) return;
            while (s_activeHead is { } head && head._canvasPtr == skCanvasPtr)
            {
                s_activeHead = head._prevActive;
                head._prevActive = null;
                try
                {
                    FerroSkiaRing.FlushCurrentIfCanvas((void*)skCanvasPtr);
                }
                finally
                {
                    head._canvasPtr = IntPtr.Zero;
                    head._leaseActive = false;
                    head._borrowedCanvas?.InvalidateBorrowed();
                    s_tlsPool ??= head;
                }
            }
        }

        public ISkiaSharpApiLease Lease()
        {
            if (_canvasPtr == IntPtr.Zero)
                throw new ObjectDisposedException(nameof(FerroSkiaSharpApiLeaseFeature));
            if (_borrowedCanvas == null)
                _borrowedCanvas = SKCanvas.CreateBorrowed(_canvasPtr);
            else
                _borrowedCanvas.RebindBorrowed(_canvasPtr);
            _leaseActive = true;
            return this;
        }

        public SKCanvas SkCanvas
        {
            get
            {
                if (!_leaseActive || _canvasPtr == IntPtr.Zero || _borrowedCanvas == null)
                    throw new ObjectDisposedException(nameof(ISkiaSharpApiLease));
                return _borrowedCanvas;
            }
        }

        public GRContext? GrContext => null;
        public SKSurface? SkSurface => null;
        public double CurrentOpacity => _currentOpacity;
        public ISkiaSharpPlatformGraphicsApiLease? TryLeasePlatformGraphicsApi() => null;

        public void Dispose()
        {
            if (!_leaseActive) return;
            _leaseActive = false;
            nint ptr = _canvasPtr;
            if (ptr != IntPtr.Zero)
            {
                FerroSkiaRing.FlushCurrentIfCanvas((void*)ptr);
            }
            _borrowedCanvas?.InvalidateBorrowed();
        }
    }
}

namespace Avalonia.Skia.Helpers
{
    public static partial class DrawingContextHelper
    {
        public static Task RenderAsync(SKCanvas canvas, Visual visual)
            => RenderAsync(canvas, visual, visual != null ? new Rect(visual.Bounds.Size) : default, SkiaPlatform.DefaultDpi);

        public static Task RenderAsync(SKCanvas canvas, Visual visual, Rect clipRect, Vector dpi)
        {
            if (canvas is null || visual is null)
                return Task.CompletedTask;
            SkiaPlatform.Initialize();
            canvas.Save();
            try
            {
                if (dpi.X > 0 && dpi.Y > 0 && (dpi.X != 96 || dpi.Y != 96))
                    canvas.Scale((float)(dpi.X / 96.0), (float)(dpi.Y / 96.0));
                if (clipRect.Width > 0 && clipRect.Height > 0)
                    canvas.ClipRect(clipRect.ToSKRect());
                using var dc = new SkiaDirectDrawingContext(canvas);
                RenderVisualTree(dc, visual);
            }
            finally
            {
                canvas.Restore();
                canvas.Flush();
            }
            return Task.CompletedTask;
        }

        private static void RenderVisualTree(SkiaDirectDrawingContext dc, Visual visual)
        {
            if (!visual.IsVisible || visual.Opacity <= 0)
                return;
            bool hasOpacity = visual.Opacity < 1.0;
            if (hasOpacity) dc.PushOpacity(visual.Opacity);
            try
            {
                visual.Render(dc);
                var children = visual.VisualChildren;
                for (int i = 0; i < children.Count; i++)
                {
                    var child = children[i];
                    var pos = child.Bounds.Position;
                    if (pos.X != 0 || pos.Y != 0)
                    {
                        using (dc.PushTransform(Matrix.CreateTranslation(pos.X, pos.Y)))
                            RenderVisualTree(dc, child);
                    }
                    else
                    {
                        RenderVisualTree(dc, child);
                    }
                }
            }
            finally
            {
                if (hasOpacity) dc.PopOpacityInternal();
            }
        }

        private sealed class SkiaDirectDrawingContext(SKCanvas canvas) : DrawingContext
        {
            private double _opacity = 1.0;
            private readonly System.Collections.Generic.Stack<double> _opacityStack = new();
            private readonly System.Collections.Generic.Stack<bool> _stateIsOpacity = new();
            private readonly SKPaint _fillPaint = new() { Style = SKPaintStyle.Fill, IsAntialias = true };
            private readonly SKPaint _strokePaint = new() { Style = SKPaintStyle.Stroke, IsAntialias = true };

            private SKColor? ResolveColor(IBrush? brush)
            {
                if (brush is ISolidColorBrush sb)
                {
                    var c = sb.Color;
                    double alphaScale = Math.Clamp(sb.Opacity * _opacity, 0.0, 1.0);
                    byte a = (byte)Math.Clamp(Math.Round(c.A * alphaScale), 0, 255);
                    return new SKColor(c.R, c.G, c.B, a);
                }
                return null;
            }

            protected override void DrawRectangleCore(IBrush? brush, IPen? pen, RoundedRect rrect, BoxShadows boxShadows = default)
            {
                var r = rrect.Rect.ToSKRect();
                bool rounded = rrect.RadiiTopLeft.X > 0 || rrect.RadiiTopLeft.Y > 0;
                if (ResolveColor(brush) is { } fill)
                {
                    _fillPaint.Color = fill;
                    if (rounded) canvas.DrawRoundRect(r, (float)rrect.RadiiTopLeft.X, (float)rrect.RadiiTopLeft.Y, _fillPaint);
                    else canvas.DrawRect(r, _fillPaint);
                }
                if (pen != null && ResolveColor(pen.Brush) is { } stroke)
                {
                    _strokePaint.Color = stroke;
                    _strokePaint.StrokeWidth = (float)pen.Thickness;
                    if (TryCreateDashEffect(pen, out var dash))
                    {
                        using (dash)
                        {
                            _strokePaint.PathEffect = dash;
                            if (rounded) canvas.DrawRoundRect(r, (float)rrect.RadiiTopLeft.X, (float)rrect.RadiiTopLeft.Y, _strokePaint);
                            else canvas.DrawRect(r, _strokePaint);
                            _strokePaint.PathEffect = null;
                        }
                    }
                    else
                    {
                        if (rounded) canvas.DrawRoundRect(r, (float)rrect.RadiiTopLeft.X, (float)rrect.RadiiTopLeft.Y, _strokePaint);
                        else canvas.DrawRect(r, _strokePaint);
                    }
                }
            }

            protected override void DrawEllipseCore(IBrush? brush, IPen? pen, Rect rect)
            {
                var r = rect.ToSKRect();
                if (ResolveColor(brush) is { } fill)
                {
                    _fillPaint.Color = fill;
                    canvas.DrawOval(r, _fillPaint);
                }
                if (pen != null && ResolveColor(pen.Brush) is { } stroke)
                {
                    _strokePaint.Color = stroke;
                    _strokePaint.StrokeWidth = (float)pen.Thickness;
                    canvas.DrawOval(r, _strokePaint);
                }
            }

            protected override void DrawLineCore(IPen pen, Point p1, Point p2)
            {
                if (pen is null || ResolveColor(pen.Brush) is not { } stroke) return;
                _strokePaint.Color = stroke;
                _strokePaint.StrokeWidth = (float)pen.Thickness;
                if (TryCreateDashEffect(pen, out var dash))
                {
                    using (dash)
                    {
                        _strokePaint.PathEffect = dash;
                        canvas.DrawLine((float)p1.X, (float)p1.Y, (float)p2.X, (float)p2.Y, _strokePaint);
                        _strokePaint.PathEffect = null;
                    }
                }
                else
                {
                    canvas.DrawLine((float)p1.X, (float)p1.Y, (float)p2.X, (float)p2.Y, _strokePaint);
                }
            }

            protected override void DrawGeometryCore(IBrush? brush, IPen? pen, Platform.IGeometryImpl geometry) { }

            protected override void DrawGeometryCore(IBrush? brush, IPen? pen, Geometry geometry)
            {
                if (geometry == null) return;
                using var path = SKPath.ParseSvgPathData(geometry.PathText);
                if (path == null) return;
                if (ResolveColor(brush) is { } fill)
                {
                    _fillPaint.Color = fill;
                    canvas.DrawPath(path, _fillPaint);
                }
                if (pen != null && ResolveColor(pen.Brush) is { } stroke)
                {
                    _strokePaint.Color = stroke;
                    _strokePaint.StrokeWidth = (float)pen.Thickness;
                    canvas.DrawPath(path, _strokePaint);
                }
            }

            public override void DrawGlyphRun(IBrush? foreground, GlyphRun glyphRun) { }

            public override void Custom(Rendering.SceneGraph.ICustomDrawOperation custom)
            {
                if (custom is null) return;
                canvas.Flush();
                nint ptr = canvas.Handle;
                try
                {
                    FerroCustomDrawBridge.RenderDispatcher?.Invoke(custom, ptr, _opacity);
                }
                finally
                {
                    FerroCustomDrawBridge.PostRenderCleanup?.Invoke(ptr);
                    custom.Dispose();
                }
            }

            protected override void PushOpacityCore(double opacity)
            {
                _opacityStack.Push(_opacity);
                _stateIsOpacity.Push(true);
                _opacity *= Math.Clamp(opacity, 0.0, 1.0);
                canvas.Save();
            }

            protected override void PopOpacityCore() => PopOpacityInternal();

            internal void PopOpacityInternal()
            {
                if (_stateIsOpacity.Count > 0) _stateIsOpacity.Pop();
                if (_opacityStack.Count > 0) _opacity = _opacityStack.Pop();
                canvas.Restore();
            }

            protected override void PushClipCore(Rect clip)
            {
                _stateIsOpacity.Push(false);
                canvas.Save();
                canvas.ClipRect(clip.ToSKRect());
            }

            protected override void PushClipCore(RoundedRect clip)
            {
                _stateIsOpacity.Push(false);
                canvas.Save();
                using var rr = clip.ToSKRoundRect();
                canvas.ClipRoundRect(rr, SKClipOperation.Intersect, true);
            }

            protected override void PopClipCore() { if (_stateIsOpacity.Count > 0) _stateIsOpacity.Pop(); canvas.Restore(); }
            protected override void PushGeometryClipCore(Geometry clip) { _stateIsOpacity.Push(false); canvas.Save(); }
            protected override void PopGeometryClipCore() { if (_stateIsOpacity.Count > 0) _stateIsOpacity.Pop(); canvas.Restore(); }
            protected override void PushOpacityMaskCore(IBrush mask, Rect bounds) { _stateIsOpacity.Push(false); canvas.Save(); }
            protected override void PopOpacityMaskCore() { if (_stateIsOpacity.Count > 0) _stateIsOpacity.Pop(); canvas.Restore(); }

            protected override void PushTransformCore(Matrix matrix)
            {
                _stateIsOpacity.Push(false);
                canvas.Save();
                var skm = matrix.ToSKMatrix();
                canvas.Concat(in skm);
            }

            protected override void PopTransformCore() { if (_stateIsOpacity.Count > 0) _stateIsOpacity.Pop(); canvas.Restore(); }
            protected override void PushRenderOptionsCore(RenderOptions renderOptions) { _stateIsOpacity.Push(false); canvas.Save(); }
            protected override void PopRenderOptionsCore() { if (_stateIsOpacity.Count > 0) _stateIsOpacity.Pop(); canvas.Restore(); }
            protected override void PushTextOptionsCore(TextOptions textOptions) { _stateIsOpacity.Push(false); canvas.Save(); }
            protected override void PopTextOptionsCore() { if (_stateIsOpacity.Count > 0) _stateIsOpacity.Pop(); canvas.Restore(); }
            protected override void PushEffectCore(IEffect effect, Rect clip) { _stateIsOpacity.Push(false); canvas.Save(); }
            protected override void PopEffectCore() { if (_stateIsOpacity.Count > 0) _stateIsOpacity.Pop(); canvas.Restore(); }
            internal override void PopStateCore()
            {
                if (_stateIsOpacity.Count > 0 && _stateIsOpacity.Pop() && _opacityStack.Count > 0)
                    _opacity = _opacityStack.Pop();
                canvas.Restore();
            }
            protected override void DisposeCore()
            {
                _fillPaint.Dispose();
                _strokePaint.Dispose();
            }
        }

        public static bool TryCreateDashEffect(IPen? pen, out SKPathEffect? effect)
        {
            effect = null;
            if (pen?.DashStyle?.Dashes is not { Count: > 0 } dashes) return false;
            int count = dashes.Count;
            int len = (count & 1) == 0 ? count : count * 2;
            var intervals = new float[len];
            float thickness = pen.Thickness > 0 ? (float)pen.Thickness : 1f;
            for (int i = 0; i < len; i++)
                intervals[i] = (float)dashes[i % count] * thickness;
            effect = SKPathEffect.CreateDash(intervals, (float)pen.DashStyle.Offset * thickness);
            return effect != null;
        }
    }
}
