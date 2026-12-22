#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Threading;
using FerroUI.SkiaSharp.Interop;

namespace SkiaSharp
{
    /// <summary>
    /// High-performance SKCanvas backed by thread-local shared-memory `FerroSkiaRing v2`.
    /// Works identically for owned `SKSurface.Canvas`, `new SKCanvas(SKBitmap)`,
    /// `SKPictureRecorder.RecordingCanvas`, AND live borrowed FerroUI `ISkiaApiLease` canvases
    /// (zero framebuffer copy, zero P/Invoke per draw call, paint delta compression, peephole
    /// transform fusion, and single-flush replay).
    /// </summary>
    public unsafe partial class SKCanvas
    {
        private SKSurface? _ownedBackingSurface;
        private SKBitmap? _pinnedBitmap;
        private SKSurface? _parentSurface;
        internal int _saveCount;
        internal int _minSaveCount = 1;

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
            _handle = (nint)FerroSkiaNative.Api->SurfaceCanvas((void*)surface._handle);
            OwnsHandle = false;
            _saveCount = 1;
            _minSaveCount = 1;
            GC.ReRegisterForFinalize(this);
        }

        internal static SKCanvas CreateBorrowed(nint rawCanvasPtr) => new(rawCanvasPtr, owns: false);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal void RebindBorrowed(nint rawCanvasPtr)
        {
            _handle = rawCanvasPtr;
            int sc = rawCanvasPtr != IntPtr.Zero ? FerroSkiaNative.Api->CanvasSaveCount((void*)rawCanvasPtr) : 0;
            _saveCount = sc;
            _minSaveCount = Math.Max(1, sc);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal void InvalidateBorrowed()
        {
            _handle = IntPtr.Zero;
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
                    _handle = (nint)FerroSkiaNative.Api->SurfaceCanvas((void*)_ownedBackingSurface._handle);
                    _saveCount = 1;
                    _minSaveCount = 1;
                    bitmap._attachedCanvasHandle = _handle;
                    GC.ReRegisterForFinalize(this);
                }
            }
        }

        public SKSurface? Surface => _parentSurface ?? _ownedBackingSurface;
        public GRRecordingContext? Context => Surface?.Context;

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Flush()
        {
            if (_handle != IntPtr.Zero)
            {
                if (SKNWayCanvas.HasActive)
                    SKNWayCanvas.FlushAllActive();
                FerroSkiaRing.FlushCurrentIfCanvas((void*)_handle);
            }
        }

        public int SaveCount
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get
            {
                if (_handle == IntPtr.Zero) return 0;
                if (_saveCount > 0) return _saveCount;
                Flush();
                return _saveCount = FerroSkiaNative.Api->CanvasSaveCount((void*)_handle);
            }
        }

        public SKMatrix TotalMatrix
        {
            get
            {
                if (_handle == IntPtr.Zero) return SKMatrix.Identity;
                Flush();
                Span<float> m = stackalloc float[9];
                fixed (float* mp = m)
                {
                    if (FerroSkiaNative.Api->CanvasGetTotalMatrix((void*)_handle, mp) != 0)
                        return new SKMatrix(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8]);
                }
                return SKMatrix.Identity;
            }
        }

        public SKMatrix44 TotalMatrix44 => new(TotalMatrix);

        public SKRectI DeviceClipBounds { get { GetDeviceClipBounds(out var r); return r; } }
        public SKRect LocalClipBounds { get { GetLocalClipBounds(out var r); return r; } }

        public bool IsClipEmpty
        {
            get
            {
                if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return true;
                Flush();
                return FerroSkiaNative.Api->CanvasIsClipEmpty((void*)_handle) != 0;
            }
        }

        public bool IsClipRect
        {
            get
            {
                if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return false;
                Flush();
                return FerroSkiaNative.Api->CanvasIsClipRect((void*)_handle) != 0;
            }
        }

        public bool GetDeviceClipBounds(out SKRectI bounds)
        {
            bounds = SKRectI.Empty;
            if (_handle == IntPtr.Zero) return false;
            Flush();
            FerroSkiaIRectNative r;
            bool ok = FerroSkiaNative.Api->CanvasGetDeviceClipBounds((void*)_handle, &r) != 0;
            bounds = new SKRectI(r.Left, r.Top, r.Right, r.Bottom);
            return ok;
        }

        public bool GetLocalClipBounds(out SKRect bounds)
        {
            bounds = SKRect.Empty;
            if (_handle == IntPtr.Zero) return false;
            Flush();
            FerroSkiaRectNative r;
            bool ok = FerroSkiaNative.Api->CanvasGetLocalClipBounds((void*)_handle, &r) != 0;
            bounds = new SKRect(r.Left, r.Top, r.Right, r.Bottom);
            return ok;
        }

        public bool QuickReject(SKRect rect)
        {
            if (_handle == IntPtr.Zero) return true;
            Flush();
            var r = new FerroSkiaRectNative { Left = rect.Left, Top = rect.Top, Right = rect.Right, Bottom = rect.Bottom };
            return FerroSkiaNative.Api->CanvasQuickRejectRect((void*)_handle, &r) != 0;
        }

        public bool QuickReject(SKPath path)
        {
            if (_handle == IntPtr.Zero || path is null) return true;
            Flush();
            return FerroSkiaNative.Api->CanvasQuickRejectPath((void*)_handle, path.SyncNativeHandle()) != 0;
        }

        public void Discard()
        {
            if (_handle == IntPtr.Zero) return;
            Flush();
            FerroSkiaNative.Api->CanvasDiscard((void*)_handle);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Clear() => Clear(SKColors.Transparent);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Clear(SKColor color)
        {
            if (_handle != IntPtr.Zero)
                FerroSkiaRing.Current.EnqueueClear((void*)_handle, color._color);
        }

        public void Clear(SKColorF color) => Clear((SKColor)color);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawColor(SKColor color, SKBlendMode mode = SKBlendMode.Src)
        {
            if (_handle != IntPtr.Zero)
                FerroSkiaRing.Current.EnqueueDrawColor((void*)_handle, color._color, (uint)mode);
        }
        public void DrawColor(SKColorF color, SKBlendMode mode = SKBlendMode.Src) => DrawColor((SKColor)color, mode);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private static void* ResolvePaintForRing(FerroSkiaRing ring, SKPaint paint, out FerroSkiaInlinePaintNative pod)
        {
            pod = paint._cachedPod;
            if (paint._effectMask == 0) return null;
            void* np = paint.EnsureNativePaintSynced(in paint._cachedPod);
            ring.Retain(paint);
            return np;
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private static void* ResolveOptionalPaintForRing(FerroSkiaRing ring, SKPaint? paint, out bool hasPaint, out FerroSkiaInlinePaintNative pod)
        {
            if (paint is null)
            {
                hasPaint = false;
                pod = default;
                return null;
            }
            hasPaint = true;
            pod = paint._cachedPod;
            if (paint._effectMask == 0) return null;
            void* np = paint.EnsureNativePaintSynced(in paint._cachedPod);
            ring.Retain(paint);
            return np;
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public int Save()
        {
            if (_handle == IntPtr.Zero) return 0;
            int prev = _saveCount > 0 ? _saveCount : _minSaveCount;
            _saveCount = prev + 1;
            FerroSkiaRing.Current.EnqueueSave((void*)_handle);
            return prev;
        }

        public int SaveLayer() => SaveLayer((SKPaint?)null);
        public int SaveLayer(SKPaint? paint)
        {
            if (_handle == IntPtr.Zero) return 0;
            int prev = _saveCount > 0 ? _saveCount : _minSaveCount;
            _saveCount = prev + 1;
            var ring = FerroSkiaRing.Current;
            void* np = ResolveOptionalPaintForRing(ring, paint, out bool hasPaint, out var pod);
            ring.EnqueueSaveLayer((void*)_handle, false, 0, 0, 0, 0, hasPaint, in pod, np);
            return prev;
        }
        public int SaveLayer(SKRect limit, SKPaint? paint)
        {
            if (_handle == IntPtr.Zero) return 0;
            int prev = _saveCount > 0 ? _saveCount : _minSaveCount;
            _saveCount = prev + 1;
            var ring = FerroSkiaRing.Current;
            void* np = ResolveOptionalPaintForRing(ring, paint, out bool hasPaint, out var pod);
            ring.EnqueueSaveLayer((void*)_handle, true, limit.Left, limit.Top, limit.Right, limit.Bottom, hasPaint, in pod, np);
            return prev;
        }
        public int SaveLayer(in SKCanvasSaveLayerRec rec)
            => rec.Bounds.HasValue ? SaveLayer(rec.Bounds.Value, rec.Paint) : SaveLayer(rec.Paint);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Restore()
        {
            if (_handle == IntPtr.Zero || _saveCount <= _minSaveCount) return;
            _saveCount--;
            FerroSkiaRing.Current.EnqueueRestore((void*)_handle);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void RestoreToCount(int count)
        {
            if (_handle == IntPtr.Zero) return;
            int target = Math.Max(_minSaveCount, count);
            if (_saveCount > 0 && target < _saveCount) _saveCount = target;
            FerroSkiaRing.Current.EnqueueRestoreToCount((void*)_handle, target);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Translate(float dx, float dy)
        {
            if (_handle != IntPtr.Zero) FerroSkiaRing.Current.EnqueueTranslate((void*)_handle, dx, dy);
        }
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Translate(SKPoint point) => Translate(point.X, point.Y);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Scale(float s) => Scale(s, s);
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Scale(float sx, float sy)
        {
            if (_handle != IntPtr.Zero) FerroSkiaRing.Current.EnqueueScale((void*)_handle, sx, sy);
        }
        public void Scale(SKPoint size) => Scale(size.X, size.Y);
        public void Scale(float sx, float sy, float px, float py)
        {
            Translate(px, py); Scale(sx, sy); Translate(-px, -py);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void RotateDegrees(float degrees)
        {
            if (_handle != IntPtr.Zero) FerroSkiaRing.Current.EnqueueRotateOrigin((void*)_handle, degrees);
        }
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void RotateDegrees(float degrees, float px, float py)
        {
            if (_handle != IntPtr.Zero) FerroSkiaRing.Current.EnqueueRotate((void*)_handle, degrees, px, py);
        }
        public void RotateRadians(float radians) => RotateDegrees(radians * (180f / MathF.PI));
        public void RotateRadians(float radians, float px, float py) => RotateDegrees(radians * (180f / MathF.PI), px, py);

        public void Skew(float sx, float sy)
        {
            if (_handle != IntPtr.Zero) FerroSkiaRing.Current.EnqueueSkew((void*)_handle, sx, sy);
        }
        public void Skew(SKPoint skew) => Skew(skew.X, skew.Y);

        public void Concat(in SKMatrix m)
        {
            if (_handle == IntPtr.Zero) return;
            Span<float> arr = stackalloc float[9]; m.CopyTo(arr);
            FerroSkiaRing.Current.EnqueueMatrix((void*)_handle, FerroSkiaRing.OpConcatM33, arr);
        }
        public void Concat(in SKMatrix44 m) { var m3 = m.Matrix; Concat(in m3); }

        public void SetMatrix(in SKMatrix matrix)
        {
            if (_handle == IntPtr.Zero) return;
            Span<float> arr = stackalloc float[9]; matrix.CopyTo(arr);
            FerroSkiaRing.Current.EnqueueMatrix((void*)_handle, FerroSkiaRing.OpSetMatrixM33, arr);
        }
        public void SetMatrix(SKMatrix matrix) => SetMatrix(in matrix);
        public void SetMatrix(in SKMatrix44 matrix) { var m3 = matrix.Matrix; SetMatrix(in m3); }
        public void ResetMatrix()
        {
            if (_handle != IntPtr.Zero) FerroSkiaRing.Current.EnqueueResetMatrix((void*)_handle);
        }

        public void ClipRect(SKRect rect, SKClipOperation operation = SKClipOperation.Intersect, bool antialias = false)
        {
            if (_handle != IntPtr.Zero)
                FerroSkiaRing.Current.EnqueueClipRect((void*)_handle, rect.Left, rect.Top, rect.Right, rect.Bottom, (byte)operation, antialias);
        }

        public void ClipRoundRect(SKRoundRect rect, SKClipOperation operation = SKClipOperation.Intersect, bool antialias = false)
        {
            if (_handle == IntPtr.Zero || rect is null) return;
            Span<float> rad = stackalloc float[8];
            for (int i = 0; i < 4; i++) { rad[i * 2] = rect._radii[i].X; rad[i * 2 + 1] = rect._radii[i].Y; }
            FerroSkiaRing.Current.EnqueueClipRRect((void*)_handle, rect._rect.Left, rect._rect.Top, rect._rect.Right, rect._rect.Bottom, rad, (byte)operation, antialias);
        }

        public void ClipPath(SKPath path, SKClipOperation operation = SKClipOperation.Intersect, bool antialias = false)
        {
            if (_handle == IntPtr.Zero || path is null) return;
            var ring = FerroSkiaRing.Current;
            ring.Retain(path);
            ring.EnqueueClipPath((void*)_handle, path.SyncNativeHandle(), (byte)operation, antialias);
        }

        public void ClipRegion(SKRegion region, SKClipOperation operation = SKClipOperation.Intersect)
        {
            if (_handle == IntPtr.Zero || region is null || region._handle == IntPtr.Zero) return;
            var ring = FerroSkiaRing.Current;
            ring.Retain(region);
            ring.EnqueueClipRegion((void*)_handle, (void*)region._handle, (uint)operation);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawPaint(SKPaint paint)
        {
            if (_handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.EnqueueDrawPaint((void*)_handle, in pod, np);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawRect(SKRect rect, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || paint is null) return;
            if (paint._effectMask == 0)
            {
                FerroSkiaRing.Current.EnqueueDrawRectInline((void*)_handle, rect.Left, rect.Top, rect.Right, rect.Bottom, in paint._cachedPod);
                return;
            }
            DrawRectNativeSlow(rect.Left, rect.Top, rect.Right, rect.Bottom, paint);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void DrawRectNativeSlow(float l, float t, float r, float b, SKPaint paint)
        {
            var ring = FerroSkiaRing.Current;
            void* np = paint.EnsureNativePaintSynced(in paint._cachedPod);
            ring.Retain(paint);
            ring.EnqueueDrawRectNative((void*)_handle, l, t, r, b, np);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawRect(float x, float y, float w, float h, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || paint is null) return;
            if (paint._effectMask == 0)
            {
                FerroSkiaRing.Current.EnqueueDrawRectInline((void*)_handle, x, y, x + w, y + h, in paint._cachedPod);
                return;
            }
            DrawRectNativeSlow(x, y, x + w, y + h, paint);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawRoundRect(SKRect rect, float rx, float ry, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || paint is null) return;
            if (paint._effectMask == 0)
            {
                FerroSkiaRing.Current.EnqueueDrawRoundRectInline((void*)_handle, rect.Left, rect.Top, rect.Right, rect.Bottom, rx, ry, in paint._cachedPod);
                return;
            }
            DrawRoundRectNativeSlow(rect.Left, rect.Top, rect.Right, rect.Bottom, rx, ry, paint);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void DrawRoundRectNativeSlow(float l, float t, float r, float b, float rx, float ry, SKPaint paint)
        {
            var ring = FerroSkiaRing.Current;
            void* np = paint.EnsureNativePaintSynced(in paint._cachedPod);
            ring.Retain(paint);
            ring.EnqueueDrawRoundRectNative((void*)_handle, l, t, r, b, rx, ry, np);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawRoundRect(float x, float y, float w, float h, float rx, float ry, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || paint is null) return;
            if (paint._effectMask == 0)
            {
                FerroSkiaRing.Current.EnqueueDrawRoundRectInline((void*)_handle, x, y, x + w, y + h, rx, ry, in paint._cachedPod);
                return;
            }
            DrawRoundRectNativeSlow(x, y, x + w, y + h, rx, ry, paint);
        }
        public void DrawRoundRect(SKRect rect, SKSize r, SKPaint paint)
            => DrawRoundRect(rect, r.Width, r.Height, paint);
        public void DrawRoundRect(SKRoundRect rect, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || rect is null || paint is null) return;
            Span<float> rad = stackalloc float[8];
            for (int i = 0; i < 4; i++) { rad[i * 2] = rect._radii[i].X; rad[i * 2 + 1] = rect._radii[i].Y; }
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.EnqueueDrawRRectRadii((void*)_handle, rect._rect.Left, rect._rect.Top, rect._rect.Right, rect._rect.Bottom, rad, in pod, np);
        }

        public void DrawRoundRectDifference(SKRoundRect outer, SKRoundRect inner, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || outer is null || inner is null || paint is null) return;
            Span<float> oRad = stackalloc float[8];
            Span<float> iRad = stackalloc float[8];
            for (int i = 0; i < 4; i++)
            {
                oRad[i * 2] = outer._radii[i].X; oRad[i * 2 + 1] = outer._radii[i].Y;
                iRad[i * 2] = inner._radii[i].X; iRad[i * 2 + 1] = inner._radii[i].Y;
            }
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.EnqueueDrawDRRect(
                (void*)_handle,
                outer._rect.Left, outer._rect.Top, outer._rect.Right, outer._rect.Bottom, oRad,
                inner._rect.Left, inner._rect.Top, inner._rect.Right, inner._rect.Bottom, iRad,
                in pod, np);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawOval(SKRect rect, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || paint is null) return;
            if (paint._effectMask == 0)
            {
                FerroSkiaRing.Current.EnqueueDrawOvalInline((void*)_handle, rect.Left, rect.Top, rect.Right, rect.Bottom, in paint._cachedPod);
                return;
            }
            DrawOvalNativeSlow(rect.Left, rect.Top, rect.Right, rect.Bottom, paint);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void DrawOvalNativeSlow(float l, float t, float r, float b, SKPaint paint)
        {
            var ring = FerroSkiaRing.Current;
            void* np = paint.EnsureNativePaintSynced(in paint._cachedPod);
            ring.Retain(paint);
            ring.EnqueueDrawOvalNative((void*)_handle, l, t, r, b, np);
        }

        public void DrawOval(float cx, float cy, float rx, float ry, SKPaint paint)
            => DrawOval(new SKRect(cx - rx, cy - ry, cx + rx, cy + ry), paint);
        public void DrawOval(SKPoint c, SKSize r, SKPaint paint)
            => DrawOval(c.X, c.Y, r.Width, r.Height, paint);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawCircle(float cx, float cy, float radius, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || paint is null) return;
            if (paint._effectMask == 0)
            {
                FerroSkiaRing.Current.EnqueueDrawCircleInline((void*)_handle, cx, cy, radius, in paint._cachedPod);
                return;
            }
            DrawCircleNativeSlow(cx, cy, radius, paint);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void DrawCircleNativeSlow(float cx, float cy, float radius, SKPaint paint)
        {
            var ring = FerroSkiaRing.Current;
            void* np = paint.EnsureNativePaintSynced(in paint._cachedPod);
            ring.Retain(paint);
            ring.EnqueueDrawCircleNative((void*)_handle, cx, cy, radius, np);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawCircle(SKPoint c, float radius, SKPaint paint) => DrawCircle(c.X, c.Y, radius, paint);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawLine(float x0, float y0, float x1, float y1, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || paint is null) return;
            if (paint._effectMask == 0)
            {
                FerroSkiaRing.Current.EnqueueDrawLineInline((void*)_handle, x0, y0, x1, y1, in paint._cachedPod);
                return;
            }
            DrawLineNativeSlow(x0, y0, x1, y1, paint);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void DrawLineNativeSlow(float x0, float y0, float x1, float y1, SKPaint paint)
        {
            var ring = FerroSkiaRing.Current;
            void* np = paint.EnsureNativePaintSynced(in paint._cachedPod);
            ring.Retain(paint);
            ring.EnqueueDrawLineNative((void*)_handle, x0, y0, x1, y1, np);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawLine(SKPoint p0, SKPoint p1, SKPaint paint) => DrawLine(p0.X, p0.Y, p1.X, p1.Y, paint);

        public void DrawArc(SKRect oval, float startAngle, float sweepAngle, bool useCenter, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.EnqueueDrawArc((void*)_handle, oval.Left, oval.Top, oval.Right, oval.Bottom, startAngle, sweepAngle, useCenter, in pod, np);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawPoints(SKPointMode mode, SKPoint[] points, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || points is null || points.Length == 0 || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            var floats = MemoryMarshal.Cast<SKPoint, float>(points.AsSpan());
            ring.EnqueueDrawPoints((void*)_handle, (uint)mode, floats, points.Length, in pod, np);
        }

        public void DrawPoint(float x, float y, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            Span<float> xy = stackalloc float[2];
            xy[0] = x; xy[1] = y;
            ring.EnqueueDrawPoints((void*)_handle, (uint)SKPointMode.Points, xy, 1, in pod, np);
        }
        public void DrawPoint(SKPoint p, SKPaint paint) => DrawPoint(p.X, p.Y, paint);
        public void DrawPoint(float x, float y, SKColor color)
        {
            if (_handle == IntPtr.Zero) return;
            var pod = new FerroSkiaInlinePaintNative
            {
                Color = color._color,
                Flags = ((uint)SKBlendMode.SrcOver << 6),
                StrokeWidth = 0f,
                StrokeMiter = 4f,
            };
            Span<float> xy = stackalloc float[2];
            xy[0] = x; xy[1] = y;
            FerroSkiaRing.Current.EnqueueDrawPoints((void*)_handle, (uint)SKPointMode.Points, xy, 1, in pod, null);
        }
        public void DrawPoint(SKPoint p, SKColor color) => DrawPoint(p.X, p.Y, color);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void DrawPath(SKPath path, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || path is null || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            // Tier 1 fastest: single-contour polyline -> `SKOP_DRAW_POLYLINE` (`sk::Path::polygon`, zero native SKPath!)
            if (path.TryGetSimplePolyline(out var xy, out int count, out bool closed))
            {
                if (ring.EnqueueDrawPolyline((void*)_handle, closed, xy, count, in pod, np))
                    return;
            }
            // Tier 2 fast: any managed-only curved/multi-contour path -> `SKOP_DRAW_RAW_PATH` (`sk::Path::raw`, zero owned native SKPath!)
            if (path.TryGetRawPathData(out int ft, out var verbs, out var rawXy, out int rawPtCount, out var conics))
            {
                if (ring.EnqueueDrawRawPath((void*)_handle, ft, verbs, rawXy, rawPtCount, conics, in pod, np))
                    return;
            }
            ring.Retain(path);
            ring.EnqueueDrawPath((void*)_handle, path.SyncNativeHandle(), in pod, np);
        }

        public void DrawImage(SKImage image, float x, float y, SKSamplingOptions sampling, SKPaint? paint = null)
        {
            if (_handle == IntPtr.Zero || image is null || image._handle == IntPtr.Zero) return;
            var ring = FerroSkiaRing.Current;
            var samp = sampling.ToNative();
            void* np = ResolveOptionalPaintForRing(ring, paint, out bool hasPaint, out var pod);
            ring.Retain(image);
            ring.EnqueueDrawImageAt((void*)_handle, (void*)image._handle, x, y, in samp, hasPaint, in pod, np);
        }
        public void DrawImage(SKImage image, float x, float y, SKPaint? paint = null) => DrawImage(image, x, y, SKSamplingOptions.Default, paint);
        public void DrawImage(SKImage image, SKPoint p, SKPaint? paint = null) => DrawImage(image, p.X, p.Y, SKSamplingOptions.Default, paint);
        public void DrawImage(SKImage image, SKPoint p, SKSamplingOptions sampling, SKPaint? paint = null) => DrawImage(image, p.X, p.Y, sampling, paint);

        public void DrawImage(SKImage image, SKRect source, SKRect dest, SKSamplingOptions sampling, SKPaint? paint = null)
        {
            if (_handle == IntPtr.Zero || image is null || image._handle == IntPtr.Zero) return;
            var ring = FerroSkiaRing.Current;
            var samp = sampling.ToNative();
            void* np = ResolveOptionalPaintForRing(ring, paint, out bool hasPaint, out var pod);
            ring.Retain(image);
            ring.EnqueueDrawImageRect((void*)_handle, (void*)image._handle, true, source.Left, source.Top, source.Right, source.Bottom, dest.Left, dest.Top, dest.Right, dest.Bottom, in samp, hasPaint, in pod, np);
        }
        public void DrawImage(SKImage image, SKRect source, SKRect dest, SKPaint? paint = null) => DrawImage(image, source, dest, SKSamplingOptions.Default, paint);
        public void DrawImage(SKImage image, SKRect dest, SKSamplingOptions sampling, SKPaint? paint = null)
        {
            if (_handle == IntPtr.Zero || image is null || image._handle == IntPtr.Zero) return;
            var ring = FerroSkiaRing.Current;
            var samp = sampling.ToNative();
            void* np = ResolveOptionalPaintForRing(ring, paint, out bool hasPaint, out var pod);
            ring.Retain(image);
            ring.EnqueueDrawImageRect((void*)_handle, (void*)image._handle, false, 0, 0, 0, 0, dest.Left, dest.Top, dest.Right, dest.Bottom, in samp, hasPaint, in pod, np);
        }
        public void DrawImage(SKImage image, SKRect dest, SKPaint? paint = null) => DrawImage(image, dest, SKSamplingOptions.Default, paint);

        public void DrawBitmap(SKBitmap bitmap, float x, float y, SKSamplingOptions sampling, SKPaint? paint = null)
        {
            if (_handle == IntPtr.Zero || bitmap is null || bitmap._handle == IntPtr.Zero) return;
            bitmap.FlushAttachedCanvas();
            var ring = FerroSkiaRing.Current;
            var samp = sampling.ToNative();
            void* np = ResolveOptionalPaintForRing(ring, paint, out bool hasPaint, out var pod);
            ring.Retain(bitmap);
            ring.EnqueueDrawBitmap((void*)_handle, (void*)bitmap._handle, x, y, in samp, hasPaint, in pod, np);
        }
        public void DrawBitmap(SKBitmap bitmap, float x, float y, SKPaint? paint = null)
            => DrawBitmap(bitmap, x, y, SKSamplingOptions.FromFilterQuality(paint?.FilterQuality ?? SKFilterQuality.None), paint);
        public void DrawBitmap(SKBitmap bitmap, SKPoint p, SKPaint? paint = null) => DrawBitmap(bitmap, p.X, p.Y, paint);
        public void DrawBitmap(SKBitmap bitmap, SKPoint p, SKSamplingOptions sampling, SKPaint? paint = null) => DrawBitmap(bitmap, p.X, p.Y, sampling, paint);

        public void DrawBitmap(SKBitmap bitmap, SKRect dest, SKSamplingOptions sampling, SKPaint? paint = null)
        {
            if (_handle == IntPtr.Zero || bitmap is null || bitmap._handle == IntPtr.Zero) return;
            bitmap.FlushAttachedCanvas();
            var ring = FerroSkiaRing.Current;
            var samp = sampling.ToNative();
            void* np = ResolveOptionalPaintForRing(ring, paint, out bool hasPaint, out var pod);
            ring.Retain(bitmap);
            ring.EnqueueDrawBitmapRect((void*)_handle, (void*)bitmap._handle, false, 0, 0, 0, 0, dest.Left, dest.Top, dest.Right, dest.Bottom, in samp, hasPaint, in pod, np);
        }
        public void DrawBitmap(SKBitmap bitmap, SKRect dest, SKPaint? paint = null)
            => DrawBitmap(bitmap, dest, SKSamplingOptions.FromFilterQuality(paint?.FilterQuality ?? SKFilterQuality.None), paint);

        public void DrawBitmap(SKBitmap bitmap, SKRect source, SKRect dest, SKSamplingOptions sampling, SKPaint? paint = null)
        {
            if (_handle == IntPtr.Zero || bitmap is null || bitmap._handle == IntPtr.Zero) return;
            bitmap.FlushAttachedCanvas();
            var ring = FerroSkiaRing.Current;
            var samp = sampling.ToNative();
            void* np = ResolveOptionalPaintForRing(ring, paint, out bool hasPaint, out var pod);
            ring.Retain(bitmap);
            ring.EnqueueDrawBitmapRect((void*)_handle, (void*)bitmap._handle, true, source.Left, source.Top, source.Right, source.Bottom, dest.Left, dest.Top, dest.Right, dest.Bottom, in samp, hasPaint, in pod, np);
        }
        public void DrawBitmap(SKBitmap bitmap, SKRect source, SKRect dest, SKPaint? paint = null)
            => DrawBitmap(bitmap, source, dest, SKSamplingOptions.FromFilterQuality(paint?.FilterQuality ?? SKFilterQuality.None), paint);

        public void DrawSurface(SKSurface surface, float x, float y, SKSamplingOptions sampling, SKPaint? paint = null)
        {
            if (_handle == IntPtr.Zero || surface is null || surface._handle == IntPtr.Zero) return;
            surface.Flush();
            var ring = FerroSkiaRing.Current;
            var samp = sampling.ToNative();
            void* np = ResolveOptionalPaintForRing(ring, paint, out bool hasPaint, out var pod);
            ring.Retain(surface);
            ring.EnqueueDrawSurface((void*)_handle, (void*)surface._handle, x, y, in samp, hasPaint, in pod, np);
        }
        public void DrawSurface(SKSurface surface, float x, float y, SKPaint? paint = null)
            => DrawSurface(surface, x, y, SKSamplingOptions.Default, paint);
        public void DrawSurface(SKSurface surface, SKPoint p, SKPaint? paint = null) => DrawSurface(surface, p.X, p.Y, paint);
        public void DrawSurface(SKSurface surface, SKPoint p, SKSamplingOptions sampling, SKPaint? paint = null) => DrawSurface(surface, p.X, p.Y, sampling, paint);

        public void DrawText(string text, float x, float y, SKFont font, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || string.IsNullOrEmpty(text) || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            void* fp = font != null ? font.EnsureNativeSynced() : null;
            if (fp != null) ring.Retain(font);
            if (!ring.EnqueueDrawText((void*)_handle, fp, x, y, text.AsSpan(), in pod, np))
            {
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
            if (_handle == IntPtr.Zero || text is null || text._handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.Retain(text);
            ring.EnqueueDrawTextBlob((void*)_handle, (void*)text._handle, x, y, in pod, np);
        }

        public void DrawPicture(SKPicture picture, SKPaint? paint = null)
        {
            if (_handle == IntPtr.Zero || picture is null || picture._handle == IntPtr.Zero) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolveOptionalPaintForRing(ring, paint, out bool hasPaint, out var pod);
            ring.Retain(picture);
            ring.EnqueueDrawPicture((void*)_handle, (void*)picture._handle, false, ReadOnlySpan<float>.Empty, hasPaint, in pod, np);
        }
        public void DrawPicture(SKPicture picture, in SKMatrix matrix, SKPaint? paint = null)
        {
            if (_handle == IntPtr.Zero || picture is null || picture._handle == IntPtr.Zero) return;
            Span<float> m = stackalloc float[9]; matrix.CopyTo(m);
            var ring = FerroSkiaRing.Current;
            void* np = ResolveOptionalPaintForRing(ring, paint, out bool hasPaint, out var pod);
            ring.Retain(picture);
            ring.EnqueueDrawPicture((void*)_handle, (void*)picture._handle, true, m, hasPaint, in pod, np);
        }
        public void DrawPicture(SKPicture picture, float x, float y, SKPaint? paint = null)
        {
            var m = SKMatrix.CreateTranslation(x, y);
            DrawPicture(picture, in m, paint);
        }
        public void DrawPicture(SKPicture picture, SKPoint p, SKPaint? paint = null) => DrawPicture(picture, p.X, p.Y, paint);

        public void DrawDrawable(SKDrawable drawable, in SKMatrix matrix) => drawable?.Draw(this, in matrix);
        public void DrawDrawable(SKDrawable drawable, float x, float y) => drawable?.Draw(this, x, y);
        public void DrawDrawable(SKDrawable drawable, SKPoint p) => drawable?.Draw(this, p.X, p.Y);

        public void DrawRegion(SKRegion region, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || region is null || region._handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.Retain(region);
            ring.EnqueueDrawRegion((void*)_handle, (void*)region._handle, in pod, np);
        }

        public void DrawVertices(SKVertices vertices, SKBlendMode mode, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || vertices is null || vertices._handle == IntPtr.Zero || paint is null) return;
            var ring = FerroSkiaRing.Current;
            void* np = ResolvePaintForRing(ring, paint, out var pod);
            ring.Retain(vertices);
            ring.EnqueueDrawVertices((void*)_handle, (void*)vertices._handle, (uint)mode, in pod, np);
        }
        public void DrawVertices(SKVertexMode vmode, SKPoint[] vertices, SKColor[]? colors, SKPaint paint)
            => DrawVertices(vmode, vertices, null, colors, SKBlendMode.Modulate, null, paint);
        public void DrawVertices(SKVertexMode vmode, SKPoint[] vertices, SKPoint[]? texs, SKColor[]? colors, SKPaint paint)
            => DrawVertices(vmode, vertices, texs, colors, SKBlendMode.Modulate, null, paint);
        public void DrawVertices(SKVertexMode vmode, SKPoint[] vertices, SKPoint[]? texs, SKColor[]? colors, ushort[]? indices, SKPaint paint)
            => DrawVertices(vmode, vertices, texs, colors, SKBlendMode.Modulate, indices, paint);
        public void DrawVertices(SKVertexMode vmode, SKPoint[] vertices, SKPoint[]? texs, SKColor[]? colors, SKBlendMode mode, ushort[]? indices, SKPaint paint)
        {
            if (vertices is null || paint is null) return;
            using var v = SKVertices.CreateCopy(vmode, vertices, texs, colors, indices);
            if (v != null) DrawVertices(v, mode, paint);
        }

        public void DrawMesh(SKMesh mesh, SKPaint paint) => DrawMesh(mesh, null, paint);
        public void DrawMesh(SKMesh mesh, SKBlender? blender, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || mesh is null || !mesh.IsValid || paint is null) return;
            var verts = mesh.GetOrBuildVertices();
            if (verts != null)
            {
                var mode = blender?._blendMode ?? (paint.Shader != null ? SKBlendMode.Modulate : SKBlendMode.Dst);
                DrawVertices(verts, mode, paint);
                return;
            }
            if (!mesh.Bounds.IsEmpty)
                DrawRect(mesh.Bounds, paint);
        }

        public void DrawAtlas(SKImage atlas, SKRect[] sprites, SKRotationScaleMatrix[] transforms, SKPaint? paint = null)
            => DrawAtlas(atlas, sprites, transforms, null, SKBlendMode.Dst, SKSamplingOptions.Default, SKRect.Empty, paint);
        public void DrawAtlas(SKImage atlas, SKRect[] sprites, SKRotationScaleMatrix[] transforms, SKSamplingOptions sampling, SKPaint? paint = null)
            => DrawAtlas(atlas, sprites, transforms, null, SKBlendMode.Dst, sampling, SKRect.Empty, paint);
        public void DrawAtlas(SKImage atlas, SKRect[] sprites, SKRotationScaleMatrix[] transforms, SKColor[]? colors, SKBlendMode mode, SKPaint? paint = null)
            => DrawAtlas(atlas, sprites, transforms, colors, mode, SKSamplingOptions.Default, SKRect.Empty, paint);
        public void DrawAtlas(SKImage atlas, SKRect[] sprites, SKRotationScaleMatrix[] transforms, SKColor[]? colors, SKBlendMode mode, SKSamplingOptions sampling, SKPaint? paint = null)
            => DrawAtlas(atlas, sprites, transforms, colors, mode, sampling, SKRect.Empty, paint);
        public void DrawAtlas(SKImage atlas, SKRect[] sprites, SKRotationScaleMatrix[] transforms, SKColor[]? colors, SKBlendMode mode, SKRect cullRect, SKPaint? paint = null)
            => DrawAtlas(atlas, sprites, transforms, colors, mode, SKSamplingOptions.Default, cullRect, paint);
        public void DrawAtlas(SKImage atlas, SKRect[] sprites, SKRotationScaleMatrix[] transforms, SKColor[]? colors, SKBlendMode mode, SKSamplingOptions sampling, SKRect cullRect, SKPaint? paint = null)
        {
            if (_handle == IntPtr.Zero || atlas is null || atlas._handle == IntPtr.Zero || sprites is null || transforms is null || !FerroSkiaNative.HasV3) return;
            int n = Math.Min(sprites.Length, transforms.Length);
            if (n <= 0) return;
            Flush();
            var samp = sampling.ToNative();
            var cr = new FerroSkiaRectNative { Left = cullRect.Left, Top = cullRect.Top, Right = cullRect.Right, Bottom = cullRect.Bottom };
            void* np = paint != null ? paint.EnsureNativePaintSynced() : null;
            var xforms = MemoryMarshal.Cast<SKRotationScaleMatrix, float>(transforms.AsSpan(0, n));
            fixed (float* xp = xforms)
            fixed (SKRect* sp = sprites)
            fixed (SKColor* cp = colors != null && colors.Length >= n ? colors : null)
            {
                FerroSkiaNative.Api->CanvasDrawAtlas((void*)_handle, (void*)atlas._handle, xp, (FerroSkiaRectNative*)sp, (uint*)cp, n, (int)mode, &samp, cullRect.IsEmpty ? null : &cr, np);
            }
        }

        public void DrawPatch(SKPoint[] cubics, SKColor[]? colors, SKPoint[]? texCoords, SKPaint paint)
            => DrawPatch(cubics, colors, texCoords, SKBlendMode.Modulate, paint);
        public void DrawPatch(SKPoint[] cubics, SKColor[]? colors, SKPoint[]? texCoords, SKBlendMode mode, SKPaint paint)
        {
            if (_handle == IntPtr.Zero || cubics is null || cubics.Length < 12 || paint is null || !FerroSkiaNative.HasV3) return;
            Flush();
            var cubFloats = MemoryMarshal.Cast<SKPoint, float>(cubics.AsSpan(0, 12));
            var texFloats = texCoords != null && texCoords.Length >= 4 ? MemoryMarshal.Cast<SKPoint, float>(texCoords.AsSpan(0, 4)) : ReadOnlySpan<float>.Empty;
            fixed (float* cf = cubFloats)
            fixed (SKColor* cp = colors != null && colors.Length >= 4 ? colors : null)
            fixed (float* tf = texFloats)
            {
                FerroSkiaNative.Api->CanvasDrawPatch((void*)_handle, cf, (uint*)cp, texFloats.IsEmpty ? null : tf, (int)mode, paint.EnsureNativePaintSynced());
            }
        }

        private void CleanupBackingSurface()
        {
            Flush();
            if (_pinnedBitmap != null && _pinnedBitmap._attachedCanvasHandle == _handle)
                _pinnedBitmap._attachedCanvasHandle = IntPtr.Zero;
            if (_ownedBackingSurface != null)
            {
                _ownedBackingSurface.Dispose();
                _ownedBackingSurface = null;
            }
            _pinnedBitmap = null;
            _handle = IntPtr.Zero;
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

        protected internal SKNoDrawCanvas() : base() { }
    }

    public unsafe partial class SKNWayCanvas
    {
        private static int s_activeCount;
        [ThreadStatic] private static List<SKNWayCanvas>? t_active;
        [ThreadStatic] private static bool t_flushing;

        internal static bool HasActive => Volatile.Read(ref s_activeCount) != 0;

        private readonly List<SKCanvas> _targets = new();
        private readonly SKRect _bounds;
        private SKPictureRecorder? _recorder;
        private bool _registered;

        public SKNWayCanvas(int width, int height) : base()
        {
            _bounds = new SKRect(0, 0, width > 0 ? width : 16384f, height > 0 ? height : 16384f);
            _recorder = new SKPictureRecorder();
            BeginNextRecording();
            var list = t_active ??= new List<SKNWayCanvas>(4);
            list.Add(this);
            _registered = true;
            Interlocked.Increment(ref s_activeCount);
        }

        private void BeginNextRecording()
        {
            if (_recorder is null) return;
            var recCanvas = _recorder.BeginRecording(_bounds);
            _handle = recCanvas._handle;
            recCanvas.InvalidateBorrowed();
            _saveCount = 1;
            _minSaveCount = 1;
        }

        public void AddCanvas(SKCanvas canvas) { if (canvas != null && !_targets.Contains(canvas)) _targets.Add(canvas); }
        public void RemoveCanvas(SKCanvas canvas) { if (canvas != null) _targets.Remove(canvas); }
        public void RemoveAll() => _targets.Clear();

        internal static void FlushAllActive()
        {
            if (t_flushing) return;
            var list = t_active;
            if (list is null || list.Count == 0) return;
            t_flushing = true;
            try
            {
                FerroSkiaRing.Current.Flush();
                for (int i = 0; i < list.Count; i++)
                    list[i].FlushToTargets(restart: true);
                FerroSkiaRing.Current.Flush();
            }
            finally
            {
                t_flushing = false;
            }
        }

        private void FlushToTargets(bool restart)
        {
            if (_recorder is null || _handle == IntPtr.Zero) return;
            var savedMatrix = _saveCount <= 1 ? TotalMatrix : SKMatrix.Identity;
            using var pic = _recorder.EndRecording();
            _handle = IntPtr.Zero;
            if (pic != null && pic.ApproximateOperationCount > 0 && _targets.Count > 0)
            {
                for (int i = 0; i < _targets.Count; i++)
                {
                    var t = _targets[i];
                    if (t != null && t._handle != IntPtr.Zero)
                        t.DrawPicture(pic);
                }
            }
            if (restart)
            {
                BeginNextRecording();
                if (!savedMatrix.IsIdentity) SetMatrix(savedMatrix);
            }
        }

        protected override void DisposeUnownedManaged()
        {
            if (!t_flushing)
            {
                t_flushing = true;
                try
                {
                    FerroSkiaRing.Current.Flush();
                    FlushToTargets(restart: false);
                    FerroSkiaRing.Current.Flush();
                }
                finally
                {
                    t_flushing = false;
                }
            }
            else
            {
                _handle = IntPtr.Zero;
            }
            if (_registered)
            {
                _registered = false;
                t_active?.Remove(this);
                Interlocked.Decrement(ref s_activeCount);
            }
            _recorder?.Dispose();
            _recorder = null;
            _targets.Clear();
            base.DisposeUnownedManaged();
        }

        protected override void DisposeManaged() => DisposeUnownedManaged();
    }

    public partial class SKOverdrawCanvas
    {
        public SKOverdrawCanvas(SKCanvas canvas) : base(0, 0)
        {
            if (canvas != null) AddCanvas(canvas);
        }
    }

    public unsafe partial class SKDrawable
    {
        private uint _generationId = 1;

        protected SKDrawable() : this(true) { }
        protected SKDrawable(bool owns) : base(IntPtr.Zero, owns: false) { }

        public uint GenerationId => _generationId;
        public SKRect Bounds => OnGetBounds();
        public int ApproximateBytesUsed => OnGetApproximateBytesUsed();

        public void Draw(SKCanvas canvas, in SKMatrix matrix)
        {
            if (canvas is null) return;
            canvas.Save();
            try
            {
                canvas.Concat(in matrix);
                OnDraw(canvas);
            }
            finally
            {
                canvas.Restore();
            }
        }

        public void Draw(SKCanvas canvas, float x, float y)
        {
            if (canvas is null) return;
            canvas.Save();
            try
            {
                if (x != 0f || y != 0f) canvas.Translate(x, y);
                OnDraw(canvas);
            }
            finally
            {
                canvas.Restore();
            }
        }

        public SKPicture? Snapshot() => OnSnapshot();
        public void NotifyDrawingChanged() => _generationId++;

        protected virtual void OnDraw(SKCanvas canvas) { }
        protected virtual int OnGetApproximateBytesUsed() => 0;
        protected virtual SKRect OnGetBounds() => SKRect.Empty;
        protected virtual SKPicture? OnSnapshot()
        {
            using var rec = new SKPictureRecorder();
            var canvas = rec.BeginRecording(Bounds);
            OnDraw(canvas);
            return rec.EndRecording();
        }
    }

    public sealed partial class SKImageReadPixelsResult
    {
        private readonly SKImageInfo _info;
        private byte[]? _data;
        private readonly int _rowBytes;
        private bool _disposed;

        internal SKImageReadPixelsResult(SKImageInfo info, byte[] data, int rowBytes)
        {
            _info = info;
            _data = data;
            _rowBytes = rowBytes;
        }

        public int PlaneCount => _data != null ? 1 : 0;

        public int GetPlaneRowBytes(int planeIndex)
            => planeIndex == 0 && _data != null ? _rowBytes : throw new ArgumentOutOfRangeException(nameof(planeIndex));

        public ReadOnlySpan<byte> GetPlaneData(int planeIndex)
        {
            if (_disposed || _data is null) throw new ObjectDisposedException(nameof(SKImageReadPixelsResult));
            if (planeIndex != 0) throw new ArgumentOutOfRangeException(nameof(planeIndex));
            return _data;
        }

        public void CopyPlaneTo(int planeIndex, Span<byte> destination)
            => GetPlaneData(planeIndex).CopyTo(destination);

        public byte[] ToArray(int planeIndex = 0) => GetPlaneData(planeIndex).ToArray();

        public SKImage? ToImage()
        {
            var span = GetPlaneData(0);
            return SKImage.FromPixelCopy(_info, span, _rowBytes);
        }

        public SKBitmap? ToBitmap()
        {
            var span = GetPlaneData(0);
            var bmp = new SKBitmap(_info);
            var dst = bmp.GetPixelSpan();
            if (span.Length <= dst.Length) span.CopyTo(dst);
            return bmp;
        }

        public void Dispose()
        {
            _disposed = true;
            _data = null;
        }
    }

    public unsafe partial class SKSurface
    {
        private SKCanvas? _canvas;
        private SKSurfaceProperties? _props;
        private GRRecordingContext? _grContext;
        private Action? _release;

        internal SKSurface(nint handle, bool owns, SKSurfaceProperties? props = null, GRRecordingContext? grContext = null) : base(handle, owns)
        {
            _props = props;
            _grContext = grContext;
        }

        public SKSurfaceProperties SurfaceProperties => _props ?? new SKSurfaceProperties(SKPixelGeometry.Unknown);
        public GRRecordingContext? Context => _grContext;

        public static SKSurface? Create(SKImageInfo info) => Create(info, 0, null);
        public static SKSurface? Create(SKImageInfo info, SKSurfaceProperties? props) => Create(info, 0, props);
        public static SKSurface? Create(SKImageInfo info, int rowBytes) => Create(info, rowBytes, null);
        public static SKSurface? Create(SKImageInfo info, int rowBytes, SKSurfaceProperties? props)
        {
            if (rowBytes < 0) return null;
            var ni = info.ToNative();
            void* h = props is null ? FerroSkiaNative.Api->SurfaceNewRaster(&ni, (nuint)rowBytes) : FerroSkiaMembers.SurfaceCreate(&ni, null, (nuint)rowBytes, (uint)props.Flags, (int)props.PixelGeometry);
            return h != null ? new SKSurface((nint)h, true, props) : null;
        }

        public static SKSurface? Create(SKImageInfo info, nint pixels, int rowBytes) => Create(info, pixels, rowBytes, null);
        public static SKSurface? Create(SKImageInfo info, nint pixels, int rowBytes, SKSurfaceProperties? props)
        {
            if (pixels == IntPtr.Zero || rowBytes < 0) return null;
            var ni = info.ToNative();
            void* h = props is null ? FerroSkiaNative.Api->SurfaceNewRasterDirect(&ni, (byte*)pixels, (nuint)rowBytes) : FerroSkiaMembers.SurfaceCreate(&ni, (void*)pixels, (nuint)rowBytes, (uint)props.Flags, (int)props.PixelGeometry);
            return h != null ? new SKSurface((nint)h, true, props) : null;
        }
        public static SKSurface? Create(SKImageInfo info, nint pixels, int rowBytes, SKSurfaceReleaseDelegate releaseProc, object context)
            => Create(info, pixels, rowBytes, releaseProc, context, null);
        public static SKSurface? Create(SKImageInfo info, nint pixels, int rowBytes, SKSurfaceReleaseDelegate releaseProc, object context, SKSurfaceProperties? props)
        {
            var surface = Create(info, pixels, rowBytes, props);
            if (surface != null && releaseProc != null) surface._release = () => releaseProc(pixels, context);
            return surface;
        }
        public static SKSurface? Create(SKImageInfo info, nint pixels) => Create(info, pixels, info.RowBytes, null);
        public static SKSurface? Create(SKImageInfo info, nint pixels, SKSurfaceProperties? props) => Create(info, pixels, info.RowBytes, props);
        public static SKSurface? Create(SKPixmap pixmap) => pixmap is null ? null : Create(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes, null);
        public static SKSurface? Create(SKPixmap pixmap, SKSurfaceProperties? props) => pixmap is null ? null : Create(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes, props);

        public static SKSurface? CreateNull(int width, int height)
        {
            void* h = FerroSkiaNative.Api->SurfaceNewNull(width, height);
            return h != null ? new SKSurface((nint)h, true) : null;
        }

        // Ganesh GPU Surface factories
        public static SKSurface? Create(GRRecordingContext context, bool budgeted, SKImageInfo info, int sampleCount, GRSurfaceOrigin origin, SKSurfaceProperties? props, bool shouldCreateWithMips)
        {
            if (context is null || context._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            var ni = info.ToNative();
            void* h = props is null && !shouldCreateWithMips
                ? FerroSkiaNative.Api->SurfaceNewGaneshRt((void*)context._handle, budgeted ? (byte)1 : (byte)0, &ni, sampleCount, (int)origin)
                : FerroSkiaMembers.SurfaceCreateBudgeted((void*)context._handle, budgeted ? (byte)1 : (byte)0, &ni, sampleCount, (int)origin, shouldCreateWithMips ? (byte)1 : (byte)0, (uint)(props?.Flags ?? 0), (int)(props?.PixelGeometry ?? 0));
            return h != null ? new SKSurface((nint)h, true, props, context) : null;
        }
        public static SKSurface? Create(GRRecordingContext context, bool budgeted, SKImageInfo info) => Create(context, budgeted, info, 0, GRSurfaceOrigin.TopLeft, null, false);
        public static SKSurface? Create(GRRecordingContext context, bool budgeted, SKImageInfo info, int sampleCount) => Create(context, budgeted, info, sampleCount, GRSurfaceOrigin.TopLeft, null, false);
        public static SKSurface? Create(GRRecordingContext context, bool budgeted, SKImageInfo info, int sampleCount, GRSurfaceOrigin origin) => Create(context, budgeted, info, sampleCount, origin, null, false);
        public static SKSurface? Create(GRRecordingContext context, bool budgeted, SKImageInfo info, SKSurfaceProperties? props) => Create(context, budgeted, info, 0, GRSurfaceOrigin.TopLeft, props, false);
        public static SKSurface? Create(GRRecordingContext context, bool budgeted, SKImageInfo info, int sampleCount, SKSurfaceProperties? props) => Create(context, budgeted, info, sampleCount, GRSurfaceOrigin.TopLeft, props, false);
        public static SKSurface? Create(GRContext context, bool budgeted, SKImageInfo info) => Create((GRRecordingContext)context, budgeted, info);
        public static SKSurface? Create(GRContext context, bool budgeted, SKImageInfo info, int sampleCount) => Create((GRRecordingContext)context, budgeted, info, sampleCount);
        public static SKSurface? Create(GRContext context, bool budgeted, SKImageInfo info, int sampleCount, GRSurfaceOrigin origin) => Create((GRRecordingContext)context, budgeted, info, sampleCount, origin);
        public static SKSurface? Create(GRContext context, bool budgeted, SKImageInfo info, SKSurfaceProperties? props) => Create((GRRecordingContext)context, budgeted, info, props);
        public static SKSurface? Create(GRContext context, bool budgeted, SKImageInfo info, int sampleCount, SKSurfaceProperties? props) => Create((GRRecordingContext)context, budgeted, info, sampleCount, props);
        public static SKSurface? Create(GRContext context, bool budgeted, SKImageInfo info, int sampleCount, GRSurfaceOrigin origin, SKSurfaceProperties? props, bool shouldCreateWithMips) => Create((GRRecordingContext)context, budgeted, info, sampleCount, origin, props, shouldCreateWithMips);

        public static SKSurface? Create(GRRecordingContext context, GRBackendRenderTarget renderTarget, GRSurfaceOrigin origin, SKColorType colorType, SKColorSpace? colorspace, SKSurfaceProperties? props)
        {
            if (context is null || renderTarget is null || context._handle == IntPtr.Zero || renderTarget._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* space = colorspace != null ? (void*)colorspace._handle : null;
            void* h = props is null
                ? FerroSkiaNative.Api->SurfaceWrapGaneshRt((void*)context._handle, (void*)renderTarget._handle, (int)origin, (int)colorType, space)
                : FerroSkiaMembers.SurfaceCreateTarget((void*)context._handle, (void*)renderTarget._handle, (int)origin, (int)colorType, space, (uint)props.Flags, (int)props.PixelGeometry);
            return h != null ? new SKSurface((nint)h, true, props, context) : null;
        }
        public static SKSurface? Create(GRRecordingContext context, GRBackendRenderTarget renderTarget, SKColorType colorType) => Create(context, renderTarget, GRSurfaceOrigin.BottomLeft, colorType, null, null);
        public static SKSurface? Create(GRRecordingContext context, GRBackendRenderTarget renderTarget, GRSurfaceOrigin origin, SKColorType colorType) => Create(context, renderTarget, origin, colorType, null, null);
        public static SKSurface? Create(GRRecordingContext context, GRBackendRenderTarget renderTarget, GRSurfaceOrigin origin, SKColorType colorType, SKColorSpace? colorspace) => Create(context, renderTarget, origin, colorType, colorspace, null);
        public static SKSurface? Create(GRRecordingContext context, GRBackendRenderTarget renderTarget, SKColorType colorType, SKSurfaceProperties? props) => Create(context, renderTarget, GRSurfaceOrigin.BottomLeft, colorType, null, props);
        public static SKSurface? Create(GRRecordingContext context, GRBackendRenderTarget renderTarget, GRSurfaceOrigin origin, SKColorType colorType, SKSurfaceProperties? props) => Create(context, renderTarget, origin, colorType, null, props);
        public static SKSurface? Create(GRContext context, GRBackendRenderTarget renderTarget, SKColorType colorType) => Create((GRRecordingContext)context, renderTarget, colorType);
        public static SKSurface? Create(GRContext context, GRBackendRenderTarget renderTarget, GRSurfaceOrigin origin, SKColorType colorType) => Create((GRRecordingContext)context, renderTarget, origin, colorType);
        public static SKSurface? Create(GRContext context, GRBackendRenderTarget renderTarget, GRSurfaceOrigin origin, SKColorType colorType, SKColorSpace? colorspace) => Create((GRRecordingContext)context, renderTarget, origin, colorType, colorspace);
        public static SKSurface? Create(GRContext context, GRBackendRenderTarget renderTarget, SKColorType colorType, SKSurfaceProperties? props) => Create((GRRecordingContext)context, renderTarget, colorType, props);
        public static SKSurface? Create(GRContext context, GRBackendRenderTarget renderTarget, GRSurfaceOrigin origin, SKColorType colorType, SKSurfaceProperties? props) => Create((GRRecordingContext)context, renderTarget, origin, colorType, props);
        public static SKSurface? Create(GRContext context, GRBackendRenderTarget renderTarget, GRSurfaceOrigin origin, SKColorType colorType, SKColorSpace? colorspace, SKSurfaceProperties? props) => Create((GRRecordingContext)context, renderTarget, origin, colorType, colorspace, props);

        public static SKSurface? Create(GRRecordingContext context, GRBackendTexture texture, GRSurfaceOrigin origin, int sampleCount, SKColorType colorType, SKColorSpace? colorspace, SKSurfaceProperties? props)
        {
            if (context is null || texture is null || context._handle == IntPtr.Zero || texture._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* space = colorspace != null ? (void*)colorspace._handle : null;
            void* h = props is null
                ? FerroSkiaNative.Api->SurfaceWrapGaneshTex((void*)context._handle, (void*)texture._handle, (int)origin, sampleCount, (int)colorType, space)
                : FerroSkiaMembers.SurfaceCreateTexture((void*)context._handle, (void*)texture._handle, (int)origin, sampleCount, (int)colorType, space, (uint)props.Flags, (int)props.PixelGeometry);
            return h != null ? new SKSurface((nint)h, true, props, context) : null;
        }
        public static SKSurface? Create(GRRecordingContext context, GRBackendTexture texture, SKColorType colorType) => Create(context, texture, GRSurfaceOrigin.BottomLeft, 0, colorType, null, null);
        public static SKSurface? Create(GRRecordingContext context, GRBackendTexture texture, GRSurfaceOrigin origin, SKColorType colorType) => Create(context, texture, origin, 0, colorType, null, null);
        public static SKSurface? Create(GRRecordingContext context, GRBackendTexture texture, GRSurfaceOrigin origin, int sampleCount, SKColorType colorType) => Create(context, texture, origin, sampleCount, colorType, null, null);
        public static SKSurface? Create(GRRecordingContext context, GRBackendTexture texture, GRSurfaceOrigin origin, int sampleCount, SKColorType colorType, SKColorSpace? colorspace) => Create(context, texture, origin, sampleCount, colorType, colorspace, null);
        public static SKSurface? Create(GRRecordingContext context, GRBackendTexture texture, SKColorType colorType, SKSurfaceProperties? props) => Create(context, texture, GRSurfaceOrigin.BottomLeft, 0, colorType, null, props);
        public static SKSurface? Create(GRRecordingContext context, GRBackendTexture texture, GRSurfaceOrigin origin, SKColorType colorType, SKSurfaceProperties? props) => Create(context, texture, origin, 0, colorType, null, props);
        public static SKSurface? Create(GRRecordingContext context, GRBackendTexture texture, GRSurfaceOrigin origin, int sampleCount, SKColorType colorType, SKSurfaceProperties? props) => Create(context, texture, origin, sampleCount, colorType, null, props);
        public static SKSurface? Create(GRContext context, GRBackendTexture texture, SKColorType colorType) => Create((GRRecordingContext)context, texture, colorType);
        public static SKSurface? Create(GRContext context, GRBackendTexture texture, GRSurfaceOrigin origin, SKColorType colorType) => Create((GRRecordingContext)context, texture, origin, colorType);
        public static SKSurface? Create(GRContext context, GRBackendTexture texture, GRSurfaceOrigin origin, int sampleCount, SKColorType colorType) => Create((GRRecordingContext)context, texture, origin, sampleCount, colorType);
        public static SKSurface? Create(GRContext context, GRBackendTexture texture, GRSurfaceOrigin origin, int sampleCount, SKColorType colorType, SKColorSpace? colorspace) => Create((GRRecordingContext)context, texture, origin, sampleCount, colorType, colorspace);
        public static SKSurface? Create(GRContext context, GRBackendTexture texture, SKColorType colorType, SKSurfaceProperties? props) => Create((GRRecordingContext)context, texture, colorType, props);
        public static SKSurface? Create(GRContext context, GRBackendTexture texture, GRSurfaceOrigin origin, SKColorType colorType, SKSurfaceProperties? props) => Create((GRRecordingContext)context, texture, origin, colorType, props);
        public static SKSurface? Create(GRContext context, GRBackendTexture texture, GRSurfaceOrigin origin, int sampleCount, SKColorType colorType, SKSurfaceProperties? props) => Create((GRRecordingContext)context, texture, origin, sampleCount, colorType, props);
        public static SKSurface? Create(GRContext context, GRBackendTexture texture, GRSurfaceOrigin origin, int sampleCount, SKColorType colorType, SKColorSpace? colorspace, SKSurfaceProperties? props) => Create((GRRecordingContext)context, texture, origin, sampleCount, colorType, colorspace, props);

        // Skia Graphite GPU Surface factories (SkiaSharp v4)
        public static SKSurface? Create(SKGraphiteRecorder recorder, SKImageInfo info, bool mipmapped, SKSurfaceProperties? props)
        {
            if (recorder is null || recorder._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            var ni = info.ToNative();
            void* h = props is null
                ? FerroSkiaNative.Api->GraphiteSurfaceRenderTarget((void*)recorder._handle, &ni, mipmapped ? (byte)1 : (byte)0, null)
                : FerroSkiaMembers.SurfaceCreateGraphite((void*)recorder._handle, &ni, mipmapped ? (byte)1 : (byte)0, (uint)props.Flags, (int)props.PixelGeometry);
            return h != null ? new SKSurface((nint)h, true, props) : null;
        }
        public static SKSurface? Create(SKGraphiteRecorder recorder, SKImageInfo info) => Create(recorder, info, false, null);
        public static SKSurface? Create(SKGraphiteRecorder recorder, SKImageInfo info, bool mipmapped) => Create(recorder, info, mipmapped, null);
        public static SKSurface? Create(SKGraphiteRecorder recorder, SKImageInfo info, SKSurfaceProperties? props) => Create(recorder, info, false, props);

        public static SKSurface? Create(SKGraphiteRecorder recorder, SKGraphiteBackendTexture backendTexture, SKColorType colorType, SKColorSpace? colorSpace, SKSurfaceProperties? props, SKGraphiteReleaseDelegate? releaseProc)
        {
            if (recorder is null || backendTexture is null || recorder._handle == IntPtr.Zero || backendTexture._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* space = colorSpace != null ? (void*)colorSpace._handle : null;
            void* h = props is null
                ? FerroSkiaNative.Api->GraphiteSurfaceWrapBackendTexture((void*)recorder._handle, (void*)backendTexture._handle, (int)colorType, space)
                : FerroSkiaMembers.SurfaceCreateGraphiteTexture((void*)recorder._handle, (void*)backendTexture._handle, (int)colorType, space, (uint)props.Flags, (int)props.PixelGeometry);
            return h != null ? new SKSurface((nint)h, true, props) : null;
        }
        public static SKSurface? Create(SKGraphiteRecorder recorder, SKGraphiteBackendTexture backendTexture, SKColorType colorType) => Create(recorder, backendTexture, colorType, null, null, null);
        public static SKSurface? Create(SKGraphiteRecorder recorder, SKGraphiteBackendTexture backendTexture, SKColorType colorType, SKColorSpace? colorSpace) => Create(recorder, backendTexture, colorType, colorSpace, null, null);
        public static SKSurface? Create(SKGraphiteRecorder recorder, SKGraphiteBackendTexture backendTexture, SKColorType colorType, SKColorSpace? colorSpace, SKSurfaceProperties? props) => Create(recorder, backendTexture, colorType, colorSpace, props, null);

        public SKCanvas Canvas
        {
            get
            {
                if (_canvas == null && _handle != IntPtr.Zero)
                {
                    nint c = (nint)FerroSkiaNative.Api->SurfaceCanvas((void*)_handle);
                    _canvas = new SKCanvas(c, owns: false, parentSurface: this);
                }
                return _canvas!;
            }
        }

        public void Flush()
        {
            _canvas?.Flush();
            if (_handle != IntPtr.Zero)
                FerroSkiaNative.Api->SurfaceFlush((void*)_handle);
        }
        public void Flush(bool submit, bool synchronous = false) => Flush();

        public SKImage Snapshot()
        {
            if (_handle == IntPtr.Zero) return null!;
            Flush();
            void* img = FerroSkiaNative.Api->SurfaceSnapshot((void*)_handle);
            return img != null ? new SKImage((nint)img, true) : null!;
        }

        public SKImage? Snapshot(SKRectI bounds)
        {
            if (_handle == IntPtr.Zero) return null;
            Flush();
            var b = new FerroSkiaIRectNative { Left = bounds.Left, Top = bounds.Top, Right = bounds.Right, Bottom = bounds.Bottom };
            void* img = FerroSkiaNative.Api->SurfaceSnapshotBounds((void*)_handle, &b);
            return img != null ? new SKImage((nint)img, true) : null;
        }

        public SKPixmap? PeekPixels()
        {
            var pm = new SKPixmap();
            return PeekPixels(pm) ? pm : null;
        }

        public bool PeekPixels(SKPixmap pixmap)
        {
            if (_handle == IntPtr.Zero || pixmap is null) return false;
            Flush();
            byte* px;
            nuint rb;
            FerroSkiaImageInfoNative info;
            if (FerroSkiaNative.Api->SurfacePeekPixels((void*)_handle, &px, &rb, &info) == 0)
                return false;
            pixmap.Reset(SKImageInfo.FromNative(in info), (nint)px, (int)rb);
            return true;
        }

        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels, int dstRowBytes, int srcX, int srcY)
        {
            if (_handle == IntPtr.Zero || dstPixels == IntPtr.Zero || dstRowBytes < 0) return false;
            Flush();
            var ni = dstInfo.ToNative();
            return FerroSkiaNative.Api->SurfaceReadPixels((void*)_handle, &ni, (byte*)dstPixels, (nuint)dstRowBytes, srcX, srcY) != 0;
        }

        public void RequestReadPixels(SKImageInfo info, SKRectI srcRect, Action<SKImageReadPixelsResult?> callback)
            => RequestReadPixels(info, srcRect, SKImageRescaleGamma.Src, SKImageRescaleMode.Nearest, callback);

        public void RequestReadPixels(SKImageInfo info, SKRectI srcRect, SKImageRescaleGamma rescaleGamma, SKImageRescaleMode rescaleMode, Action<SKImageReadPixelsResult?> callback)
        {
            if (callback is null) throw new ArgumentNullException(nameof(callback));
            if (_handle == IntPtr.Zero || info.IsEmpty)
            {
                callback(null);
                return;
            }
            int rb = info.RowBytes;
            long total = info.BytesSize64;
            if (rb <= 0 || total <= 0 || total > int.MaxValue)
            {
                callback(null);
                return;
            }
            var buf = new byte[(int)total];
            bool ok;
            if (srcRect.Width == info.Width && srcRect.Height == info.Height)
            {
                fixed (byte* p = buf)
                    ok = ReadPixels(info, (nint)p, rb, srcRect.Left, srcRect.Top);
            }
            else
            {
                using var snap = Snapshot(srcRect);
                if (snap == null) { callback(null); return; }
                fixed (byte* p = buf)
                {
                    using var pm = new SKPixmap(info, (nint)p, rb);
                    var samp = rescaleMode == SKImageRescaleMode.Nearest
                        ? new SKSamplingOptions(SKFilterMode.Nearest)
                        : new SKSamplingOptions(SKFilterMode.Linear);
                    ok = snap.ScalePixels(pm, samp);
                }
            }
            callback(ok ? new SKImageReadPixelsResult(info, buf, rb) : null);
        }

        public void Draw(SKCanvas canvas, float x, float y, SKPaint? paint) => canvas?.DrawSurface(this, x, y, paint);
        public void Draw(SKCanvas canvas, float x, float y, SKSamplingOptions sampling, SKPaint? paint = null) => canvas?.DrawSurface(this, x, y, sampling, paint);
        public void Draw(SKCanvas canvas, SKPoint p, SKSamplingOptions sampling, SKPaint? paint = null) => canvas?.DrawSurface(this, p, sampling, paint);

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
            if (_handle != IntPtr.Zero)
                FerroSkiaNative.Api->SurfaceDestroy((void*)_handle);
            _release?.Invoke();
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
        public Span<byte> GetPixelSpan(int x, int y) => GetPixelSpan().Slice(y * _rowBytes + x * BytesPerPixel);
        public Span<T> GetPixelSpan<T>(int x, int y) where T : unmanaged => MemoryMarshal.Cast<byte, T>(GetPixelSpan(x, y));

        public SKPixmap? ExtractSubset(SKRectI subset)
        {
            var result = new SKPixmap();
            return ExtractSubset(result, subset) ? result : null;
        }
        public bool ExtractSubset(SKPixmap result, SKRectI subset)
        {
            if (result is null) throw new ArgumentNullException(nameof(result));
            var part = SKRectI.Intersect(subset, _info.Rect);
            if (part.Width <= 0 || part.Height <= 0) return false;
            result.Reset(_info.WithSize(part.Width, part.Height), GetPixels(part.Left, part.Top), _rowBytes);
            return true;
        }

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

        /// <summary>Zero-copy direct C ABI v3 `Pixmap::read_pixels` (eliminates temporary SKImage allocation!).</summary>
        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels, int dstRowBytes, int srcX, int srcY)
        {
            if (_addr == IntPtr.Zero || dstPixels == IntPtr.Zero || dstRowBytes < 0) return false;
            if (FerroSkiaNative.HasV3)
            {
                var si = _info.ToNative();
                var di = dstInfo.ToNative();
                return FerroSkiaNative.Api->PixmapReadPixels(&si, (byte*)_addr, (nuint)_rowBytes, &di, (byte*)dstPixels, (nuint)dstRowBytes, srcX, srcY) != 0;
            }
            using var img = SKImage.FromPixelCopy(_info, _addr, _rowBytes);
            return img != null && img.ReadPixels(dstInfo, dstPixels, dstRowBytes, srcX, srcY);
        }
        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels, int dstRowBytes) => ReadPixels(dstInfo, dstPixels, dstRowBytes, 0, 0);
        public bool ReadPixels(SKPixmap pixmap) => pixmap != null && ReadPixels(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes, 0, 0);
        public bool ReadPixels(SKPixmap pixmap, int srcX, int srcY) => pixmap != null && ReadPixels(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes, srcX, srcY);

        public bool ScalePixels(SKPixmap destination) => ScalePixels(destination, SKSamplingOptions.Default);
        public bool ScalePixels(SKPixmap destination, SKFilterQuality quality) => ScalePixels(destination, SKSamplingOptions.FromFilterQuality(quality));
        /// <summary>Zero-copy direct C ABI v3 `Pixmap::scale_pixels` (eliminates temporary SKBitmap allocation!).</summary>
        public bool ScalePixels(SKPixmap destination, SKSamplingOptions sampling)
        {
            if (_addr == IntPtr.Zero || destination is null || destination._addr == IntPtr.Zero) return false;
            if (FerroSkiaNative.HasV3)
            {
                var si = _info.ToNative();
                var di = destination._info.ToNative();
                var samp = sampling.ToNative();
                return FerroSkiaNative.Api->PixmapScalePixels(&si, (byte*)_addr, (nuint)_rowBytes, &di, (byte*)destination._addr, (nuint)destination._rowBytes, &samp) != 0;
            }
            using var srcBmp = new SKBitmap(_info);
            if (!ReadPixels(srcBmp.Info, srcBmp.GetPixels(), srcBmp.RowBytes)) return false;
            return srcBmp.ScalePixels(destination, sampling);
        }

        /// <summary>Zero-copy direct C ABI v3 `Pixmap::encode` (PNG / JPEG / WebP).</summary>
        public SKData? Encode(SKEncodedImageFormat encoder, int quality)
        {
            if (_addr == IntPtr.Zero || _info.IsEmpty) return null;
            if (FerroSkiaNative.HasV3)
            {
                var si = _info.ToNative();
                void* d = FerroSkiaNative.Api->PixmapEncode(&si, (byte*)_addr, (nuint)_rowBytes, (int)encoder, quality);
                return d != null ? new SKData((nint)d, true) : null;
            }
            using var img = SKImage.FromPixelCopy(_info, _addr, _rowBytes);
            return img?.Encode(encoder, quality);
        }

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
                if (_handle == IntPtr.Zero) return SKImageInfo.Empty;
                FerroSkiaImageInfoNative info;
                return FerroSkiaNative.Api->ImageGetInfo((void*)_handle, &info) != 0 ? SKImageInfo.FromNative(in info) : SKImageInfo.Empty;
            }
        }
        public int Width => Info.Width;
        public int Height => Info.Height;
        public SKColorType ColorType => Info.ColorType;
        public SKAlphaType AlphaType => Info.AlphaType;
        public bool IsAlphaOnly => ColorType is SKColorType.Alpha8 or SKColorType.Alpha16 or SKColorType.AlphaF16;

        public SKData? EncodedData
        {
            get
            {
                if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
                void* d = FerroSkiaNative.Api->ImageEncodedData((void*)_handle);
                return d != null ? new SKData((nint)d, true) : null;
            }
        }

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
        public static SKImage? FromPixelCopy(SKImageInfo info, byte[] pixels) => FromPixelCopy(info, pixels, info.RowBytes);
        public static SKImage? FromPixelCopy(SKImageInfo info, ReadOnlySpan<byte> pixels, int rowBytes)
        {
            if (!HasSufficientPixelBytes(info, rowBytes, pixels.Length)) return null;
            fixed (byte* p = pixels) return FromPixelCopy(info, (nint)p, rowBytes);
        }
        public static SKImage? FromPixelCopy(SKImageInfo info, ReadOnlySpan<byte> pixels) => FromPixelCopy(info, pixels, info.RowBytes);
        public static SKImage? FromPixelCopy(SKPixmap pixmap) => pixmap is null ? null : FromPixelCopy(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes);
        public static SKImage? FromPixels(SKPixmap pixmap) => FromPixelCopy(pixmap);
        public static SKImage? FromPixels(SKImageInfo info, nint pixels, int rowBytes) => FromPixelCopy(info, pixels, rowBytes);
        public static SKImage? FromPixels(SKImageInfo info, nint pixels) => FromPixelCopy(info, pixels, info.RowBytes);
        public static SKImage? FromPixels(SKImageInfo info, SKData data, int rowBytes)
            => data is null ? null : FromPixelCopy(info, data.AsSpan(), rowBytes);
        public static SKImage? FromPixels(SKImageInfo info, SKData data)
            => data is null ? null : FromPixelCopy(info, data.AsSpan(), info.RowBytes);

        public static SKImage? FromBitmap(SKBitmap bitmap)
        {
            if (bitmap is null || bitmap._handle == IntPtr.Zero) return null;
            bitmap.FlushAttachedCanvas();
            void* h = FerroSkiaNative.Api->BitmapToImage((void*)bitmap._handle);
            return h != null ? new SKImage((nint)h, true) : null;
        }

        public static SKImage? FromPicture(SKPicture picture, SKSizeI dimensions) => FromPicture(picture, dimensions, SKMatrix.Identity, null);
        public static SKImage? FromPicture(SKPicture picture, SKSizeI dimensions, SKMatrix matrix) => FromPicture(picture, dimensions, matrix, null);
        public static SKImage? FromPicture(SKPicture picture, SKSizeI dimensions, SKPaint? paint) => FromPicture(picture, dimensions, SKMatrix.Identity, paint);
        public static SKImage? FromPicture(SKPicture picture, SKSizeI dimensions, SKMatrix matrix, SKPaint? paint)
        {
            if (picture is null || picture._handle == IntPtr.Zero || dimensions.Width <= 0 || dimensions.Height <= 0 || !FerroSkiaNative.HasV3) return null;
            Span<float> m = stackalloc float[9]; matrix.CopyTo(m);
            void* np = paint != null ? paint.EnsureNativePaintSynced() : null;
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->ImageFromPicture((void*)picture._handle, dimensions.Width, dimensions.Height, matrix.IsIdentity ? null : mp, np, null);
                return h != null ? new SKImage((nint)h, true) : null;
            }
        }

        // Ganesh GPU Image factories
        public static SKImage? FromTexture(GRRecordingContext context, GRBackendTexture texture, GRSurfaceOrigin origin, SKColorType colorType, SKAlphaType alpha, SKColorSpace? colorspace)
        {
            if (context is null || texture is null || context._handle == IntPtr.Zero || texture._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ImageFromGaneshTex((void*)context._handle, (void*)texture._handle, (int)origin, (int)colorType, (int)alpha, colorspace != null ? (void*)colorspace._handle : null);
            return h != null ? new SKImage((nint)h, true) : null;
        }
        public static SKImage? FromTexture(GRRecordingContext context, GRBackendTexture texture, SKColorType colorType) => FromTexture(context, texture, GRSurfaceOrigin.TopLeft, colorType, SKAlphaType.Premul, null);
        public static SKImage? FromTexture(GRRecordingContext context, GRBackendTexture texture, GRSurfaceOrigin origin, SKColorType colorType) => FromTexture(context, texture, origin, colorType, SKAlphaType.Premul, null);
        public static SKImage? FromTexture(GRRecordingContext context, GRBackendTexture texture, GRSurfaceOrigin origin, SKColorType colorType, SKAlphaType alpha) => FromTexture(context, texture, origin, colorType, alpha, null);
        public static SKImage? FromTexture(GRContext context, GRBackendTexture texture, SKColorType colorType) => FromTexture((GRRecordingContext)context, texture, colorType);
        public static SKImage? FromTexture(GRContext context, GRBackendTexture texture, GRSurfaceOrigin origin, SKColorType colorType) => FromTexture((GRRecordingContext)context, texture, origin, colorType);
        public static SKImage? FromTexture(GRContext context, GRBackendTexture texture, GRSurfaceOrigin origin, SKColorType colorType, SKAlphaType alpha) => FromTexture((GRRecordingContext)context, texture, origin, colorType, alpha);
        public static SKImage? FromTexture(GRContext context, GRBackendTexture texture, GRSurfaceOrigin origin, SKColorType colorType, SKAlphaType alpha, SKColorSpace? colorspace) => FromTexture((GRRecordingContext)context, texture, origin, colorType, alpha, colorspace);

        // Skia Graphite GPU Image factories (SkiaSharp v4)
        public static SKImage? FromTexture(SKGraphiteRecorder recorder, SKGraphiteBackendTexture backendTexture, SKColorType colorType, SKAlphaType alphaType, SKColorSpace? colorSpace, SKGraphiteReleaseDelegate? releaseProc)
        {
            if (recorder is null || backendTexture is null || recorder._handle == IntPtr.Zero || backendTexture._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->GraphiteImageWrapTexture((void*)recorder._handle, (void*)backendTexture._handle, (int)colorType, (int)alphaType, colorSpace != null ? (void*)colorSpace._handle : null);
            return h != null ? new SKImage((nint)h, true) : null;
        }
        public static SKImage? FromTexture(SKGraphiteRecorder recorder, SKGraphiteBackendTexture backendTexture, SKColorType colorType, SKAlphaType alphaType)
            => FromTexture(recorder, backendTexture, colorType, alphaType, null, null);
        public static SKImage? FromTexture(SKGraphiteRecorder recorder, SKGraphiteBackendTexture backendTexture, SKColorType colorType, SKAlphaType alphaType, SKColorSpace? colorSpace)
            => FromTexture(recorder, backendTexture, colorType, alphaType, colorSpace, null);

        public SKImage? ToTextureImage(SKGraphiteRecorder recorder) => ToTextureImage(recorder, false);
        public SKImage? ToTextureImage(SKGraphiteRecorder recorder, bool mipmapped)
        {
            if (_handle == IntPtr.Zero || recorder is null || recorder._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->GraphiteImageTextureFromImage((void*)recorder._handle, (void*)_handle, null);
            return h != null ? new SKImage((nint)h, true) : null;
        }

        public SKImage? ToRasterImage() => ToRasterImage(false);
        public SKImage? ToRasterImage(bool ensurePixelData)
        {
            if (_handle == IntPtr.Zero) return null;
            var info = Info;
            if (info.IsEmpty) return null;
            int rb = info.RowBytes;
            var buf = new byte[checked((int)info.BytesSize64)];
            fixed (byte* p = buf)
                if (!ReadPixels(info, (nint)p, rb, 0, 0)) return null;
            return FromPixelCopy(info, buf, rb);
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
        public static SKImage? FromEncodedData(SKData data, SKRectI subset)
        {
            using var full = FromEncodedData(data);
            return full?.Subset(subset);
        }
        public static SKImage? FromEncodedData(SKStream data)
        {
            if (data is null) return null;
            using var d = data.GetData();
            return d != null ? FromEncodedData(d) : null;
        }
        public static SKImage? FromEncodedData(string filename)
        {
            if (string.IsNullOrEmpty(filename) || !File.Exists(filename)) return null;
            return FromEncodedData(File.ReadAllBytes(filename));
        }
        public static SKImage? FromEncodedData(Stream data)
        {
            if (data is not { } stream) return null;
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
            if (_handle == IntPtr.Zero) return null;
            void* d = FerroSkiaNative.Api->ImageEncode((void*)_handle, (int)format, quality);
            return d != null ? new SKData((nint)d, true) : null;
        }

        public SKPixmap? PeekPixels()
        {
            var pm = new SKPixmap();
            return PeekPixels(pm) ? pm : null;
        }

        public bool PeekPixels(SKPixmap pixmap)
        {
            if (_handle == IntPtr.Zero || pixmap is null) return false;
            byte* px; nuint rb; FerroSkiaImageInfoNative info;
            if (FerroSkiaNative.Api->ImagePeekPixels((void*)_handle, &px, &rb, &info) == 0) return false;
            pixmap.Reset(SKImageInfo.FromNative(in info), (nint)px, (int)rb);
            return true;
        }

        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels) => ReadPixels(dstInfo, dstPixels, dstInfo.RowBytes, 0, 0);
        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels, int dstRowBytes) => ReadPixels(dstInfo, dstPixels, dstRowBytes, 0, 0);
        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels, int dstRowBytes, int srcX, int srcY)
        {
            if (_handle == IntPtr.Zero || dstPixels == IntPtr.Zero || dstRowBytes < 0) return false;
            var ni = dstInfo.ToNative();
            return FerroSkiaNative.Api->ImageReadPixels((void*)_handle, &ni, (byte*)dstPixels, (nuint)dstRowBytes, srcX, srcY) != 0;
        }
        public bool ReadPixels(SKImageInfo dstInfo, nint dstPixels, int dstRowBytes, int srcX, int srcY, SKImageCachingHint cachingHint) => ReadPixels(dstInfo, dstPixels, dstRowBytes, srcX, srcY);
        public bool ReadPixels(SKPixmap pixmap) => pixmap != null && ReadPixels(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes, 0, 0);
        public bool ReadPixels(SKPixmap pixmap, int srcX, int srcY) => pixmap != null && ReadPixels(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes, srcX, srcY);
        public bool ReadPixels(SKPixmap pixmap, int srcX, int srcY, SKImageCachingHint cachingHint) => pixmap != null && ReadPixels(pixmap.Info, pixmap.GetPixels(), pixmap.RowBytes, srcX, srcY);

        public void RequestReadPixels(SKImageInfo info, SKRectI srcRect, Action<SKImageReadPixelsResult?> callback)
            => RequestReadPixels(info, srcRect, SKImageRescaleGamma.Src, SKImageRescaleMode.Nearest, callback);

        public void RequestReadPixels(SKImageInfo info, SKRectI srcRect, SKImageRescaleGamma rescaleGamma, SKImageRescaleMode rescaleMode, Action<SKImageReadPixelsResult?> callback)
        {
            if (callback is null) throw new ArgumentNullException(nameof(callback));
            if (_handle == IntPtr.Zero || info.IsEmpty) { callback(null); return; }
            int rb = info.RowBytes;
            long total = info.BytesSize64;
            if (rb <= 0 || total <= 0 || total > int.MaxValue) { callback(null); return; }
            var buf = new byte[(int)total];
            bool ok;
            if (srcRect.Width == info.Width && srcRect.Height == info.Height)
            {
                fixed (byte* p = buf)
                    ok = ReadPixels(info, (nint)p, rb, srcRect.Left, srcRect.Top);
            }
            else
            {
                using var sub = Subset(srcRect);
                if (sub == null) { callback(null); return; }
                fixed (byte* p = buf)
                {
                    using var pm = new SKPixmap(info, (nint)p, rb);
                    var samp = rescaleMode == SKImageRescaleMode.Nearest
                        ? new SKSamplingOptions(SKFilterMode.Nearest)
                        : new SKSamplingOptions(SKFilterMode.Linear);
                    ok = sub.ScalePixels(pm, samp);
                }
            }
            callback(ok ? new SKImageReadPixelsResult(info, buf, rb) : null);
        }

        public bool ScalePixels(SKPixmap dst, SKFilterQuality quality) => ScalePixels(dst, SKSamplingOptions.FromFilterQuality(quality));
        public bool ScalePixels(SKPixmap dst, SKFilterQuality quality, SKImageCachingHint cachingHint) => ScalePixels(dst, SKSamplingOptions.FromFilterQuality(quality));
        public bool ScalePixels(SKPixmap dst, SKSamplingOptions sampling, SKImageCachingHint cachingHint) => ScalePixels(dst, sampling);
        public bool ScalePixels(SKPixmap dst, SKSamplingOptions sampling)
        {
            if (_handle == IntPtr.Zero || dst is null || dst.GetPixels() == IntPtr.Zero || !FerroSkiaNative.HasV3) return false;
            var di = dst.Info.ToNative();
            var samp = sampling.ToNative();
            return FerroSkiaNative.Api->ImageScalePixels((void*)_handle, &di, (byte*)dst.GetPixels(), (nuint)dst.RowBytes, &samp) != 0;
        }

        public SKImage? Subset(SKRectI subset)
        {
            if (_handle == IntPtr.Zero) return null;
            var r = new FerroSkiaIRectNative { Left = subset.Left, Top = subset.Top, Right = subset.Right, Bottom = subset.Bottom };
            void* h = FerroSkiaNative.Api->ImageSubset((void*)_handle, &r);
            return h != null ? new SKImage((nint)h, true) : null;
        }
        public SKImage? Subset(GRRecordingContext? context, SKRectI subset) => Subset(subset);

        public SKImage? ApplyImageFilter(SKImageFilter filter, SKRectI subset, SKRectI clipBounds, out SKRectI outSubset, out SKPointI outOffset)
        {
            outSubset = SKRectI.Empty;
            outOffset = SKPointI.Empty;
            if (_handle == IntPtr.Zero || filter is null || filter._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            var s = new FerroSkiaIRectNative { Left = subset.Left, Top = subset.Top, Right = subset.Right, Bottom = subset.Bottom };
            var c = new FerroSkiaIRectNative { Left = clipBounds.Left, Top = clipBounds.Top, Right = clipBounds.Right, Bottom = clipBounds.Bottom };
            FerroSkiaIRectNative os;
            int ox = 0, oy = 0;
            void* h = FerroSkiaNative.Api->ImageApplyFilter((void*)_handle, (void*)filter._handle, &s, &c, &os, &ox, &oy);
            if (h == null) return null;
            outSubset = new SKRectI(os.Left, os.Top, os.Right, os.Bottom);
            outOffset = new SKPointI(ox, oy);
            return new SKImage((nint)h, true);
        }
        public SKImage? ApplyImageFilter(SKImageFilter filter, SKRectI subset, SKRectI clipBounds, out SKRectI outSubset, out SKPoint outOffset)
        {
            var img = ApplyImageFilter(filter, subset, clipBounds, out outSubset, out SKPointI off);
            outOffset = new SKPoint(off.X, off.Y);
            return img;
        }
        public SKImage? ApplyImageFilter(GRContext? context, SKImageFilter filter, SKRectI subset, SKRectI clipBounds, out SKRectI outSubset, out SKPointI outOffset)
            => ApplyImageFilter(filter, subset, clipBounds, out outSubset, out outOffset);
        public SKImage? ApplyImageFilter(GRRecordingContext? context, SKImageFilter filter, SKRectI subset, SKRectI clipBounds, out SKRectI outSubset, out SKPointI outOffset)
            => ApplyImageFilter(filter, subset, clipBounds, out outSubset, out outOffset);

        public SKShader? ToShader() => ToShader(SKShaderTileMode.Clamp, SKShaderTileMode.Clamp, SKSamplingOptions.Default);
        public SKShader? ToShader(SKShaderTileMode tileX, SKShaderTileMode tileY) => ToShader(tileX, tileY, SKSamplingOptions.Default);
        public SKShader? ToShader(SKShaderTileMode tileX, SKShaderTileMode tileY, SKFilterQuality quality) => ToShader(tileX, tileY, SKSamplingOptions.FromFilterQuality(quality));
        public SKShader? ToShader(SKShaderTileMode tileX, SKShaderTileMode tileY, SKMatrix localMatrix) => ToShader(tileX, tileY, SKSamplingOptions.Default, localMatrix);
        public SKShader? ToShader(SKShaderTileMode tileX, SKShaderTileMode tileY, SKFilterQuality quality, SKMatrix localMatrix) => ToShader(tileX, tileY, SKSamplingOptions.FromFilterQuality(quality), localMatrix);
        public SKShader? ToShader(SKShaderTileMode tileX, SKShaderTileMode tileY, SKSamplingOptions sampling)
        {
            if (_handle == IntPtr.Zero) return null;
            var samp = sampling.ToNative();
            void* h = FerroSkiaNative.Api->ImageToShader((void*)_handle, (int)tileX, (int)tileY, &samp, null);
            return h != null ? new SKShader((nint)h, true) : null;
        }
        public SKShader? ToShader(SKShaderTileMode tileX, SKShaderTileMode tileY, SKSamplingOptions sampling, SKMatrix localMatrix)
        {
            if (_handle == IntPtr.Zero) return null;
            var samp = sampling.ToNative();
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->ImageToShader((void*)_handle, (int)tileX, (int)tileY, &samp, mp);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->ImageDestroy((void*)_handle);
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
            _handle = (nint)FerroSkiaNative.Api->BitmapNew();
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

        internal void* NativeRead()
        {
            ThrowIfDisposed();
            FlushAttachedCanvas();
            return (void*)_handle;
        }

        internal void* NativeWrite()
        {
            _infoValid = false;
            return NativeRead();
        }

        private void RefreshInfoCache()
        {
            if (_handle == IntPtr.Zero)
            {
                _cachedInfo = SKImageInfo.Empty;
                _cachedRowBytes = 0;
                _infoValid = false;
                return;
            }
            FerroSkiaImageInfoNative info;
            if (FerroSkiaNative.Api->BitmapGetInfo((void*)_handle, &info) != 0)
            {
                _cachedInfo = SKImageInfo.FromNative(in info);
                _cachedRowBytes = (int)FerroSkiaNative.Api->BitmapGetRowBytes((void*)_handle);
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
            if (_handle == IntPtr.Zero) AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->BitmapNew());
            else FerroSkiaRing.FlushCurrentIfNativeRefs();
            _infoValid = false;
            var ni = info.ToNative();
            bool ok = FerroSkiaNative.Api->BitmapAllocPixels((void*)_handle, &ni, (nuint)rowBytes) != 0;
            if (ok) RefreshInfoCache();
            return ok;
        }

        public SKImageInfo Info { get { if (!_infoValid) RefreshInfoCache(); return _cachedInfo; } }
        public int Width => Info.Width;
        public int Height => Info.Height;
        public SKColorType ColorType => Info.ColorType;
        public SKAlphaType AlphaType => Info.AlphaType;
        public int BytesPerPixel => Info.BytesPerPixel;
        public int RowBytes { get { if (!_infoValid) RefreshInfoCache(); return _cachedRowBytes; } }
        public int ByteCount => RowBytes * Height;
        public bool IsEmpty => Width <= 0 || Height <= 0;
        public bool IsNull => GetPixelsRaw() == IntPtr.Zero;
        public bool ReadyToDraw => !IsNull && !IsEmpty;

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private nint GetPixelsRaw() => _handle != IntPtr.Zero ? (nint)FerroSkiaNative.Api->BitmapGetPixels((void*)_handle) : IntPtr.Zero;

        public nint GetPixels() { FlushAttachedCanvas(); return GetPixelsRaw(); }
        public nint GetPixels(out nint length) { length = (nint)((long)RowBytes * Height); return GetPixels(); }
        public Span<byte> GetPixelSpan()
        {
            var p = GetPixels();
            long bytes = (long)RowBytes * Height;
            return p != IntPtr.Zero && bytes > 0 && bytes <= int.MaxValue ? new Span<byte>((void*)p, (int)bytes) : Span<byte>.Empty;
        }
        public Span<byte> GetPixelSpan(int x, int y) => GetPixelSpan().Slice(y * RowBytes + x * BytesPerPixel);
        public byte[] Bytes => GetPixelSpan().ToArray();

        public SKColor GetPixel(int x, int y)
        {
            if (_handle == IntPtr.Zero) return SKColors.Empty;
            FlushAttachedCanvas();
            return new SKColor(FerroSkiaNative.Api->BitmapGetPixel((void*)_handle, x, y));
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
                    p[0] = r; p[1] = g; p[2] = b; p[3] = effectiveA; break;
                case SKColorType.Rgb888x:
                    p[0] = r; p[1] = g; p[2] = b; p[3] = 255; break;
                case SKColorType.Bgra8888:
                    p[0] = b; p[1] = g; p[2] = r; p[3] = effectiveA; break;
                case SKColorType.Alpha8:
                    p[0] = a; break;
                case SKColorType.Gray8:
                    p[0] = (byte)((r * 77 + g * 150 + b * 29) >> 8); break;
                case SKColorType.R8Unorm:
                    p[0] = r; break;
                case SKColorType.Rg88:
                    p[0] = r; p[1] = g; break;
                case SKColorType.Rgb565:
                    *(ushort*)p = (ushort)(((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)); break;
                case SKColorType.Argb4444:
                    *(ushort*)p = (ushort)(((r >> 4) << 12) | ((g >> 4) << 8) | ((b >> 4) << 4) | (effectiveA >> 4)); break;
                default:
                    if (info.BytesPerPixel >= 4) { p[0] = b; p[1] = g; p[2] = r; p[3] = effectiveA; }
                    break;
            }
        }
        public void Erase(SKColor color)
        {
            if (_handle != IntPtr.Zero)
            {
                FlushAttachedCanvas();
                FerroSkiaRing.FlushCurrentIfNativeRefs();
                FerroSkiaNative.Api->BitmapErase((void*)_handle, color._color);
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
            using var img = SKImage.FromBitmap(this);
            if (img == null) return false;
            var targetAlpha = colorType is SKColorType.Rgb565 or SKColorType.Rgb888x or SKColorType.Gray8 or SKColorType.R8Unorm or SKColorType.Rg88
                ? SKAlphaType.Opaque
                : Info.AlphaType;
            var targetInfo = Info.WithColorType(colorType).WithAlphaType(targetAlpha);
            if (!destination.TryAllocPixels(targetInfo)) return false;
            return img.ReadPixels(destination.Info, destination.GetPixels(), destination.RowBytes);
        }

        public SKBitmap? Resize(SKSizeI size, SKSamplingOptions sampling) => Resize(Info.WithSize(size), sampling);
        public SKBitmap? Resize(SKSizeI size, SKFilterQuality quality) => Resize(Info.WithSize(size), SKSamplingOptions.FromFilterQuality(quality));
        public SKBitmap? Resize(SKImageInfo info, SKFilterQuality quality) => Resize(info, SKSamplingOptions.FromFilterQuality(quality));
        public SKBitmap? Resize(SKImageInfo info, SKSamplingOptions sampling)
        {
            var dst = new SKBitmap(info);
            if (ScalePixels(dst, sampling)) return dst;
            dst.Dispose();
            return null;
        }

        public bool ScalePixels(SKBitmap destination, SKFilterQuality quality) => ScalePixels(destination, SKSamplingOptions.FromFilterQuality(quality));
        public bool ScalePixels(SKBitmap destination, SKSamplingOptions sampling)
        {
            if (_handle == IntPtr.Zero || destination is null || destination._handle == IntPtr.Zero) return false;
            FlushAttachedCanvas();
            destination.FlushAttachedCanvas();
            FerroSkiaRing.FlushCurrentIfNativeRefs();
            var samp = sampling.ToNative();
            return FerroSkiaNative.Api->BitmapScalePixels((void*)_handle, (void*)destination._handle, &samp) != 0;
        }
        public bool ScalePixels(SKPixmap destination, SKFilterQuality quality) => ScalePixels(destination, SKSamplingOptions.FromFilterQuality(quality));
        public bool ScalePixels(SKPixmap destination, SKSamplingOptions sampling)
        {
            if (_handle == IntPtr.Zero || destination is null || destination.GetPixels() == IntPtr.Zero) return false;
            FlushAttachedCanvas();
            var srcPm = PeekPixels();
            return srcPm.ScalePixels(destination, sampling);
        }

        /// <summary>Header-only image bounds decode via `SKCodec` (zero full pixel decompression!).</summary>
        public static SKImageInfo DecodeBounds(ReadOnlySpan<byte> buffer)
        {
            if (buffer.IsEmpty) return SKImageInfo.Empty;
            if (FerroSkiaNative.HasV3)
            {
                FerroSkiaImageInfoNative info;
                fixed (byte* p = buffer)
                {
                    if (FerroSkiaNative.Api->CodecDecodeBounds(p, (nuint)buffer.Length, &info) != 0)
                        return SKImageInfo.FromNative(in info);
                }
            }
            using var img = SKImage.FromEncodedData(buffer);
            return img?.Info ?? SKImageInfo.Empty;
        }
        public static SKImageInfo DecodeBounds(byte[] buffer) => buffer is null ? SKImageInfo.Empty : DecodeBounds((ReadOnlySpan<byte>)buffer);
        public static SKImageInfo DecodeBounds(SKData data) => data is null ? SKImageInfo.Empty : DecodeBounds(data.AsSpan());
        public static SKImageInfo DecodeBounds(string filename)
        {
            if (string.IsNullOrEmpty(filename) || !File.Exists(filename)) return SKImageInfo.Empty;
            return DecodeBounds(File.ReadAllBytes(filename));
        }
        public static SKImageInfo DecodeBounds(Stream stream)
        {
            if (stream is null) return SKImageInfo.Empty;
            using var data = SKData.Create(stream);
            return data != null ? DecodeBounds(data) : SKImageInfo.Empty;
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
            if (_handle == IntPtr.Zero) return null;
            return PeekPixels().Encode(format, quality);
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
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterQuality quality) => ToShader(tmx, tmy, SKSamplingOptions.FromFilterQuality(quality));
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKMatrix localMatrix) => ToShader(tmx, tmy, SKSamplingOptions.Default, localMatrix);
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterQuality quality, SKMatrix localMatrix) => ToShader(tmx, tmy, SKSamplingOptions.FromFilterQuality(quality), localMatrix);
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKSamplingOptions sampling)
        {
            if (_handle == IntPtr.Zero) return null;
            FlushAttachedCanvas();
            var samp = sampling.ToNative();
            void* h = FerroSkiaNative.Api->BitmapToShader((void*)_handle, (int)tmx, (int)tmy, &samp, null);
            return h != null ? new SKShader((nint)h, true) : null;
        }
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKSamplingOptions sampling, SKMatrix localMatrix)
        {
            if (_handle == IntPtr.Zero) return null;
            FlushAttachedCanvas();
            var samp = sampling.ToNative();
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->BitmapToShader((void*)_handle, (int)tmx, (int)tmy, &samp, mp);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }

        protected override void DisposeNative()
        {
            _infoValid = false;
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->BitmapDestroy((void*)_handle);
        }
    }

    public unsafe partial class SKPicture
    {
        internal SKPicture(nint handle, bool owns) : base(handle, owns) { }

        public SKRect CullRect
        {
            get
            {
                if (_handle == IntPtr.Zero) return SKRect.Empty;
                FerroSkiaRectNative r;
                FerroSkiaNative.Api->PictureCullRect((void*)_handle, &r);
                return new SKRect(r.Left, r.Top, r.Right, r.Bottom);
            }
        }

        public int ApproximateBytesUsed => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? (int)FerroSkiaNative.Api->PictureApproxBytes((void*)_handle)
            : 0;

        public int ApproximateOperationCount => GetApproximateOperationCount(false);

        public int GetApproximateOperationCount(bool includeNested) => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? FerroSkiaNative.Api->PictureApproxOps((void*)_handle, includeNested ? (byte)1 : (byte)0)
            : 0;

        public SKData? Serialize()
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* d = FerroSkiaNative.Api->PictureSerialize((void*)_handle);
            return d != null ? new SKData((nint)d, true) : null;
        }
        public void Serialize(Stream stream)
        {
            if (stream is null) return;
            using var d = Serialize();
            d?.SaveTo(stream);
        }
        public void Serialize(SKWStream stream)
        {
            if (stream is null) return;
            using var d = Serialize();
            if (d != null && !d.IsEmpty)
                stream.Write(d.ToArray(), (int)d.Size);
        }

        public static SKPicture? Deserialize(nint data, int length)
        {
            if (data == IntPtr.Zero || length <= 0 || !FerroSkiaNative.HasV3) return null;
            void* p = FerroSkiaNative.Api->PictureDeserialize((byte*)data, (nuint)length);
            return p != null ? new SKPicture((nint)p, true) : null;
        }
        public static SKPicture? Deserialize(ReadOnlySpan<byte> data)
        {
            if (data.IsEmpty || !FerroSkiaNative.HasV3) return null;
            fixed (byte* bp = data)
            {
                void* p = FerroSkiaNative.Api->PictureDeserialize(bp, (nuint)data.Length);
                return p != null ? new SKPicture((nint)p, true) : null;
            }
        }
        public static SKPicture? Deserialize(SKData data) => data is null ? null : Deserialize(data.AsSpan());
        public static SKPicture? Deserialize(Stream stream)
        {
            if (stream is null) return null;
            using var d = SKData.Create(stream);
            return d != null ? Deserialize(d) : null;
        }
        public static SKPicture? Deserialize(SKStream stream)
        {
            if (stream is null) return null;
            using var d = stream.GetData();
            return d != null ? Deserialize(d) : null;
        }

        public SKShader? ToShader() => ToShader(SKShaderTileMode.Clamp, SKShaderTileMode.Clamp, SKFilterMode.Nearest, SKMatrix.Identity, SKRect.Empty);
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy) => ToShader(tmx, tmy, SKFilterMode.Nearest, SKMatrix.Identity, SKRect.Empty);
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterMode filterMode) => ToShader(tmx, tmy, filterMode, SKMatrix.Identity, SKRect.Empty);
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKRect tile) => ToShader(tmx, tmy, SKFilterMode.Nearest, SKMatrix.Identity, tile);
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterMode filterMode, SKRect tile) => ToShader(tmx, tmy, filterMode, SKMatrix.Identity, tile);
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKMatrix localMatrix, SKRect tile) => ToShader(tmx, tmy, SKFilterMode.Nearest, localMatrix, tile);
        public SKShader? ToShader(SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterMode filterMode, SKMatrix localMatrix, SKRect tile)
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            var tr = new FerroSkiaRectNative { Left = tile.Left, Top = tile.Top, Right = tile.Right, Bottom = tile.Bottom };
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->PictureToShader((void*)_handle, (int)tmx, (int)tmy, (int)filterMode, localMatrix.IsIdentity ? null : mp, tile.IsEmpty ? null : &tr);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }

        public void Playback(SKCanvas canvas) => canvas?.DrawPicture(this);

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->PictureDestroy((void*)_handle);
        }
    }

    public unsafe partial class SKPictureRecorder
    {
        private SKCanvas? _recordingCanvas;

        public SKPictureRecorder()
        {
            _handle = (nint)FerroSkiaNative.Api->PictureRecorderNew();
        }

        public SKCanvas? RecordingCanvas => _recordingCanvas;

        public SKCanvas BeginRecording(SKRect cullRect, bool useRTree)
        {
            if (_recordingCanvas != null)
            {
                _recordingCanvas.Flush();
                _recordingCanvas.InvalidateBorrowed();
                _recordingCanvas = null;
            }
            var r = new FerroSkiaRectNative { Left = cullRect.Left, Top = cullRect.Top, Right = cullRect.Right, Bottom = cullRect.Bottom };
            nint c = (nint)FerroSkiaNative.Api->PictureRecorderBeginBbh((void*)_handle, &r, useRTree ? (byte)1 : (byte)0);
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
            if (_handle == IntPtr.Zero) return null;
            void* pic = FerroSkiaNative.Api->PictureRecorderEnd((void*)_handle);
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
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->PictureRecorderDestroy((void*)_handle);
        }
    }

    public unsafe partial class SKRegion
    {
        public SKRegion()
        {
            _handle = (nint)FerroSkiaNative.Api->RegionNew();
        }
        public SKRegion(SKRectI rect) : this() => SetRect(rect);
        public SKRegion(SKRegion region) : this() { if (region != null) SetRegion(region); }
        public SKRegion(SKPath path) : this() { if (path != null) SetPath(path); }

        public bool IsEmpty => _handle == IntPtr.Zero || FerroSkiaNative.Api->RegionIsEmpty((void*)_handle) != 0;
        public SKRectI Bounds
        {
            get
            {
                if (_handle == IntPtr.Zero) return SKRectI.Empty;
                FerroSkiaIRectNative r;
                FerroSkiaNative.Api->RegionGetBounds((void*)_handle, &r);
                return new SKRectI(r.Left, r.Top, r.Right, r.Bottom);
            }
        }

        public void SetEmpty()
        {
            if (_handle != IntPtr.Zero)
            {
                FerroSkiaRing.FlushCurrentIfNativeRefs();
                FerroSkiaNative.Api->RegionSetEmpty((void*)_handle);
            }
        }
        public bool SetRect(SKRectI rect)
        {
            if (_handle == IntPtr.Zero) return false;
            FerroSkiaRing.FlushCurrentIfNativeRefs();
            var r = new FerroSkiaIRectNative { Left = rect.Left, Top = rect.Top, Right = rect.Right, Bottom = rect.Bottom };
            return FerroSkiaNative.Api->RegionSetRect((void*)_handle, &r) != 0;
        }
        public bool SetPath(SKPath path, SKRegion clip)
        {
            if (_handle == IntPtr.Zero || path is null || clip is null || clip._handle == IntPtr.Zero) return false;
            FerroSkiaRing.FlushCurrentIfNativeRefs();
            return FerroSkiaNative.Api->RegionSetPath((void*)_handle, path.SyncNativeHandle(), (void*)clip._handle) != 0;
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
            if (_handle == IntPtr.Zero) return false;
            FerroSkiaRing.FlushCurrentIfNativeRefs();
            var r = new FerroSkiaIRectNative { Left = rect.Left, Top = rect.Top, Right = rect.Right, Bottom = rect.Bottom };
            return FerroSkiaNative.Api->RegionOpRect((void*)_handle, &r, (int)op) != 0;
        }
        public bool Op(int left, int top, int right, int bottom, SKRegionOperation op) => Op(new SKRectI(left, top, right, bottom), op);
        public bool Op(SKRegion region, SKRegionOperation op)
        {
            if (_handle == IntPtr.Zero || region is null || region._handle == IntPtr.Zero) return false;
            FerroSkiaRing.FlushCurrentIfNativeRefs();
            return FerroSkiaNative.Api->RegionOpRegion((void*)_handle, (void*)region._handle, (int)op) != 0;
        }
        public bool Contains(int x, int y) => _handle != IntPtr.Zero && FerroSkiaNative.Api->RegionContains((void*)_handle, x, y) != 0;
        public bool Contains(SKPointI xy) => Contains(xy.X, xy.Y);

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->RegionDestroy((void*)_handle);
        }
    }

    public static unsafe partial class SKGraphics
    {
        public static void Init() { _ = FerroSkiaNative.IsAvailable; }
        public static void PurgeFontCache() { if (FerroSkiaNative.HasV3) FerroSkiaNative.Api->GraphicsPurgeFontCache(); }
        public static void PurgeResourceCache() { if (FerroSkiaNative.HasV3) FerroSkiaNative.Api->GraphicsPurgeResourceCache(); }
        public static void PurgeAllCaches() { if (FerroSkiaNative.HasV3) FerroSkiaNative.Api->GraphicsPurgeAllCaches(); }
        public static long GetFontCacheUsed() => FerroSkiaNative.HasV3 ? (long)FerroSkiaNative.Api->GraphicsFontCacheUsed() : 0;
        public static long GetFontCacheLimit() => FerroSkiaNative.HasV3 ? (long)FerroSkiaNative.Api->GraphicsFontCacheLimit() : 0;
        public static long SetFontCacheLimit(long bytes) => FerroSkiaNative.HasV3 ? (long)FerroSkiaNative.Api->GraphicsSetFontCacheLimit((nuint)Math.Max(0, bytes)) : 0;
        public static int GetFontCacheCountUsed() => FerroSkiaNative.HasV3 ? FerroSkiaNative.Api->GraphicsFontCacheCountUsed() : 0;
        public static int GetFontCacheCountLimit() => FerroSkiaNative.HasV3 ? FerroSkiaNative.Api->GraphicsFontCacheCountLimit() : 0;
        public static int SetFontCacheCountLimit(int count) => FerroSkiaNative.HasV3 ? FerroSkiaNative.Api->GraphicsSetFontCacheCountLimit(Math.Max(0, count)) : 0;
        public static long GetResourceCacheTotalBytesUsed() => FerroSkiaNative.HasV3 ? (long)FerroSkiaNative.Api->GraphicsResourceCacheUsed() : 0;
        public static long GetResourceCacheTotalByteLimit() => FerroSkiaNative.HasV3 ? (long)FerroSkiaNative.Api->GraphicsResourceCacheLimit() : 0;
        public static long SetResourceCacheTotalByteLimit(long bytes) => FerroSkiaNative.HasV3 ? (long)FerroSkiaNative.Api->GraphicsSetResourceCacheLimit((nuint)Math.Max(0, bytes)) : 0;
        public static long GetResourceCacheSingleAllocationByteLimit() => FerroSkiaNative.HasV3 ? (long)FerroSkiaNative.Api->GraphicsResourceCacheSingleLimit() : 0;
        public static long SetResourceCacheSingleAllocationByteLimit(long bytes) => FerroSkiaNative.HasV3 ? (long)FerroSkiaNative.Api->GraphicsSetResourceCacheSingleLimit((nuint)Math.Max(0, bytes)) : 0;
    }
}
