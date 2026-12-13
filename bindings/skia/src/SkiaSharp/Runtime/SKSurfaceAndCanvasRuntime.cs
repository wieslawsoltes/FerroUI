#nullable enable
using System;
using System.IO;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using FerroUI.SkiaSharp.Interop;

namespace SkiaSharp
{
    /// <summary>
    /// High-performance SKCanvas backed by thread-local shared-memory `FerroSkiaRing`.
    /// Works identically for owned `SKSurface.Canvas`, `new SKCanvas(SKBitmap)`,
    /// `SKPictureRecorder.RecordingCanvas`, AND live borrowed FerroUI `ISkiaApiLease` canvases
    /// (zero framebuffer copy, zero P/Invoke per draw call, single-flush replay).
    /// </summary>
    public unsafe partial class SKCanvas
    {
        private SKSurface? _ownedBackingSurface;
        private SKBitmap? _pinnedBitmap;
        private SKSurface? _parentSurface;
        private int _saveCount;
        private int _minSaveCount = 1;

        protected internal SKCanvas() : base(IntPtr.Zero, owns: false) { }

        internal SKCanvas(nint handle, bool owns, SKSurface? parentSurface = null) : base(handle, owns)
        {
            _parentSurface = parentSurface;
            int sc = handle != IntPtr.Zero
                ? (parentSurface != null ? 1 : FerroSkiaNative.Api->CanvasSaveCount((void*)handle))
                : 0;
            _saveCount = sc;
            _minSaveCount = Math.Max(1, sc);
        }

        internal void AttachOwnedBackingSurface(SKSurface surface)
        {
            _ownedBackingSurface = surface;
            Handle = (nint)FerroSkiaNative.Api->SurfaceCanvas((void*)surface.Handle);
            OwnsHandle = false;
            _saveCount = 1;
            _minSaveCount = 1;
            GC.ReRegisterForFinalize(this);
        }

        /// <summary>Creates a lightweight borrowed SKCanvas wrapping a live FerroUI `skia_safe::Canvas*`.</summary>
        internal static SKCanvas CreateBorrowed(nint rawCanvasPtr) => new(rawCanvasPtr, owns: false);

        /// <summary>Rebinds a pooled borrowed SKCanvas for zero-allocation per-frame Avalonia.Skia leases.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal void RebindBorrowed(nint rawCanvasPtr)
        {
            Handle = rawCanvasPtr;
            int sc = rawCanvasPtr != IntPtr.Zero ? FerroSkiaNative.Api->CanvasSaveCount((void*)rawCanvasPtr) : 0;
            _saveCount = sc;
            _minSaveCount = Math.Max(1, sc);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal void InvalidateBorrowed()
        {
            Handle = IntPtr.Zero;
            _saveCount = 0;
            _minSaveCount = 1;
        }

        public SKCanvas(SKBitmap bitmap) : base(IntPtr.Zero, owns: false)
        {
            if (bitmap is null) throw new ArgumentNullException(nameof(bitmap));
            var info = bitmap.Info;
            var pixels = bitmap.GetPixels();
            int rb = bitmap.RowBytes;
            if (pixels != IntPtr.Zero && rb > 0)
            {
                _pinnedBitmap = bitmap;
                _ownedBackingSurface = SKSurface.Create(info, pixels, rb);
                if (_ownedBackingSurface != null)
                {
                    Handle = (nint)FerroSkiaNative.Api->SurfaceCanvas((void*)_ownedBackingSurface.Handle);
                    _saveCount = 1;
                    _minSaveCount = 1;
                    bitmap._attachedCanvasHandle = Handle;
                    GC.ReRegisterForFinalize(this);
                }
            }
        }

        public SKSurface? Surface => _parentSurface ?? _ownedBackingSurface;

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Flush()
        {
            if (Handle != IntPtr.Zero)
                FerroSkiaRing.Current.FlushIfCanvas((void*)Handle);
        }

        public int SaveCount
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get
            {
                if (Handle == IntPtr.Zero) return 0;
                if (_saveCount > 0) return _saveCount;
                Flush();
                return _saveCount = FerroSkiaNative.Api->CanvasSaveCount((void*)Handle);
            }
        }

        public SKMatrix TotalMatrix
        {
            get
            {
                if (Handle == IntPtr.Zero) return SKMatrix.Identity;
                Flush();
                Span<float> m = stackalloc float[9];
                fixed (float* mp = m)
                {
                    if (FerroSkiaNative.Api->CanvasGetTotalMatrix((void*)Handle, mp) != 0)
                        return new SKMatrix(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8]);
                }
                return SKMatrix.Identity;
            }
        }

        public SKMatrix44 TotalMatrix44 => new(TotalMatrix);

        public SKRectI DeviceClipBounds
        {
            get { GetDeviceClipBounds(out var r); return r; }
        }

        public SKRect LocalClipBounds
        {
            get { GetLocalClipBounds(out var r); return r; }
        }

        public bool GetDeviceClipBounds(out SKRectI bounds)
        {
            bounds = SKRectI.Empty;
            if (Handle == IntPtr.Zero) return false;
            Flush();
            FerroSkiaIRectNative r;
            bool ok = FerroSkiaNative.Api->CanvasGetDeviceClipBounds((void*)Handle, &r) != 0;
            bounds = new SKRectI(r.Left, r.Top, r.Right, r.Bottom);
            return ok;
        }

        public bool GetLocalClipBounds(out SKRect bounds)
        {
            bounds = SKRect.Empty;
            if (Handle == IntPtr.Zero) return false;
            Flush();
            FerroSkiaRectNative r;
            bool ok = FerroSkiaNative.Api->CanvasGetLocalClipBounds((void*)Handle, &r) != 0;
            bounds = new SKRect(r.Left, r.Top, r.Right, r.Bottom);
            return ok;
        }

        public bool QuickReject(SKRect rect)
        {
            if (Handle == IntPtr.Zero) return true;
            Flush();
            var r = new FerroSkiaRectNative { Left = rect.Left, Top = rect.Top, Right = rect.Right, Bottom = rect.Bottom };
            return FerroSkiaNative.Api->CanvasQuickRejectRect((void*)Handle, &r) != 0;
        }

        public bool QuickReject(SKPath path)
        {
            if (Handle == IntPtr.Zero || path is null) return true;
            Flush();
            return FerroSkiaNative.Api->CanvasQuickRejectPath((void*)Handle, path.SyncNativeHandle()) != 0;
        }

        public void Discard()
        {
            if (Handle == IntPtr.Zero) return;
            Flush();
            FerroSkiaNative.Api->CanvasDiscard((void*)Handle);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Clear() => Clear(SKColors.Transparent);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Clear(SKColor color)
        {
            if (Handle != IntPtr.Zero)
                FerroSkiaRing.Current.EnqueueClear((void*)Handle, color._color);
        }

        public void Clear(SKColorF color) => Clear((SKColor)color);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawColor(SKColor color, SKBlendMode mode = SKBlendMode.Src)
        {
            if (Handle != IntPtr.Zero)
                FerroSkiaRing.Current.EnqueueDrawColor((void*)Handle, color._color, (uint)mode);
        }
        public void DrawColor(SKColorF color, SKBlendMode mode = SKBlendMode.Src) => DrawColor((SKColor)color, mode);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public int Save()
        {
            if (Handle == IntPtr.Zero) return 0;
            int prev = _saveCount > 0 ? _saveCount : _minSaveCount;
            _saveCount = prev + 1;
            FerroSkiaRing.Current.EnqueueSave((void*)Handle);
            return prev;
        }

        public int SaveLayer() => SaveLayer((SKPaint?)null);
        public int SaveLayer(SKPaint? paint)
        {
            if (Handle == IntPtr.Zero) return 0;
            int prev = _saveCount > 0 ? _saveCount : _minSaveCount;
            _saveCount = prev + 1;
            var ring = FerroSkiaRing.Current;
            void* p = paint != null ? paint.EnsureNativePaintSynced() : null;
            if (p != null) ring.Retain(paint);
            ring.EnqueueSaveLayer((void*)Handle, false, 0, 0, 0, 0, p);
            return prev;
        }
        public int SaveLayer(SKRect limit, SKPaint? paint)
        {
            if (Handle == IntPtr.Zero) return 0;
            int prev = _saveCount > 0 ? _saveCount : _minSaveCount;
            _saveCount = prev + 1;
            var ring = FerroSkiaRing.Current;
            void* p = paint != null ? paint.EnsureNativePaintSynced() : null;
            if (p != null) ring.Retain(paint);
            ring.EnqueueSaveLayer((void*)Handle, true, limit.Left, limit.Top, limit.Right, limit.Bottom, p);
            return prev;
        }
        public int SaveLayer(in SKCanvasSaveLayerRec rec)
            => rec.Bounds.HasValue ? SaveLayer(rec.Bounds.Value, rec.Paint) : SaveLayer(rec.Paint);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Restore()
        {
            if (Handle == IntPtr.Zero || _saveCount <= _minSaveCount) return;
            _saveCount--;
            FerroSkiaRing.Current.EnqueueRestore((void*)Handle);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void RestoreToCount(int count)
        {
            if (Handle == IntPtr.Zero) return;
            int target = Math.Max(_minSaveCount, count);
            if (_saveCount > 0 && target < _saveCount) _saveCount = target;
            FerroSkiaRing.Current.EnqueueRestoreToCount((void*)Handle, target);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Translate(float dx, float dy)
        {
            if (Handle != IntPtr.Zero) FerroSkiaRing.Current.EnqueueTranslate((void*)Handle, dx, dy);
        }
        public void Translate(SKPoint point) => Translate(point.X, point.Y);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Scale(float s) => Scale(s, s);
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Scale(float sx, float sy)
        {
            if (Handle != IntPtr.Zero) FerroSkiaRing.Current.EnqueueScale((void*)Handle, sx, sy);
        }
        public void Scale(SKPoint size) => Scale(size.X, size.Y);
        public void Scale(float sx, float sy, float px, float py)
        {
            Translate(px, py); Scale(sx, sy); Translate(-px, -py);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void RotateDegrees(float degrees)
        {
            if (Handle != IntPtr.Zero) FerroSkiaRing.Current.EnqueueRotate((void*)Handle, degrees, 0f, 0f);
        }
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void RotateDegrees(float degrees, float px, float py)
        {
            if (Handle != IntPtr.Zero) FerroSkiaRing.Current.EnqueueRotate((void*)Handle, degrees, px, py);
        }
        public void RotateRadians(float radians) => RotateDegrees(radians * (180f / MathF.PI));
        public void RotateRadians(float radians, float px, float py) => RotateDegrees(radians * (180f / MathF.PI), px, py);

        public void Skew(float sx, float sy)
        {
            if (Handle != IntPtr.Zero) FerroSkiaRing.Current.EnqueueSkew((void*)Handle, sx, sy);
        }
        public void Skew(SKPoint skew) => Skew(skew.X, skew.Y);

        public void Concat(in SKMatrix m)
        {
            if (Handle == IntPtr.Zero) return;
            Span<float> arr = stackalloc float[9]; m.CopyTo(arr);
            FerroSkiaRing.Current.EnqueueMatrix((void*)Handle, FerroSkiaRing.OpConcatM33, arr);
        }
        public void Concat(in SKMatrix44 m) { var m3 = m.Matrix; Concat(in m3); }

        public void SetMatrix(in SKMatrix matrix)
        {
            if (Handle == IntPtr.Zero) return;
            Span<float> arr = stackalloc float[9]; matrix.CopyTo(arr);
            FerroSkiaRing.Current.EnqueueMatrix((void*)Handle, FerroSkiaRing.OpSetMatrixM33, arr);
        }
        public void SetMatrix(SKMatrix matrix) => SetMatrix(in matrix);
        public void SetMatrix(in SKMatrix44 matrix) { var m3 = matrix.Matrix; SetMatrix(in m3); }
        public void ResetMatrix()
        {
            if (Handle != IntPtr.Zero) FerroSkiaRing.Current.EnqueueResetMatrix((void*)Handle);
        }

        public void ClipRect(SKRect rect, SKClipOperation operation = SKClipOperation.Intersect, bool antialias = false)
        {
            if (Handle != IntPtr.Zero)
                FerroSkiaRing.Current.EnqueueClipRect((void*)Handle, rect.Left, rect.Top, rect.Right, rect.Bottom, (byte)operation, antialias);
        }

        public void ClipRoundRect(SKRoundRect rect, SKClipOperation operation = SKClipOperation.Intersect, bool antialias = false)
        {
            if (Handle == IntPtr.Zero || rect is null) return;
            Span<float> rad = stackalloc float[8];
            for (int i = 0; i < 4; i++) { rad[i * 2] = rect._radii[i].X; rad[i * 2 + 1] = rect._radii[i].Y; }
            FerroSkiaRing.Current.EnqueueClipRRect((void*)Handle, rect._rect.Left, rect._rect.Top, rect._rect.Right, rect._rect.Bottom, rad, (byte)operation, antialias);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private static void* ResolvePaintForRing(FerroSkiaRing ring, SKPaint paint, out FerroSkiaInlinePaintNative pod)
        {
            void* np = paint.ResolveNativePaintIfNeeded(out pod);
            if (np != null) ring.Retain(paint);
            return np;
        }

        public void ClipPath(SKPath path, SKClipOperation operation = SKClipOperation.Intersect, bool antialias = false)
        {
            if (Handle == IntPtr.Zero || path is null) return;
            var ring = FerroSkiaRing.Current;
            ring.Retain(path);
            ring.EnqueueClipPath((void*)Handle, path.SyncNativeHandle(), (byte)operation, antialias);
        }

        public void ClipRegion(SKRegion region, SKClipOperation operation = SKClipOperation.Intersect)
        {
            if (Handle == IntPtr.Zero || region is null || region.Handle == IntPtr.Zero || !FerroSkiaNative.HasV2) return;
            Flush();
            FerroSkiaNative.Api->CanvasClipRegion((void*)Handle, (void*)region.Handle, (int)operation);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawPaint(SKPaint paint)
        {
            if (Handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.EnqueueDrawPaint((void*)Handle, in pod, np);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawRect(SKRect rect, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.EnqueueDrawRect((void*)Handle, rect.Left, rect.Top, rect.Right, rect.Bottom, in pod, np);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawRect(float x, float y, float w, float h, SKPaint paint)
            => DrawRect(new SKRect(x, y, x + w, y + h), paint);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawRoundRect(SKRect rect, float rx, float ry, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.EnqueueDrawRoundRect((void*)Handle, rect.Left, rect.Top, rect.Right, rect.Bottom, rx, ry, in pod, np);
        }
        public void DrawRoundRect(float x, float y, float w, float h, float rx, float ry, SKPaint paint)
            => DrawRoundRect(new SKRect(x, y, x + w, y + h), rx, ry, paint);
        public void DrawRoundRect(SKRect rect, SKSize r, SKPaint paint)
            => DrawRoundRect(rect, r.Width, r.Height, paint);
        public void DrawRoundRect(SKRoundRect rect, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || rect is null || paint is null) return;
            Span<float> rad = stackalloc float[8];
            for (int i = 0; i < 4; i++) { rad[i * 2] = rect._radii[i].X; rad[i * 2 + 1] = rect._radii[i].Y; }
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.EnqueueDrawRRectRadii((void*)Handle, rect._rect.Left, rect._rect.Top, rect._rect.Right, rect._rect.Bottom, rad, in pod, np);
        }

        public void DrawRoundRectDifference(SKRoundRect outer, SKRoundRect inner, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || outer is null || inner is null || paint is null || !FerroSkiaNative.HasV2) return;
            Flush();
            var oRect = new FerroSkiaRectNative { Left = outer._rect.Left, Top = outer._rect.Top, Right = outer._rect.Right, Bottom = outer._rect.Bottom };
            var iRect = new FerroSkiaRectNative { Left = inner._rect.Left, Top = inner._rect.Top, Right = inner._rect.Right, Bottom = inner._rect.Bottom };
            Span<float> oRad = stackalloc float[8];
            Span<float> iRad = stackalloc float[8];
            for (int i = 0; i < 4; i++)
            {
                oRad[i * 2] = outer._radii[i].X; oRad[i * 2 + 1] = outer._radii[i].Y;
                iRad[i * 2] = inner._radii[i].X; iRad[i * 2 + 1] = inner._radii[i].Y;
            }
            fixed (float* op = oRad)
            fixed (float* ip = iRad)
            {
                FerroSkiaNative.Api->CanvasDrawRoundRectDifference((void*)Handle, &oRect, op, &iRect, ip, paint.EnsureNativePaintSynced());
            }
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawOval(SKRect rect, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.EnqueueDrawOval((void*)Handle, rect.Left, rect.Top, rect.Right, rect.Bottom, in pod, np);
        }
        public void DrawOval(float cx, float cy, float rx, float ry, SKPaint paint)
            => DrawOval(new SKRect(cx - rx, cy - ry, cx + rx, cy + ry), paint);
        public void DrawOval(SKPoint c, SKSize r, SKPaint paint)
            => DrawOval(c.X, c.Y, r.Width, r.Height, paint);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawCircle(float cx, float cy, float radius, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.EnqueueDrawCircle((void*)Handle, cx, cy, radius, in pod, np);
        }
        public void DrawCircle(SKPoint c, float radius, SKPaint paint) => DrawCircle(c.X, c.Y, radius, paint);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawLine(float x0, float y0, float x1, float y1, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.EnqueueDrawLine((void*)Handle, x0, y0, x1, y1, in pod, np);
        }
        public void DrawLine(SKPoint p0, SKPoint p1, SKPaint paint) => DrawLine(p0.X, p0.Y, p1.X, p1.Y, paint);

        public void DrawArc(SKRect oval, float startAngle, float sweepAngle, bool useCenter, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.EnqueueDrawArc((void*)Handle, oval.Left, oval.Top, oval.Right, oval.Bottom, startAngle, sweepAngle, useCenter, in pod, np);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawPoints(SKPointMode mode, SKPoint[] points, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || points is null || points.Length == 0 || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            var floats = MemoryMarshal.Cast<SKPoint, float>(points.AsSpan());
            ring.EnqueueDrawPoints((void*)Handle, (uint)mode, floats, points.Length, in pod, np);
        }

        public void DrawPoint(float x, float y, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            Span<float> xy = stackalloc float[2];
            xy[0] = x; xy[1] = y;
            ring.EnqueueDrawPoints((void*)Handle, (uint)SKPointMode.Points, xy, 1, in pod, np);
        }
        public void DrawPoint(SKPoint p, SKPaint paint) => DrawPoint(p.X, p.Y, paint);
        public void DrawPoint(float x, float y, SKColor color)
        {
            if (Handle == IntPtr.Zero) return;
            var pod = new FerroSkiaInlinePaintNative
            {
                Color = color._color,
                Flags = ((uint)SKBlendMode.SrcOver << 6),
                StrokeWidth = 0f,
                StrokeMiter = 4f,
            };
            Span<float> xy = stackalloc float[2];
            xy[0] = x; xy[1] = y;
            FerroSkiaRing.Current.EnqueueDrawPoints((void*)Handle, (uint)SKPointMode.Points, xy, 1, in pod, null);
        }
        public void DrawPoint(SKPoint p, SKColor color) => DrawPoint(p.X, p.Y, color);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawPath(SKPath path, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || path is null || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            // Fast-path: single-contour polylines (e.g. sparklines & charts!) stream directly into FerroSkiaRing
            // with ZERO native skia_safe::Path heap allocation; oversized polylines fall back seamlessly!
            if (path.TryGetSimplePolyline(out var xy, out int count, out bool closed))
            {
                if (ring.EnqueueDrawPolyline((void*)Handle, closed, xy, count, in pod, np))
                    return;
            }
            ring.Retain(path);
            ring.EnqueueDrawPath((void*)Handle, path.SyncNativeHandle(), in pod, np);
        }

        public void DrawImage(SKImage image, float x, float y, SKSamplingOptions sampling, SKPaint? paint = null)
        {
            if (Handle == IntPtr.Zero || image is null || image.Handle == IntPtr.Zero) return;
            var ring = FerroSkiaRing.Current;
            var samp = sampling.ToNative();
            void* np = paint != null ? paint.EnsureNativePaintSynced() : null;
            ring.Retain(image);
            if (np != null) ring.Retain(paint);
            ring.EnqueueDrawImageAt((void*)Handle, (void*)image.Handle, x, y, in samp, np);
        }
        public void DrawImage(SKImage image, float x, float y, SKPaint? paint = null) => DrawImage(image, x, y, SKSamplingOptions.Default, paint);
        public void DrawImage(SKImage image, SKPoint p, SKPaint? paint = null) => DrawImage(image, p.X, p.Y, SKSamplingOptions.Default, paint);
        public void DrawImage(SKImage image, SKPoint p, SKSamplingOptions sampling, SKPaint? paint = null) => DrawImage(image, p.X, p.Y, sampling, paint);

        public void DrawImage(SKImage image, SKRect source, SKRect dest, SKSamplingOptions sampling, SKPaint? paint = null)
        {
            if (Handle == IntPtr.Zero || image is null || image.Handle == IntPtr.Zero) return;
            var ring = FerroSkiaRing.Current;
            var samp = sampling.ToNative();
            void* np = paint != null ? paint.EnsureNativePaintSynced() : null;
            ring.Retain(image);
            if (np != null) ring.Retain(paint);
            ring.EnqueueDrawImageRect((void*)Handle, (void*)image.Handle, true, source.Left, source.Top, source.Right, source.Bottom, dest.Left, dest.Top, dest.Right, dest.Bottom, in samp, np);
        }
        public void DrawImage(SKImage image, SKRect source, SKRect dest, SKPaint? paint = null) => DrawImage(image, source, dest, SKSamplingOptions.Default, paint);
        public void DrawImage(SKImage image, SKRect dest, SKSamplingOptions sampling, SKPaint? paint = null)
        {
            if (Handle == IntPtr.Zero || image is null || image.Handle == IntPtr.Zero) return;
            var ring = FerroSkiaRing.Current;
            var samp = sampling.ToNative();
            void* np = paint != null ? paint.EnsureNativePaintSynced() : null;
            ring.Retain(image);
            if (np != null) ring.Retain(paint);
            ring.EnqueueDrawImageRect((void*)Handle, (void*)image.Handle, false, 0, 0, 0, 0, dest.Left, dest.Top, dest.Right, dest.Bottom, in samp, np);
        }
        public void DrawImage(SKImage image, SKRect dest, SKPaint? paint = null) => DrawImage(image, dest, SKSamplingOptions.Default, paint);

        public void DrawBitmap(SKBitmap bitmap, float x, float y, SKPaint? paint = null)
        {
            if (Handle == IntPtr.Zero || bitmap is null || bitmap.Handle == IntPtr.Zero) return;
            bitmap.FlushAttachedCanvas();
            if (FerroSkiaNative.HasV2)
            {
                var ring = FerroSkiaRing.Current;
                var samp = SKSamplingOptions.FromFilterQuality(paint?.FilterQuality ?? SKFilterQuality.None).ToNative();
                void* np = paint != null ? paint.EnsureNativePaintSynced() : null;
                ring.Retain(bitmap);
                if (np != null) ring.Retain(paint);
                ring.EnqueueDrawBitmap((void*)Handle, (void*)bitmap.Handle, x, y, in samp, np);
                return;
            }
            using var img = SKImage.FromBitmap(bitmap);
            if (img != null) DrawImage(img, x, y, paint);
        }
        public void DrawBitmap(SKBitmap bitmap, SKPoint p, SKPaint? paint = null) => DrawBitmap(bitmap, p.X, p.Y, paint);
        public void DrawBitmap(SKBitmap bitmap, SKRect dest, SKPaint? paint = null)
        {
            if (Handle == IntPtr.Zero || bitmap is null || bitmap.Handle == IntPtr.Zero) return;
            bitmap.FlushAttachedCanvas();
            if (FerroSkiaNative.HasV2)
            {
                var ring = FerroSkiaRing.Current;
                var samp = SKSamplingOptions.FromFilterQuality(paint?.FilterQuality ?? SKFilterQuality.None).ToNative();
                void* np = paint != null ? paint.EnsureNativePaintSynced() : null;
                ring.Retain(bitmap);
                if (np != null) ring.Retain(paint);
                ring.EnqueueDrawBitmapRect((void*)Handle, (void*)bitmap.Handle, false, 0, 0, 0, 0, dest.Left, dest.Top, dest.Right, dest.Bottom, in samp, np);
                return;
            }
            using var img = SKImage.FromBitmap(bitmap);
            if (img != null) DrawImage(img, dest, paint);
        }
        public void DrawBitmap(SKBitmap bitmap, SKRect source, SKRect dest, SKPaint? paint = null)
        {
            if (Handle == IntPtr.Zero || bitmap is null || bitmap.Handle == IntPtr.Zero) return;
            bitmap.FlushAttachedCanvas();
            if (FerroSkiaNative.HasV2)
            {
                var ring = FerroSkiaRing.Current;
                var samp = SKSamplingOptions.FromFilterQuality(paint?.FilterQuality ?? SKFilterQuality.None).ToNative();
                void* np = paint != null ? paint.EnsureNativePaintSynced() : null;
                ring.Retain(bitmap);
                if (np != null) ring.Retain(paint);
                ring.EnqueueDrawBitmapRect((void*)Handle, (void*)bitmap.Handle, true, source.Left, source.Top, source.Right, source.Bottom, dest.Left, dest.Top, dest.Right, dest.Bottom, in samp, np);
                return;
            }
            using var img = SKImage.FromBitmap(bitmap);
            if (img != null) DrawImage(img, source, dest, paint);
        }

        public void DrawSurface(SKSurface surface, float x, float y, SKPaint? paint = null)
        {
            if (surface is null) return;
            using var snap = surface.Snapshot();
            if (snap != null) DrawImage(snap, x, y, paint);
        }
        public void DrawSurface(SKSurface surface, SKPoint p, SKPaint? paint = null) => DrawSurface(surface, p.X, p.Y, paint);

        public void DrawText(string text, float x, float y, SKFont font, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || string.IsNullOrEmpty(text) || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            void* fp = font != null ? font.EnsureNativeSynced() : null;
            if (fp != null) ring.Retain(font);
            if (!ring.EnqueueDrawText((void*)Handle, fp, x, y, text.AsSpan(), in pod, np))
            {
                // Oversized string fallback (> ring capacity): build SKTextBlob directly so text is never dropped.
                using var tempFont = font == null ? new SKFont() : null;
                using var blob = SKTextBlob.Create(text, font ?? tempFont!);
                if (blob != null)
                    DrawText(blob, x, y, paint);
            }
        }
        public void DrawText(string text, SKPoint p, SKFont font, SKPaint paint) => DrawText(text, p.X, p.Y, font, paint);
        public void DrawText(string text, float x, float y, SKTextAlign textAlign, SKFont font, SKPaint paint)
        {
            if (textAlign != SKTextAlign.Left && font != null && !string.IsNullOrEmpty(text))
            {
                float w = font.MeasureText(text, paint);
                x -= textAlign == SKTextAlign.Center ? w * 0.5f : w;
            }
            DrawText(text, x, y, font, paint);
        }
        public void DrawText(string text, SKPoint p, SKTextAlign textAlign, SKFont font, SKPaint paint) => DrawText(text, p.X, p.Y, textAlign, font, paint);
        public void DrawText(string text, float x, float y, SKPaint paint)
        {
            if (paint is null || string.IsNullOrEmpty(text)) return;
            var font = paint.GetOrCreateCachedFont();
            DrawText(text, x, y, paint.TextAlign, font, paint);
        }
        public void DrawText(string text, SKPoint p, SKPaint paint) => DrawText(text, p.X, p.Y, paint);

        public void DrawText(SKTextBlob text, float x, float y, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || text is null || text.Handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.Retain(text);
            ring.EnqueueDrawTextBlob((void*)Handle, (void*)text.Handle, x, y, in pod, np);
        }

        public void DrawPicture(SKPicture picture, SKPaint? paint = null)
        {
            if (Handle == IntPtr.Zero || picture is null || picture.Handle == IntPtr.Zero) return;
            var ring = FerroSkiaRing.Current;
            void* np = paint != null ? paint.EnsureNativePaintSynced() : null;
            ring.Retain(picture);
            if (np != null) ring.Retain(paint);
            ring.EnqueueDrawPicture((void*)Handle, (void*)picture.Handle, false, ReadOnlySpan<float>.Empty, np);
        }
        public void DrawPicture(SKPicture picture, in SKMatrix matrix, SKPaint? paint = null)
        {
            if (Handle == IntPtr.Zero || picture is null || picture.Handle == IntPtr.Zero) return;
            Span<float> m = stackalloc float[9]; matrix.CopyTo(m);
            var ring = FerroSkiaRing.Current;
            void* np = paint != null ? paint.EnsureNativePaintSynced() : null;
            ring.Retain(picture);
            if (np != null) ring.Retain(paint);
            ring.EnqueueDrawPicture((void*)Handle, (void*)picture.Handle, true, m, np);
        }
        public void DrawPicture(SKPicture picture, float x, float y, SKPaint? paint = null)
        {
            var m = SKMatrix.CreateTranslation(x, y);
            DrawPicture(picture, in m, paint);
        }
        public void DrawPicture(SKPicture picture, SKPoint p, SKPaint? paint = null) => DrawPicture(picture, p.X, p.Y, paint);

        public void DrawRegion(SKRegion region, SKPaint paint)
        {
            if (Handle == IntPtr.Zero || region is null || region.Handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.Retain(region);
            ring.EnqueueDrawRegion((void*)Handle, (void*)region.Handle, in pod, np);
        }

        private void CleanupBackingSurface()
        {
            Flush();
            if (_pinnedBitmap != null && _pinnedBitmap._attachedCanvasHandle == Handle)
                _pinnedBitmap._attachedCanvasHandle = IntPtr.Zero;
            if (_ownedBackingSurface != null)
            {
                _ownedBackingSurface.Dispose();
                _ownedBackingSurface = null;
            }
            _pinnedBitmap = null;
            Handle = IntPtr.Zero;
            _saveCount = 0;
            _minSaveCount = 1;
        }

        protected override void DisposeManaged() => CleanupBackingSurface();
        protected override void DisposeUnownedManaged() => CleanupBackingSurface();
    }

    public unsafe partial class SKNoDrawCanvas
    {
        public SKNoDrawCanvas(int width, int height)
        {
            var surf = SKSurface.CreateNull(Math.Max(0, width), Math.Max(0, height));
            if (surf != null)
                AttachOwnedBackingSurface(surf);
        }

        protected internal SKNoDrawCanvas() : this(0, 0) { }
    }

    public unsafe partial class SKSurface
    {
        private SKCanvas? _canvas;

        internal SKSurface(nint handle, bool owns) : base(handle, owns) { }

        public static SKSurface? Create(SKImageInfo info) => Create(info, 0);
        public static SKSurface? Create(SKImageInfo info, SKSurfaceProperties? props) => Create(info, 0);
        public static SKSurface? Create(SKImageInfo info, int rowBytes, SKSurfaceProperties? props) => Create(info, rowBytes);
        public static SKSurface? Create(SKImageInfo info, int rowBytes)
        {
            if (rowBytes < 0) return null;
            var ni = info.ToNative();
            void* h = FerroSkiaNative.Api->SurfaceNewRaster(&ni, (nuint)rowBytes);
            return h != null ? new SKSurface((nint)h, true) : null;
        }

        public static SKSurface? Create(SKImageInfo info, nint pixels, int rowBytes)
        {
            if (pixels == IntPtr.Zero || rowBytes < 0) return null;
            var ni = info.ToNative();
            void* h = FerroSkiaNative.Api->SurfaceNewRasterDirect(&ni, (byte*)pixels, (nuint)rowBytes);
            return h != null ? new SKSurface((nint)h, true) : null;
        }
        public static SKSurface? Create(SKImageInfo info, nint pixels) => Create(info, pixels, info.RowBytes);
        public static SKSurface? Create(SKImageInfo info, nint pixels, SKSurfaceProperties? props) => Create(info, pixels, info.RowBytes);
        public static SKSurface? Create(SKImageInfo info, nint pixels, int rowBytes, SKSurfaceProperties? props) => Create(info, pixels, rowBytes);
        public static SKSurface? Create(SKPixmap pixmap) => pixmap is null ? null : Create(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes);
        public static SKSurface? Create(SKPixmap pixmap, SKSurfaceProperties? props) => Create(pixmap);

        public static SKSurface? CreateNull(int width, int height)
        {
            void* h = FerroSkiaNative.Api->SurfaceNewNull(width, height);
            return h != null ? new SKSurface((nint)h, true) : null;
        }

        public SKCanvas Canvas
        {
            get
            {
                if (_canvas == null && Handle != IntPtr.Zero)
                {
                    nint c = (nint)FerroSkiaNative.Api->SurfaceCanvas((void*)Handle);
                    _canvas = new SKCanvas(c, owns: false, parentSurface: this);
                }
                return _canvas!;
            }
        }

        public void Flush()
        {
            _canvas?.Flush();
            if (Handle != IntPtr.Zero)
                FerroSkiaNative.Api->SurfaceFlush((void*)Handle);
        }
        public void Flush(bool submit, bool synchronous = false) => Flush();

        public SKImage Snapshot()
        {
            if (Handle == IntPtr.Zero) return null!;
            Flush();
            void* img = FerroSkiaNative.Api->SurfaceSnapshot((void*)Handle);
            return img != null ? new SKImage((nint)img, true) : null!;
        }

        public SKImage? Snapshot(SKRectI bounds)
        {
            if (Handle == IntPtr.Zero) return null;
            Flush();
            var b = new FerroSkiaIRectNative { Left = bounds.Left, Top = bounds.Top, Right = bounds.Right, Bottom = bounds.Bottom };
            void* img = FerroSkiaNative.Api->SurfaceSnapshotBounds((void*)Handle, &b);
            return img != null ? new SKImage((nint)img, true) : null;
        }

        /// <summary>Zero-copy direct pixel access to the raster surface backing memory.</summary>
        public SKPixmap? PeekPixels()
        {
            var pm = new SKPixmap();
            return PeekPixels(pm) ? pm : null;
        }

        public bool PeekPixels(SKPixmap pixmap)
        {
            if (Handle == IntPtr.Zero || pixmap is null) return false;
            Flush();
            byte* px;
            nuint rb;
            FerroSkiaImageInfoNative info;
            if (FerroSkiaNative.Api->SurfacePeekPixels((void*)Handle, &px, &rb, &info) == 0)
                return false;
            pixmap.Reset(SKImageInfo.FromNative(in info), (nint)px, (int)rb);
            return true;
        }

        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels, int dstRowBytes, int srcX, int srcY)
        {
            if (Handle == IntPtr.Zero || dstPixels == IntPtr.Zero || dstRowBytes < 0) return false;
            Flush();
            var ni = dstInfo.ToNative();
            return FerroSkiaNative.Api->SurfaceReadPixels((void*)Handle, &ni, (byte*)dstPixels, (nuint)dstRowBytes, srcX, srcY) != 0;
        }

        public void Draw(SKCanvas canvas, float x, float y, SKPaint? paint) => canvas?.DrawSurface(this, x, y, paint);

        protected override void DisposeManaged()
        {
            if (_canvas != null)
            {
                _canvas.Flush();
                _canvas.InvalidateBorrowed();
                _canvas = null;
            }
        }

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero)
                FerroSkiaNative.Api->SurfaceDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKPixmap
    {
        private SKImageInfo _info;
        private nint _addr;
        private int _rowBytes;

        public SKPixmap() : base(IntPtr.Zero, owns: false) { }
        public SKPixmap(SKImageInfo info, nint addr) : this(info, addr, info.RowBytes) { }
        public SKPixmap(SKImageInfo info, nint addr, int rowBytes) : base(IntPtr.Zero, owns: false)
        {
            _info = info; _addr = addr; _rowBytes = Math.Max(0, rowBytes);
        }

        public SKImageInfo Info => _info;
        public int Width => _info.Width;
        public int Height => _info.Height;
        public SKColorType ColorType => _info.ColorType;
        public SKAlphaType AlphaType => _info.AlphaType;
        public SKColorSpace? ColorSpace => _info.ColorSpace;
        public int BytesPerPixel => _info.BytesPerPixel;
        public int BitShiftPerPixel => _info.BitShiftPerPixel;
        public int RowBytes => _rowBytes;
        public long BytesSize64 => (long)_rowBytes * _info.Height;
        public int BytesSize => (int)BytesSize64;
        public SKSizeI Size => _info.Size;
        public SKRectI Rect => _info.Rect;

        public void Reset() { _info = SKImageInfo.Empty; _addr = IntPtr.Zero; _rowBytes = 0; }
        public void Reset(SKImageInfo info, nint addr, int rowBytes) { _info = info; _addr = addr; _rowBytes = Math.Max(0, rowBytes); }

        public nint GetPixels() => _addr;
        public nint GetPixels(int x, int y)
            => _addr != IntPtr.Zero ? (nint)((long)_addr + (long)y * _rowBytes + (long)x * BytesPerPixel) : IntPtr.Zero;

        public Span<byte> GetPixelSpan()
        {
            long bytes = BytesSize64;
            return _addr != IntPtr.Zero && bytes > 0 && bytes <= int.MaxValue
                ? new Span<byte>((void*)_addr, (int)bytes)
                : Span<byte>.Empty;
        }
        public Span<T> GetPixelSpan<T>() where T : unmanaged => MemoryMarshal.Cast<byte, T>(GetPixelSpan());

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal static SKColor UnpremultiplyIfNeeded(byte r, byte g, byte b, byte a, SKAlphaType alphaType)
        {
            if (alphaType == SKAlphaType.Opaque)
                return new SKColor(r, g, b, 255);
            if (alphaType == SKAlphaType.Premul && a > 0 && a < 255)
            {
                r = (byte)Math.Min(255, (r * 255 + (a >> 1)) / a);
                g = (byte)Math.Min(255, (g * 255 + (a >> 1)) / a);
                b = (byte)Math.Min(255, (b * 255 + (a >> 1)) / a);
            }
            return new SKColor(r, g, b, a);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal static void PremultiplyIfNeeded(ref byte r, ref byte g, ref byte b, byte a, SKAlphaType alphaType)
        {
            if (alphaType == SKAlphaType.Premul && a < 255)
            {
                r = (byte)((r * a + 127) / 255);
                g = (byte)((g * a + 127) / 255);
                b = (byte)((b * a + 127) / 255);
            }
        }

        public SKColor GetPixelColor(int x, int y)
        {
            if (_addr == IntPtr.Zero || x < 0 || y < 0 || x >= Width || y >= Height || _info.BytesPerPixel <= 0) return SKColors.Empty;
            byte* p = (byte*)GetPixels(x, y);
            switch (_info.ColorType)
            {
                case SKColorType.Rgba8888:
                case SKColorType.Srgba8888:
                    return UnpremultiplyIfNeeded(p[0], p[1], p[2], p[3], _info.AlphaType);
                case SKColorType.Bgra8888:
                    return UnpremultiplyIfNeeded(p[2], p[1], p[0], p[3], _info.AlphaType);
                case SKColorType.Rgb888x:
                    return new SKColor(p[0], p[1], p[2], 255);
                case SKColorType.Gray8:
                    return new SKColor(p[0], p[0], p[0], 255);
                case SKColorType.Alpha8:
                    return new SKColor(0, 0, 0, p[0]);
                case SKColorType.R8Unorm:
                    return new SKColor(p[0], 0, 0, 255);
                case SKColorType.Rg88:
                    return new SKColor(p[0], p[1], 0, 255);
                case SKColorType.Rgb565:
                    return DecodeRgb565(*(ushort*)p);
                case SKColorType.Argb4444:
                    return DecodeArgb4444(*(ushort*)p, _info.AlphaType);
                default:
                {
                    // Fallback through Skia pixel conversion so non-4-byte formats never read OOB!
                    uint rgba = 0;
                    var onePx = new SKImageInfo(1, 1, SKColorType.Rgba8888, SKAlphaType.Unpremul);
                    if (ReadPixels(onePx, (nint)(&rgba), 4, x, y))
                    {
                        byte* q = (byte*)&rgba;
                        return new SKColor(q[0], q[1], q[2], q[3]);
                    }
                    return SKColors.Empty;
                }
            }
        }

        private static SKColor DecodeRgb565(ushort v)
        {
            byte r = (byte)(((v >> 11) & 0x1F) * 255 / 31);
            byte g = (byte)(((v >> 5) & 0x3F) * 255 / 63);
            byte b = (byte)((v & 0x1F) * 255 / 31);
            return new SKColor(r, g, b, 255);
        }

        private static SKColor DecodeArgb4444(ushort v, SKAlphaType alphaType)
        {
            byte a = (byte)((v & 0xF) * 17);
            byte b = (byte)(((v >> 4) & 0xF) * 17);
            byte g = (byte)(((v >> 8) & 0xF) * 17);
            byte r = (byte)(((v >> 12) & 0xF) * 17);
            return UnpremultiplyIfNeeded(r, g, b, a, alphaType);
        }

        public SKColorF GetPixelColorF(int x, int y) => (SKColorF)GetPixelColor(x, y);
        public float GetPixelAlpha(int x, int y) => GetPixelColor(x, y).Alpha / 255f;

        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels, int dstRowBytes, int srcX, int srcY)
        {
            if (_addr == IntPtr.Zero || dstPixels == IntPtr.Zero || dstRowBytes < 0) return false;
            using var img = SKImage.FromPixelCopy(_info, _addr, _rowBytes);
            return img != null && img.ReadPixels(dstInfo, dstPixels, dstRowBytes, srcX, srcY);
        }
        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels, int dstRowBytes)
            => ReadPixels(dstInfo, dstPixels, dstRowBytes, 0, 0);
        public bool ReadPixels(SKPixmap pixmap)
            => pixmap != null && ReadPixels(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes, 0, 0);
        public bool ReadPixels(SKPixmap pixmap, int srcX, int srcY)
            => pixmap != null && ReadPixels(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes, srcX, srcY);

        public bool ScalePixels(SKPixmap destination) => ScalePixels(destination, SKSamplingOptions.Default);
        public bool ScalePixels(SKPixmap destination, SKFilterQuality quality) => ScalePixels(destination, SKSamplingOptions.FromFilterQuality(quality));
        public bool ScalePixels(SKPixmap destination, SKSamplingOptions sampling)
        {
            if (_addr == IntPtr.Zero || destination is null || destination._addr == IntPtr.Zero) return false;
            using var srcBmp = new SKBitmap(_info);
            if (!ReadPixels(srcBmp.Info, srcBmp.GetPixels(), srcBmp.RowBytes)) return false;
            return srcBmp.ScalePixels(destination, sampling);
        }

        public SKData? Encode(SKEncodedImageFormat encoder, int quality)
        {
            using var img = SKImage.FromPixelCopy(_info, _addr, _rowBytes);
            return img?.Encode(encoder, quality);
        }
        public SKData? Encode(SKPngEncoderOptions options) => Encode(SKEncodedImageFormat.Png, 100);
        public SKData? Encode(SKJpegEncoderOptions options) => Encode(SKEncodedImageFormat.Jpeg, options.Quality);
        public SKData? Encode(SKWebpEncoderOptions options) => Encode(SKEncodedImageFormat.Webp, (int)options.Quality);

        public bool Encode(Stream dst, SKEncodedImageFormat encoder, int quality)
        {
            using var d = Encode(encoder, quality);
            if (d == null) return false;
            d.SaveTo(dst);
            return true;
        }
    }

    public unsafe partial class SKImage
    {
        internal SKImage(nint handle, bool owns) : base(handle, owns) { }

        public SKImageInfo Info
        {
            get
            {
                if (Handle == IntPtr.Zero) return SKImageInfo.Empty;
                FerroSkiaImageInfoNative info;
                return FerroSkiaNative.Api->ImageGetInfo((void*)Handle, &info) != 0 ? SKImageInfo.FromNative(in info) : SKImageInfo.Empty;
            }
        }
        public int Width => Info.Width;
        public int Height => Info.Height;
        public SKColorType ColorType => Info.ColorType;
        public SKAlphaType AlphaType => Info.AlphaType;

        private static bool HasSufficientPixelBytes(SKImageInfo info, int rowBytes, int bufferLength)
        {
            if (info.Width <= 0 || info.Height <= 0 || rowBytes <= 0) return false;
            long minRow = (long)info.Width * info.BytesPerPixel;
            if (minRow <= 0 || rowBytes < minRow) return false;
            long needed = (long)(info.Height - 1) * rowBytes + minRow;
            return bufferLength >= needed;
        }

        public static SKImage? FromPixelCopy(SKImageInfo info, nint pixels, int rowBytes)
        {
            if (pixels == IntPtr.Zero || rowBytes < 0) return null;
            var ni = info.ToNative();
            void* h = FerroSkiaNative.Api->ImageFromRasterCopy(&ni, (byte*)pixels, (nuint)rowBytes);
            return h != null ? new SKImage((nint)h, true) : null;
        }
        public static SKImage? FromPixelCopy(SKImageInfo info, nint pixels) => FromPixelCopy(info, pixels, info.RowBytes);
        public static SKImage? FromPixelCopy(SKImageInfo info, byte[] pixels, int rowBytes)
        {
            if (pixels is null || !HasSufficientPixelBytes(info, rowBytes, pixels.Length)) return null;
            fixed (byte* p = pixels) return FromPixelCopy(info, (nint)p, rowBytes);
        }
        public static SKImage? FromPixelCopy(SKImageInfo info, ReadOnlySpan<byte> pixels, int rowBytes)
        {
            if (!HasSufficientPixelBytes(info, rowBytes, pixels.Length)) return null;
            fixed (byte* p = pixels) return FromPixelCopy(info, (nint)p, rowBytes);
        }
        public static SKImage? FromPixelCopy(SKPixmap pixmap) => pixmap is null ? null : FromPixelCopy(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes);
        public static SKImage? FromPixels(SKPixmap pixmap) => FromPixelCopy(pixmap);
        public static SKImage? FromPixels(SKImageInfo info, nint pixels, int rowBytes) => FromPixelCopy(info, pixels, rowBytes);

        public static SKImage? FromBitmap(SKBitmap bitmap)
        {
            if (bitmap is null || bitmap.Handle == IntPtr.Zero) return null;
            bitmap.FlushAttachedCanvas();
            void* h = FerroSkiaNative.Api->BitmapToImage((void*)bitmap.Handle);
            return h != null ? new SKImage((nint)h, true) : null;
        }

        public static SKImage? FromEncodedData(ReadOnlySpan<byte> data)
        {
            if (data.IsEmpty) return null;
            fixed (byte* p = data)
            {
                void* h = FerroSkiaNative.Api->ImageFromEncoded(p, (nuint)data.Length);
                return h != null ? new SKImage((nint)h, true) : null;
            }
        }
        public static SKImage? FromEncodedData(byte[] data) => data is null ? null : FromEncodedData((ReadOnlySpan<byte>)data);
        public static SKImage? FromEncodedData(SKData data) => data != null ? FromEncodedData(data.AsSpan()) : null;
        public static SKImage? FromEncodedData(string filename)
        {
            if (string.IsNullOrEmpty(filename) || !File.Exists(filename)) return null;
            return FromEncodedData(File.ReadAllBytes(filename));
        }
        public static SKImage? FromEncodedData(Stream stream)
        {
            if (stream is null) return null;
            if (stream is MemoryStream existingMs && existingMs.TryGetBuffer(out var seg))
            {
                long pos64 = existingMs.Position;
                if (pos64 < 0 || pos64 >= seg.Count) return null;
                int pos = (int)pos64;
                int rem = seg.Count - pos;
                existingMs.Position = seg.Count;
                return FromEncodedData(seg.AsSpan(pos, rem));
            }
            using var ms = new MemoryStream();
            stream.CopyTo(ms);
            if (ms.TryGetBuffer(out var buf))
                return FromEncodedData(buf.AsSpan(0, (int)ms.Length));
            return FromEncodedData(ms.ToArray());
        }

        public SKData? Encode() => Encode(SKEncodedImageFormat.Png, 100);
        public SKData? Encode(SKEncodedImageFormat format, int quality)
        {
            if (Handle == IntPtr.Zero) return null;
            void* d = FerroSkiaNative.Api->ImageEncode((void*)Handle, (int)format, quality);
            return d != null ? new SKData((nint)d, true) : null;
        }

        public SKPixmap? PeekPixels()
        {
            var pm = new SKPixmap();
            return PeekPixels(pm) ? pm : null;
        }

        public bool PeekPixels(SKPixmap pixmap)
        {
            if (Handle == IntPtr.Zero || pixmap is null) return false;
            byte* px; nuint rb; FerroSkiaImageInfoNative info;
            if (FerroSkiaNative.Api->ImagePeekPixels((void*)Handle, &px, &rb, &info) == 0) return false;
            pixmap.Reset(SKImageInfo.FromNative(in info), (nint)px, (int)rb);
            return true;
        }

        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels)
            => ReadPixels(dstInfo, dstPixels, dstInfo.RowBytes, 0, 0);
        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels, int dstRowBytes)
            => ReadPixels(dstInfo, dstPixels, dstRowBytes, 0, 0);
        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels, int dstRowBytes, int srcX, int srcY)
        {
            if (Handle == IntPtr.Zero || dstPixels == IntPtr.Zero || dstRowBytes < 0) return false;
            var ni = dstInfo.ToNative();
            return FerroSkiaNative.Api->ImageReadPixels((void*)Handle, &ni, (byte*)dstPixels, (nuint)dstRowBytes, srcX, srcY) != 0;
        }
        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels, int dstRowBytes, int srcX, int srcY, SKImageCachingHint cachingHint)
            => ReadPixels(dstInfo, dstPixels, dstRowBytes, srcX, srcY);
        public bool ReadPixels(SKPixmap pixmap)
            => pixmap != null && ReadPixels(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes, 0, 0);
        public bool ReadPixels(SKPixmap pixmap, int srcX, int srcY)
            => pixmap != null && ReadPixels(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes, srcX, srcY);
        public bool ReadPixels(SKPixmap pixmap, int srcX, int srcY, SKImageCachingHint cachingHint)
            => pixmap != null && ReadPixels(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes, srcX, srcY);

        public SKImage? Subset(SKRectI subset)
        {
            if (Handle == IntPtr.Zero) return null;
            var r = new FerroSkiaIRectNative { Left = subset.Left, Top = subset.Top, Right = subset.Right, Bottom = subset.Bottom };
            void* h = FerroSkiaNative.Api->ImageSubset((void*)Handle, &r);
            return h != null ? new SKImage((nint)h, true) : null;
        }

        public SKShader? ToShader() => ToShader(SKShaderTileMode.Clamp, SKShaderTileMode.Clamp, SKSamplingOptions.Default);
        public SKShader? ToShader(SKShaderTileMode tileX, SKShaderTileMode tileY) => ToShader(tileX, tileY, SKSamplingOptions.Default);
        public SKShader? ToShader(SKShaderTileMode tileX, SKShaderTileMode tileY, SKFilterQuality quality)
            => ToShader(tileX, tileY, SKSamplingOptions.FromFilterQuality(quality));
        public SKShader? ToShader(SKShaderTileMode tileX, SKShaderTileMode tileY, SKMatrix localMatrix)
            => ToShader(tileX, tileY, SKSamplingOptions.Default, localMatrix);
        public SKShader? ToShader(SKShaderTileMode tileX, SKShaderTileMode tileY, SKFilterQuality quality, SKMatrix localMatrix)
            => ToShader(tileX, tileY, SKSamplingOptions.FromFilterQuality(quality), localMatrix);
        public SKShader? ToShader(SKShaderTileMode tileX, SKShaderTileMode tileY, SKSamplingOptions sampling)
        {
            if (Handle == IntPtr.Zero) return null;
            var samp = sampling.ToNative();
            void* h = FerroSkiaNative.Api->ImageToShader((void*)Handle, (int)tileX, (int)tileY, &samp, null);
            return h != null ? new SKShader((nint)h, true) : null;
        }
        public SKShader? ToShader(SKShaderTileMode tileX, SKShaderTileMode tileY, SKSamplingOptions sampling, SKMatrix localMatrix)
        {
            if (Handle == IntPtr.Zero) return null;
            var samp = sampling.ToNative();
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->ImageToShader((void*)Handle, (int)tileX, (int)tileY, &samp, mp);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->ImageDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKBitmap
    {
        private SKImageInfo _cachedInfo;
        private int _cachedRowBytes;
        private bool _infoValid;
        internal nint _attachedCanvasHandle;

        public SKBitmap()
        {
            Handle = (nint)FerroSkiaNative.Api->BitmapNew();
        }
        internal SKBitmap(nint handle, bool owns) : base(handle, owns) { }

        public SKBitmap(SKImageInfo info) : this() => TryAllocPixels(info);
        public SKBitmap(SKImageInfo info, int rowBytes) : this() => TryAllocPixels(info, rowBytes);
        public SKBitmap(SKImageInfo info, SKBitmapAllocFlags flags) : this() => TryAllocPixels(info, flags);
        public SKBitmap(int width, int height, bool isOpaque = false)
            : this(new SKImageInfo(width, height, SKImageInfo.PlatformColorType, isOpaque ? SKAlphaType.Opaque : SKAlphaType.Premul)) { }
        public SKBitmap(int width, int height, SKColorType colorType, SKAlphaType alphaType)
            : this(new SKImageInfo(width, height, colorType, alphaType)) { }
        public SKBitmap(int width, int height, SKColorType colorType, SKAlphaType alphaType, SKColorSpace? colorspace)
            : this(new SKImageInfo(width, height, colorType, alphaType, colorspace)) { }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal void FlushAttachedCanvas()
        {
            if (_attachedCanvasHandle != IntPtr.Zero)
                FerroSkiaRing.FlushCurrentIfCanvas((void*)_attachedCanvasHandle);
        }

        private void RefreshInfoCache()
        {
            if (Handle == IntPtr.Zero)
            {
                _cachedInfo = SKImageInfo.Empty;
                _cachedRowBytes = 0;
                _infoValid = false;
                return;
            }
            FerroSkiaImageInfoNative info;
            if (FerroSkiaNative.Api->BitmapGetInfo((void*)Handle, &info) != 0)
            {
                _cachedInfo = SKImageInfo.FromNative(in info);
                _cachedRowBytes = (int)FerroSkiaNative.Api->BitmapGetRowBytes((void*)Handle);
                _infoValid = true;
            }
            else
            {
                _cachedInfo = SKImageInfo.Empty;
                _cachedRowBytes = 0;
                _infoValid = false;
            }
        }

        public bool TryAllocPixels(SKImageInfo info) => TryAllocPixels(info, 0);
        public bool TryAllocPixels(SKImageInfo info, SKBitmapAllocFlags flags)
        {
            bool ok = TryAllocPixels(info, 0);
            if (ok && (flags & SKBitmapAllocFlags.ZeroPixels) != 0)
                GetPixelSpan().Clear();
            return ok;
        }
        public bool TryAllocPixels(SKImageInfo info, int rowBytes)
        {
            if (IsDisposed || rowBytes < 0) return false;
            FlushAttachedCanvas();
            if (Handle == IntPtr.Zero) AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->BitmapNew());
            else FerroSkiaRing.FlushCurrentIfNativeRefs();
            _infoValid = false;
            var ni = info.ToNative();
            bool ok = FerroSkiaNative.Api->BitmapAllocPixels((void*)Handle, &ni, (nuint)rowBytes) != 0;
            if (ok) RefreshInfoCache();
            return ok;
        }

        public SKImageInfo Info
        {
            get
            {
                if (!_infoValid) RefreshInfoCache();
                return _cachedInfo;
            }
        }
        public int Width => Info.Width;
        public int Height => Info.Height;
        public SKColorType ColorType => Info.ColorType;
        public SKAlphaType AlphaType => Info.AlphaType;
        public int BytesPerPixel => Info.BytesPerPixel;
        public int RowBytes
        {
            get
            {
                if (!_infoValid) RefreshInfoCache();
                return _cachedRowBytes;
            }
        }
        public int ByteCount => RowBytes * Height;
        public bool IsEmpty => Width <= 0 || Height <= 0;
        public bool IsNull => GetPixelsRaw() == IntPtr.Zero;
        public bool ReadyToDraw => !IsNull && !IsEmpty;

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private nint GetPixelsRaw() => Handle != IntPtr.Zero ? (nint)FerroSkiaNative.Api->BitmapGetPixels((void*)Handle) : IntPtr.Zero;

        public nint GetPixels()
        {
            FlushAttachedCanvas();
            return GetPixelsRaw();
        }
        public nint GetPixels(out nint length) { length = (nint)((long)RowBytes * Height); return GetPixels(); }
        public Span<byte> GetPixelSpan()
        {
            var p = GetPixels();
            long bytes = (long)RowBytes * Height;
            return p != IntPtr.Zero && bytes > 0 && bytes <= int.MaxValue ? new Span<byte>((void*)p, (int)bytes) : Span<byte>.Empty;
        }
        public byte[] Bytes => GetPixelSpan().ToArray();

        public SKColor GetPixel(int x, int y)
        {
            if (Handle == IntPtr.Zero) return SKColors.Empty;
            FlushAttachedCanvas();
            return new SKColor(FerroSkiaNative.Api->BitmapGetPixel((void*)Handle, x, y));
        }
        public void SetPixel(int x, int y, SKColor color)
        {
            var info = Info;
            var px = GetPixels();
            if (px == IntPtr.Zero || x < 0 || y < 0 || x >= info.Width || y >= info.Height || info.BytesPerPixel <= 0) return;
            FerroSkiaRing.FlushCurrentIfNativeRefs();
            byte* p = (byte*)((long)px + (long)y * RowBytes + (long)x * info.BytesPerPixel);
            byte r = color.Red, g = color.Green, b = color.Blue, a = color.Alpha;
            SKPixmap.PremultiplyIfNeeded(ref r, ref g, ref b, a, info.AlphaType);
            byte effectiveA = info.AlphaType == SKAlphaType.Opaque ? (byte)255 : a;
            switch (info.ColorType)
            {
                case SKColorType.Rgba8888:
                case SKColorType.Srgba8888:
                    p[0] = r; p[1] = g; p[2] = b; p[3] = effectiveA;
                    break;
                case SKColorType.Rgb888x:
                    p[0] = r; p[1] = g; p[2] = b; p[3] = 255;
                    break;
                case SKColorType.Bgra8888:
                    p[0] = b; p[1] = g; p[2] = r; p[3] = effectiveA;
                    break;
                case SKColorType.Alpha8:
                    p[0] = a;
                    break;
                case SKColorType.Gray8:
                    p[0] = (byte)((r * 77 + g * 150 + b * 29) >> 8);
                    break;
                case SKColorType.R8Unorm:
                    p[0] = r;
                    break;
                case SKColorType.Rg88:
                    p[0] = r; p[1] = g;
                    break;
                case SKColorType.Rgb565:
                    *(ushort*)p = (ushort)(((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3));
                    break;
                case SKColorType.Argb4444:
                    *(ushort*)p = (ushort)(((r >> 4) << 12) | ((g >> 4) << 8) | ((b >> 4) << 4) | (effectiveA >> 4));
                    break;
                default:
                    if (info.BytesPerPixel >= 4)
                    {
                        p[0] = b; p[1] = g; p[2] = r; p[3] = effectiveA;
                    }
                    break;
            }
        }
        public void Erase(SKColor color)
        {
            if (Handle != IntPtr.Zero)
            {
                FlushAttachedCanvas();
                FerroSkiaRing.FlushCurrentIfNativeRefs();
                FerroSkiaNative.Api->BitmapErase((void*)Handle, color._color);
            }
        }

        public SKPixmap PeekPixels() => new(Info, GetPixels(), RowBytes);
        public bool PeekPixels(SKPixmap pixmap) { if (pixmap is null) return false; var px = GetPixels(); pixmap.Reset(Info, px, RowBytes); return px != IntPtr.Zero; }

        public bool CanCopyTo(SKColorType colorType) => !IsEmpty && colorType != SKColorType.Unknown;

        public SKBitmap? Copy() => Copy(ColorType);
        public SKBitmap? Copy(SKColorType colorType)
        {
            if (IsEmpty) return null;
            var dst = new SKBitmap();
            if (CopyTo(dst, colorType)) return dst;
            dst.Dispose();
            return null;
        }
        public bool CopyTo(SKBitmap destination) => destination != null && CopyTo(destination, ColorType);
        public bool CopyTo(SKBitmap destination, SKColorType colorType)
        {
            if (destination is null || IsEmpty || IsNull) return false;
            // Snapshot BEFORE allocating destination so self-copy (`bmp.CopyTo(bmp, ...)`) preserves source pixels!
            using var img = SKImage.FromBitmap(this);
            if (img == null) return false;
            var targetAlpha = colorType is SKColorType.Rgb565 or SKColorType.Rgb888x or SKColorType.Gray8 or SKColorType.R8Unorm or SKColorType.Rg88
                ? SKAlphaType.Opaque
                : Info.AlphaType;
            var targetInfo = Info.WithColorType(colorType).WithAlphaType(targetAlpha);
            if (!destination.TryAllocPixels(targetInfo)) return false;
            return img.ReadPixels(destination.Info, destination.GetPixels(), destination.RowBytes);
        }

        public SKBitmap? Resize(SKSizeI size, SKSamplingOptions sampling)
            => Resize(Info.WithSize(size), sampling);
        public SKBitmap? Resize(SKSizeI size, SKFilterQuality quality)
            => Resize(Info.WithSize(size), SKSamplingOptions.FromFilterQuality(quality));
        public SKBitmap? Resize(SKImageInfo info, SKFilterQuality quality)
            => Resize(info, SKSamplingOptions.FromFilterQuality(quality));
        public SKBitmap? Resize(SKImageInfo info, SKSamplingOptions sampling)
        {
            var dst = new SKBitmap(info);
            if (ScalePixels(dst, sampling)) return dst;
            dst.Dispose();
            return null;
        }

        public bool ScalePixels(SKBitmap destination, SKFilterQuality quality)
            => ScalePixels(destination, SKSamplingOptions.FromFilterQuality(quality));
        public bool ScalePixels(SKBitmap destination, SKSamplingOptions sampling)
        {
            if (Handle == IntPtr.Zero || destination is null || destination.Handle == IntPtr.Zero) return false;
            if (!FerroSkiaNative.HasV2) return false;
            FlushAttachedCanvas();
            destination.FlushAttachedCanvas();
            FerroSkiaRing.FlushCurrentIfNativeRefs();
            var samp = sampling.ToNative();
            return FerroSkiaNative.Api->BitmapScalePixels((void*)Handle, (void*)destination.Handle, &samp) != 0;
        }
        public bool ScalePixels(SKPixmap destination, SKFilterQuality quality)
            => ScalePixels(destination, SKSamplingOptions.FromFilterQuality(quality));
        public bool ScalePixels(SKPixmap destination, SKSamplingOptions sampling)
        {
            if (Handle == IntPtr.Zero || destination is null || destination.GetPixels() == IntPtr.Zero) return false;
            FlushAttachedCanvas();
            FerroSkiaRing.FlushCurrentIfNativeRefs();
            using var surf = SKSurface.Create(destination);
            using var img = SKImage.FromBitmap(this);
            if (surf == null || img == null) return false;
            surf.Canvas.Clear(SKColors.Empty);
            surf.Canvas.DrawImage(img, new SKRect(0, 0, destination.Width, destination.Height), sampling);
            surf.Flush();
            return true;
        }

        public static SKImageInfo DecodeBounds(ReadOnlySpan<byte> buffer)
        {
            using var img = SKImage.FromEncodedData(buffer);
            return img?.Info ?? SKImageInfo.Empty;
        }
        public static SKImageInfo DecodeBounds(byte[] buffer) => buffer is null ? SKImageInfo.Empty : DecodeBounds((ReadOnlySpan<byte>)buffer);
        public static SKImageInfo DecodeBounds(SKData data) => data is null ? SKImageInfo.Empty : DecodeBounds(data.AsSpan());
        public static SKImageInfo DecodeBounds(string filename)
        {
            if (string.IsNullOrEmpty(filename) || !File.Exists(filename)) return SKImageInfo.Empty;
            using var img = SKImage.FromEncodedData(filename);
            return img?.Info ?? SKImageInfo.Empty;
        }
        public static SKImageInfo DecodeBounds(Stream stream)
        {
            if (stream is null) return SKImageInfo.Empty;
            using var img = SKImage.FromEncodedData(stream);
            return img?.Info ?? SKImageInfo.Empty;
        }

        public static SKBitmap? Decode(ReadOnlySpan<byte> buffer)
        {
            if (buffer.IsEmpty) return null;
            fixed (byte* p = buffer)
            {
                void* h = FerroSkiaNative.Api->BitmapDecode(p, (nuint)buffer.Length);
                return h != null ? new SKBitmap((nint)h, true) : null;
            }
        }
        public static SKBitmap? Decode(byte[] buffer) => buffer is null ? null : Decode((ReadOnlySpan<byte>)buffer);
        public static SKBitmap? Decode(SKData data) => data != null ? Decode(data.AsSpan()) : null;
        public static SKBitmap? Decode(string filename)
        {
            if (string.IsNullOrEmpty(filename) || !File.Exists(filename)) return null;
            return Decode(File.ReadAllBytes(filename));
        }
        public static SKBitmap? Decode(Stream stream)
        {
            if (stream is null) return null;
            if (stream is MemoryStream existingMs && existingMs.TryGetBuffer(out var seg))
            {
                long pos64 = existingMs.Position;
                if (pos64 < 0 || pos64 >= seg.Count) return null;
                int pos = (int)pos64;
                int rem = seg.Count - pos;
                existingMs.Position = seg.Count;
                return Decode(seg.AsSpan(pos, rem));
            }
            using var ms = new MemoryStream();
            stream.CopyTo(ms);
            if (ms.TryGetBuffer(out var buf))
                return Decode(buf.AsSpan(0, (int)ms.Length));
            return Decode(ms.ToArray());
        }

        public SKData? Encode(SKEncodedImageFormat format, int quality)
        {
            using var img = SKImage.FromBitmap(this);
            return img?.Encode(format, quality);
        }
        public bool Encode(Stream dst, SKEncodedImageFormat format, int quality)
        {
            using var d = Encode(format, quality);
            if (d == null) return false;
            d.SaveTo(dst);
            return true;
        }

        public static SKBitmap? FromImage(SKImage image)
        {
            if (image is null) return null;
            var bmp = new SKBitmap(image.Info);
            if (image.ReadPixels(bmp.Info, bmp.GetPixels(), bmp.RowBytes)) return bmp;
            bmp.Dispose();
            return null;
        }

        public SKShader? ToShader() => ToShader(SKShaderTileMode.Clamp, SKShaderTileMode.Clamp, SKSamplingOptions.Default);
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy) => ToShader(tmx, tmy, SKSamplingOptions.Default);
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterQuality quality)
            => ToShader(tmx, tmy, SKSamplingOptions.FromFilterQuality(quality));
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKMatrix localMatrix)
            => ToShader(tmx, tmy, SKSamplingOptions.Default, localMatrix);
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterQuality quality, SKMatrix localMatrix)
            => ToShader(tmx, tmy, SKSamplingOptions.FromFilterQuality(quality), localMatrix);
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKSamplingOptions sampling)
        {
            if (Handle == IntPtr.Zero) return null;
            FlushAttachedCanvas();
            var samp = sampling.ToNative();
            void* h = FerroSkiaNative.Api->BitmapToShader((void*)Handle, (int)tmx, (int)tmy, &samp, null);
            return h != null ? new SKShader((nint)h, true) : null;
        }
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKSamplingOptions sampling, SKMatrix localMatrix)
        {
            if (Handle == IntPtr.Zero) return null;
            FlushAttachedCanvas();
            var samp = sampling.ToNative();
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->BitmapToShader((void*)Handle, (int)tmx, (int)tmy, &samp, mp);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }

        protected override void DisposeNative()
        {
            _infoValid = false;
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->BitmapDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKPicture
    {
        internal SKPicture(nint handle, bool owns) : base(handle, owns) { }

        public SKRect CullRect
        {
            get
            {
                if (Handle == IntPtr.Zero) return SKRect.Empty;
                FerroSkiaRectNative r;
                FerroSkiaNative.Api->PictureCullRect((void*)Handle, &r);
                return new SKRect(r.Left, r.Top, r.Right, r.Bottom);
            }
        }

        public void Playback(SKCanvas canvas) => canvas?.DrawPicture(this);

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->PictureDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKPictureRecorder
    {
        private SKCanvas? _recordingCanvas;

        public SKPictureRecorder()
        {
            Handle = (nint)FerroSkiaNative.Api->PictureRecorderNew();
        }

        public SKCanvas? RecordingCanvas => _recordingCanvas;

        public SKCanvas BeginRecording(SKRect cullRect, bool useRTree = false)
        {
            if (_recordingCanvas != null)
            {
                _recordingCanvas.Flush();
                _recordingCanvas.InvalidateBorrowed();
                _recordingCanvas = null;
            }
            var r = new FerroSkiaRectNative { Left = cullRect.Left, Top = cullRect.Top, Right = cullRect.Right, Bottom = cullRect.Bottom };
            nint c = FerroSkiaNative.HasV2
                ? (nint)FerroSkiaNative.Api->PictureRecorderBeginBbh((void*)Handle, &r, useRTree ? (byte)1 : (byte)0)
                : (nint)FerroSkiaNative.Api->PictureRecorderBegin((void*)Handle, &r);
            _recordingCanvas = new SKCanvas(c, owns: false);
            return _recordingCanvas;
        }
        public SKCanvas BeginRecording(SKRect cullRect) => BeginRecording(cullRect, false);

        public SKPicture? EndRecording()
        {
            if (_recordingCanvas != null)
            {
                _recordingCanvas.Flush();
                _recordingCanvas.InvalidateBorrowed();
                _recordingCanvas = null;
            }
            if (Handle == IntPtr.Zero) return null;
            void* pic = FerroSkiaNative.Api->PictureRecorderEnd((void*)Handle);
            return pic != null ? new SKPicture((nint)pic, true) : null;
        }

        protected override void DisposeManaged()
        {
            if (_recordingCanvas != null)
            {
                _recordingCanvas.Flush();
                _recordingCanvas.InvalidateBorrowed();
                _recordingCanvas = null;
            }
        }

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->PictureRecorderDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKRegion
    {
        public SKRegion()
        {
            Handle = (nint)FerroSkiaNative.Api->RegionNew();
        }
        public SKRegion(SKRectI rect) : this() => SetRect(rect);
        public SKRegion(SKRegion region) : this() { if (region != null) SetRegion(region); }
        public SKRegion(SKPath path) : this() { if (path != null) SetPath(path); }

        public bool IsEmpty => Handle == IntPtr.Zero || FerroSkiaNative.Api->RegionIsEmpty((void*)Handle) != 0;
        public SKRectI Bounds
        {
            get
            {
                if (Handle == IntPtr.Zero) return SKRectI.Empty;
                FerroSkiaIRectNative r;
                FerroSkiaNative.Api->RegionGetBounds((void*)Handle, &r);
                return new SKRectI(r.Left, r.Top, r.Right, r.Bottom);
            }
        }

        public void SetEmpty()
        {
            if (Handle != IntPtr.Zero)
            {
                FerroSkiaRing.FlushCurrentIfNativeRefs();
                FerroSkiaNative.Api->RegionSetEmpty((void*)Handle);
            }
        }
        public bool SetRect(SKRectI rect)
        {
            if (Handle == IntPtr.Zero) return false;
            FerroSkiaRing.FlushCurrentIfNativeRefs();
            var r = new FerroSkiaIRectNative { Left = rect.Left, Top = rect.Top, Right = rect.Right, Bottom = rect.Bottom };
            return FerroSkiaNative.Api->RegionSetRect((void*)Handle, &r) != 0;
        }
        public bool SetPath(SKPath path, SKRegion clip)
        {
            if (Handle == IntPtr.Zero || path is null || clip is null || clip.Handle == IntPtr.Zero) return false;
            FerroSkiaRing.FlushCurrentIfNativeRefs();
            return FerroSkiaNative.Api->RegionSetPath((void*)Handle, path.SyncNativeHandle(), (void*)clip.Handle) != 0;
        }
        public bool SetPath(SKPath path)
        {
            if (path is null) return false;
            using var clip = new SKRegion(SKRectI.Ceiling(path.Bounds));
            return SetPath(path, clip);
        }
        public bool SetRegion(SKRegion region) => Op(region, SKRegionOperation.Replace);
        public bool Op(SKRectI rect, SKRegionOperation op)
        {
            if (Handle == IntPtr.Zero) return false;
            FerroSkiaRing.FlushCurrentIfNativeRefs();
            var r = new FerroSkiaIRectNative { Left = rect.Left, Top = rect.Top, Right = rect.Right, Bottom = rect.Bottom };
            return FerroSkiaNative.Api->RegionOpRect((void*)Handle, &r, (int)op) != 0;
        }
        public bool Op(int left, int top, int right, int bottom, SKRegionOperation op) => Op(new SKRectI(left, top, right, bottom), op);
        public bool Op(SKRegion region, SKRegionOperation op)
        {
            if (Handle == IntPtr.Zero || region is null || region.Handle == IntPtr.Zero) return false;
            FerroSkiaRing.FlushCurrentIfNativeRefs();
            return FerroSkiaNative.Api->RegionOpRegion((void*)Handle, (void*)region.Handle, (int)op) != 0;
        }
        public bool Contains(int x, int y) => Handle != IntPtr.Zero && FerroSkiaNative.Api->RegionContains((void*)Handle, x, y) != 0;
        public bool Contains(SKPointI xy) => Contains(xy.X, xy.Y);

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->RegionDestroy((void*)Handle);
        }
    }
}
