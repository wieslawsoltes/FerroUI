#nullable enable
using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using FerroUI.SkiaSharp.Interop;

namespace SkiaSharp
{
    /// <summary>
    /// High-performance SkiaSharp v4 `SKPathBuilder`:
    /// - Records verbs &amp; points in zero-P/Invoke managed buffers!
    /// - `Detach()` transfers the managed buffers directly to an `SKPath` (0 copies, 0 P/Invoke!)
    ///   so drawing via `SKCanvas.DrawPath` streams straight into `FerroSkiaRing v2`!
    /// - `Snapshot()` clones into a new `SKPath` while preserving builder state.
    /// - Complex operations (`AddRect`/`AddRoundRect`/`AddOval`/`AddCircle`/`AddArc`/`ArcTo`/`AddPath`)
    ///   promote cleanly to an internal `SKPath` accumulator so 100% of Skia geometry semantics hold.
    /// </summary>
    public unsafe partial class SKPathBuilder
    {
        private byte[] _verbs = Array.Empty<byte>();
        private int _verbCount;
        private float[] _xy = Array.Empty<float>();
        private int _pointCount;
        private float[] _conics = Array.Empty<float>();
        private int _conicCount;
        private SKPathFillType _fillType = SKPathFillType.Winding;
        private int _moveCount;
        private bool _hasCurves;
        private bool _closed;
        private bool _verbAfterClose;
        private SKPath? _promoted;

        public SKPathBuilder() : base(IntPtr.Zero, owns: false) { }

        public SKPathBuilder(SKPath path) : base(IntPtr.Zero, owns: false)
        {
            if (path != null)
            {
                _fillType = path.FillType;
                _promoted = new SKPath(path);
            }
        }

        public SKPathFillType FillType
        {
            get => _promoted != null ? _promoted.FillType : _fillType;
            set
            {
                _fillType = value;
                if (_promoted != null) _promoted.FillType = value;
            }
        }

        private int _hintVerbCap = 32;
        private int _hintPointCap = 64;
        private int _hintConicCap = 8;
        private bool _pooledVerbs;
        private bool _pooledXy;
        private bool _pooledConics;

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void GrowVerbs(int need)
        {
            int newCap = Math.Max(_hintVerbCap, Math.Max(_verbs.Length * 2, need));
            var next = System.Buffers.ArrayPool<byte>.Shared.Rent(newCap);
            if (_verbCount > 0) Array.Copy(_verbs, next, _verbCount);
            var old = _verbs;
            _verbs = next;
            if (_pooledVerbs && old.Length > 0) System.Buffers.ArrayPool<byte>.Shared.Return(old);
            _pooledVerbs = true;
            if (next.Length > _hintVerbCap) _hintVerbCap = Math.Min(next.Length, 4096);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void GrowPoints(int needFloats)
        {
            int newCap = Math.Max(_hintPointCap, Math.Max(_xy.Length * 2, needFloats));
            var next = System.Buffers.ArrayPool<float>.Shared.Rent(newCap);
            if (_pointCount > 0) Array.Copy(_xy, next, _pointCount * 2);
            var old = _xy;
            _xy = next;
            if (_pooledXy && old.Length > 0) System.Buffers.ArrayPool<float>.Shared.Return(old);
            _pooledXy = true;
            if (next.Length > _hintPointCap) _hintPointCap = Math.Min(next.Length, 8192);
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void GrowConics(int need)
        {
            int newCap = Math.Max(_hintConicCap, Math.Max(_conics.Length * 2, need));
            var next = System.Buffers.ArrayPool<float>.Shared.Rent(newCap);
            if (_conicCount > 0) Array.Copy(_conics, next, _conicCount);
            var old = _conics;
            _conics = next;
            if (_pooledConics && old.Length > 0) System.Buffers.ArrayPool<float>.Shared.Return(old);
            _pooledConics = true;
            if (next.Length > _hintConicCap) _hintConicCap = Math.Min(next.Length, 1024);
        }

        private void ReturnOwnPooledArrays()
        {
            if (_pooledVerbs)
            {
                _pooledVerbs = false;
                var a = _verbs;
                _verbs = Array.Empty<byte>();
                if (a.Length > 0) System.Buffers.ArrayPool<byte>.Shared.Return(a);
            }
            if (_pooledXy)
            {
                _pooledXy = false;
                var a = _xy;
                _xy = Array.Empty<float>();
                if (a.Length > 0) System.Buffers.ArrayPool<float>.Shared.Return(a);
            }
            if (_pooledConics)
            {
                _pooledConics = false;
                var a = _conics;
                _conics = Array.Empty<float>();
                if (a.Length > 0) System.Buffers.ArrayPool<float>.Shared.Return(a);
            }
        }

        private SKPath Promote()
        {
            if (_promoted != null) return _promoted;
            var p = new SKPath();
            if (_verbCount > 0 || _fillType != SKPathFillType.Winding)
            {
                p.LoadFromManagedArrays(_fillType, _verbs, _verbCount, _xy, _pointCount, _conics, _conicCount, _moveCount, _hasCurves, _closed, _verbAfterClose, _pooledVerbs, _pooledXy, _pooledConics);
                _verbs = Array.Empty<byte>(); _xy = Array.Empty<float>(); _conics = Array.Empty<float>();
                _pooledVerbs = false; _pooledXy = false; _pooledConics = false;
                _verbCount = 0; _pointCount = 0; _conicCount = 0; _moveCount = 0;
                _hasCurves = false; _closed = false; _verbAfterClose = false;
            }
            _promoted = p;
            return p;
        }

        private SKPoint LastPoint => _promoted != null
            ? _promoted.LastPoint
            : (_pointCount > 0 ? new SKPoint(_xy[(_pointCount - 1) * 2], _xy[(_pointCount - 1) * 2 + 1]) : SKPoint.Empty);

        public SKPath Detach()
        {
            if (_promoted != null)
            {
                var p = _promoted;
                _promoted = null;
                _fillType = SKPathFillType.Winding;
                return p;
            }
            var result = new SKPath();
            result.LoadFromManagedArrays(_fillType, _verbs, _verbCount, _xy, _pointCount, _conics, _conicCount, _moveCount, _hasCurves, _closed, _verbAfterClose, _pooledVerbs, _pooledXy, _pooledConics);
            _verbs = Array.Empty<byte>();
            _xy = Array.Empty<float>();
            _conics = Array.Empty<float>();
            _pooledVerbs = false; _pooledXy = false; _pooledConics = false;
            _verbCount = 0; _pointCount = 0; _conicCount = 0; _moveCount = 0;
            _hasCurves = false; _closed = false; _verbAfterClose = false;
            _fillType = SKPathFillType.Winding;
            return result;
        }

        public SKPath Snapshot()
        {
            if (_promoted != null)
                return new SKPath(_promoted);
            var result = new SKPath();
            byte[] vCopy = _verbCount > 0 ? _verbs.AsSpan(0, _verbCount).ToArray() : Array.Empty<byte>();
            float[] xyCopy = _pointCount > 0 ? _xy.AsSpan(0, _pointCount * 2).ToArray() : Array.Empty<float>();
            float[] cCopy = _conicCount > 0 ? _conics.AsSpan(0, _conicCount).ToArray() : Array.Empty<float>();
            result.LoadFromManagedArrays(_fillType, vCopy, _verbCount, xyCopy, _pointCount, cCopy, _conicCount, _moveCount, _hasCurves, _closed, _verbAfterClose);
            return result;
        }

        public void Reset()
        {
            _promoted?.Dispose();
            _promoted = null;
            _verbCount = 0; _pointCount = 0; _conicCount = 0; _moveCount = 0;
            _hasCurves = false; _closed = false; _verbAfterClose = false;
            _fillType = SKPathFillType.Winding;
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void MoveTo(float x, float y)
        {
            if (_promoted != null) { _promoted.MoveTo(x, y); return; }
            if (_closed) _verbAfterClose = true;
            int vc = _verbCount, pc2 = _pointCount * 2;
            if ((uint)vc >= (uint)_verbs.Length) GrowVerbs(vc + 1);
            if ((uint)(pc2 + 1) >= (uint)_xy.Length) GrowPoints(pc2 + 2);
            _verbs[vc] = 0; _verbCount = vc + 1;
            _xy[pc2] = x; _xy[pc2 + 1] = y; _pointCount++;
            _moveCount++;
        }
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void MoveTo(SKPoint point) => MoveTo(point.X, point.Y);
        public void RMoveTo(float dx, float dy) { var lp = LastPoint; MoveTo(lp.X + dx, lp.Y + dy); }
        public void RMoveTo(SKPoint point) => RMoveTo(point.X, point.Y);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void LineTo(float x, float y)
        {
            if (_promoted != null) { _promoted.LineTo(x, y); return; }
            int vc = _verbCount;
            if (vc == 0) { MoveTo(0f, 0f); vc = _verbCount; }
            if (_closed) _verbAfterClose = true;
            int pc2 = _pointCount * 2;
            if ((uint)vc >= (uint)_verbs.Length) GrowVerbs(vc + 1);
            if ((uint)(pc2 + 1) >= (uint)_xy.Length) GrowPoints(pc2 + 2);
            _verbs[vc] = 1; _verbCount = vc + 1;
            _xy[pc2] = x; _xy[pc2 + 1] = y; _pointCount++;
        }
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void LineTo(SKPoint point) => LineTo(point.X, point.Y);
        public void RLineTo(float dx, float dy) { var lp = LastPoint; LineTo(lp.X + dx, lp.Y + dy); }
        public void RLineTo(SKPoint point) => RLineTo(point.X, point.Y);

        public void QuadTo(float x0, float y0, float x1, float y1)
        {
            if (_promoted != null) { _promoted.QuadTo(x0, y0, x1, y1); return; }
            if (_closed) _verbAfterClose = true;
            if (_verbCount == 0) MoveTo(0f, 0f);
            if (_verbCount + 1 > _verbs.Length) GrowVerbs(_verbCount + 1);
            if ((_pointCount + 2) * 2 > _xy.Length) GrowPoints((_pointCount + 2) * 2);
            _verbs[_verbCount++] = 2;
            int i = _pointCount * 2; _pointCount += 2;
            _xy[i] = x0; _xy[i + 1] = y0; _xy[i + 2] = x1; _xy[i + 3] = y1;
            _hasCurves = true;
        }
        public void QuadTo(SKPoint point0, SKPoint point1) => QuadTo(point0.X, point0.Y, point1.X, point1.Y);
        public void RQuadTo(float dx0, float dy0, float dx1, float dy1) { var lp = LastPoint; QuadTo(lp.X + dx0, lp.Y + dy0, lp.X + dx1, lp.Y + dy1); }
        public void RQuadTo(SKPoint point0, SKPoint point1) => RQuadTo(point0.X, point0.Y, point1.X, point1.Y);

        public void ConicTo(float x0, float y0, float x1, float y1, float w)
        {
            if (_promoted != null) { _promoted.ConicTo(x0, y0, x1, y1, w); return; }
            if (_closed) _verbAfterClose = true;
            if (_verbCount == 0) MoveTo(0f, 0f);
            if (_verbCount + 1 > _verbs.Length) GrowVerbs(_verbCount + 1);
            if ((_pointCount + 2) * 2 > _xy.Length) GrowPoints((_pointCount + 2) * 2);
            if (_conicCount + 1 > _conics.Length) GrowConics(_conicCount + 1);
            _verbs[_verbCount++] = 3;
            int i = _pointCount * 2; _pointCount += 2;
            _xy[i] = x0; _xy[i + 1] = y0; _xy[i + 2] = x1; _xy[i + 3] = y1;
            _conics[_conicCount++] = w;
            _hasCurves = true;
        }
        public void ConicTo(SKPoint point0, SKPoint point1, float w) => ConicTo(point0.X, point0.Y, point1.X, point1.Y, w);
        public void RConicTo(float dx0, float dy0, float dx1, float dy1, float w) { var lp = LastPoint; ConicTo(lp.X + dx0, lp.Y + dy0, lp.X + dx1, lp.Y + dy1, w); }
        public void RConicTo(SKPoint point0, SKPoint point1, float w) => RConicTo(point0.X, point0.Y, point1.X, point1.Y, w);

        public void CubicTo(float x0, float y0, float x1, float y1, float x2, float y2)
        {
            if (_promoted != null) { _promoted.CubicTo(x0, y0, x1, y1, x2, y2); return; }
            if (_closed) _verbAfterClose = true;
            if (_verbCount == 0) MoveTo(0f, 0f);
            if (_verbCount + 1 > _verbs.Length) GrowVerbs(_verbCount + 1);
            if ((_pointCount + 3) * 2 > _xy.Length) GrowPoints((_pointCount + 3) * 2);
            _verbs[_verbCount++] = 4;
            int i = _pointCount * 2; _pointCount += 3;
            _xy[i] = x0; _xy[i + 1] = y0; _xy[i + 2] = x1; _xy[i + 3] = y1; _xy[i + 4] = x2; _xy[i + 5] = y2;
            _hasCurves = true;
        }
        public void CubicTo(SKPoint point0, SKPoint point1, SKPoint point2) => CubicTo(point0.X, point0.Y, point1.X, point1.Y, point2.X, point2.Y);
        public void RCubicTo(float dx0, float dy0, float dx1, float dy1, float dx2, float dy2) { var lp = LastPoint; CubicTo(lp.X + dx0, lp.Y + dy0, lp.X + dx1, lp.Y + dy1, lp.X + dx2, lp.Y + dy2); }
        public void RCubicTo(SKPoint point0, SKPoint point1, SKPoint point2) => RCubicTo(point0.X, point0.Y, point1.X, point1.Y, point2.X, point2.Y);

        public void ArcTo(SKPoint r, float xAxisRotate, SKPathArcSize largeArc, SKPathDirection sweep, SKPoint xy)
            => Promote().ArcTo(r, xAxisRotate, largeArc, sweep, xy);
        public void ArcTo(float rx, float ry, float xAxisRotate, SKPathArcSize largeArc, SKPathDirection sweep, float x, float y)
            => Promote().ArcTo(rx, ry, xAxisRotate, largeArc, sweep, x, y);
        public void ArcTo(SKRect oval, float startAngle, float sweepAngle, bool forceMoveTo)
            => Promote().ArcTo(oval, startAngle, sweepAngle, forceMoveTo);
        public void ArcTo(SKPoint point1, SKPoint point2, float radius)
            => Promote().ArcTo(point1, point2, radius);
        public void ArcTo(float x1, float y1, float x2, float y2, float radius)
            => Promote().ArcTo(x1, y1, x2, y2, radius);
        public void RArcTo(SKPoint r, float xAxisRotate, SKPathArcSize largeArc, SKPathDirection sweep, SKPoint xy)
            => Promote().RArcTo(r, xAxisRotate, largeArc, sweep, xy);
        public void RArcTo(float rx, float ry, float xAxisRotate, SKPathArcSize largeArc, SKPathDirection sweep, float x, float y)
            => Promote().RArcTo(rx, ry, xAxisRotate, largeArc, sweep, x, y);

        public void Close()
        {
            if (_promoted != null) { _promoted.Close(); return; }
            if (_verbCount + 1 > _verbs.Length) GrowVerbs(_verbCount + 1);
            _verbs[_verbCount++] = 5;
            _closed = true;
        }

        public void AddRect(SKRect rect, SKPathDirection direction = SKPathDirection.Clockwise) => Promote().AddRect(rect, direction);
        public void AddRect(SKRect rect, SKPathDirection direction, uint startIndex) => Promote().AddRect(rect, direction, startIndex);
        public void AddRoundRect(SKRoundRect rect, SKPathDirection direction = SKPathDirection.Clockwise) => Promote().AddRoundRect(rect, direction);
        public void AddRoundRect(SKRoundRect rect, SKPathDirection direction, uint startIndex) => Promote().AddRoundRect(rect, direction, startIndex);
        public void AddRoundRect(SKRect rect, float rx, float ry, SKPathDirection dir = SKPathDirection.Clockwise) => Promote().AddRoundRect(rect, rx, ry, dir);
        public void AddOval(SKRect rect, SKPathDirection direction = SKPathDirection.Clockwise) => Promote().AddOval(rect, direction);
        public void AddArc(SKRect oval, float startAngle, float sweepAngle) => Promote().AddArc(oval, startAngle, sweepAngle);
        public void AddCircle(float x, float y, float radius, SKPathDirection dir = SKPathDirection.Clockwise) => Promote().AddCircle(x, y, radius, dir);

        public void AddPoly(ReadOnlySpan<SKPoint> points, bool close = true)
        {
            if (points.IsEmpty) return;
            if (_promoted != null) { _promoted.AddPoly(points, close); return; }
            if (_closed) _verbAfterClose = true;
            int n = points.Length;
            int vNeed = _verbCount + n + (close ? 1 : 0);
            if (vNeed > _verbs.Length) GrowVerbs(vNeed);
            int pNeed = (_pointCount + n) * 2;
            if (pNeed > _xy.Length) GrowPoints(pNeed);
            _verbs[_verbCount++] = 0;
            if (n > 1) _verbs.AsSpan(_verbCount, n - 1).Fill(1);
            _verbCount += n - 1;
            if (close) { _verbs[_verbCount++] = 5; _closed = true; }
            MemoryMarshal.Cast<SKPoint, float>(points).CopyTo(_xy.AsSpan(_pointCount * 2, n * 2));
            _pointCount += n;
            _moveCount++;
        }
        public void AddPoly(SKPoint[] points, bool close = true) { if (points != null) AddPoly((ReadOnlySpan<SKPoint>)points, close); }

        public void AddPath(SKPath other, float dx, float dy, SKPathAddMode mode = SKPathAddMode.Append) => Promote().AddPath(other, dx, dy, mode);
        public void AddPath(SKPath other, ref SKMatrix matrix, SKPathAddMode mode = SKPathAddMode.Append) => Promote().AddPath(other, in matrix, mode);
        public void AddPath(SKPath other, SKPathAddMode mode = SKPathAddMode.Append) => Promote().AddPath(other, mode);
        public void ReverseAddPath(SKPath other) => Promote().AddPathReverse(other);

        protected override void DisposeManaged()
        {
            _promoted?.Dispose();
            _promoted = null;
            ReturnOwnPooledArrays();
        }

        protected override void DisposeUnownedManaged() => DisposeManaged();
    }

    public unsafe partial class SKPathMeasure
    {
        public SKPathMeasure() : base(IntPtr.Zero, owns: false)
        {
            if (FerroSkiaNative.HasV3)
                AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->PathMeasureNew(null, 0, 1f));
        }

        public SKPathMeasure(SKPath path, bool forceClosed = false, float resScale = 1f) : base(IntPtr.Zero, owns: false)
        {
            if (FerroSkiaNative.HasV3)
                AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->PathMeasureNew(path != null ? path.SyncNativeHandle() : null, forceClosed ? (byte)1 : (byte)0, resScale));
        }

        public float Length => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? FerroSkiaNative.Api->PathMeasureLength((void*)_handle)
            : 0f;

        public bool IsClosed => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            && FerroSkiaNative.Api->PathMeasureIsClosed((void*)_handle) != 0;

        public void SetPath(SKPath path) => SetPath(path, false);
        public void SetPath(SKPath path, bool forceClosed)
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->PathMeasureSetPath((void*)_handle, path != null ? path.SyncNativeHandle() : null, forceClosed ? (byte)1 : (byte)0);
        }

        public bool NextContour() => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            && FerroSkiaNative.Api->PathMeasureNextContour((void*)_handle) != 0;

        public bool GetPositionAndTangent(float distance, out SKPoint position, out SKPoint tangent)
        {
            position = SKPoint.Empty; tangent = SKPoint.Empty;
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return false;
            float px = 0, py = 0, tx = 0, ty = 0;
            if (FerroSkiaNative.Api->PathMeasurePosTan((void*)_handle, distance, &px, &py, &tx, &ty) == 0)
                return false;
            position = new SKPoint(px, py);
            tangent = new SKPoint(tx, ty);
            return true;
        }

        public bool GetPosition(float distance, out SKPoint position) => GetPositionAndTangent(distance, out position, out _);
        public SKPoint GetPosition(float distance) => GetPositionAndTangent(distance, out var p, out _) ? p : SKPoint.Empty;
        public bool GetTangent(float distance, out SKPoint tangent) => GetPositionAndTangent(distance, out _, out tangent);
        public SKPoint GetTangent(float distance) => GetPositionAndTangent(distance, out _, out var t) ? t : SKPoint.Empty;

        public bool GetMatrix(float distance, out SKMatrix matrix, SKPathMeasureMatrixFlags flags)
        {
            matrix = SKMatrix.Identity;
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return false;
            Span<float> m = stackalloc float[9];
            fixed (float* mp = m)
            {
                if (FerroSkiaNative.Api->PathMeasureMatrix((void*)_handle, distance, (uint)flags, mp) == 0)
                    return false;
            }
            matrix = new SKMatrix(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8]);
            return true;
        }

        public SKMatrix GetMatrix(float distance, SKPathMeasureMatrixFlags flags)
            => GetMatrix(distance, out var m, flags) ? m : SKMatrix.Identity;

        public bool GetSegment(float start, float stop, SKPath dst, bool startWithMoveTo)
        {
            if (_handle == IntPtr.Zero || dst is null || !FerroSkiaNative.HasV3) return false;
            dst.PromoteToNative();
            return FerroSkiaNative.Api->PathMeasureSegment((void*)_handle, start, stop, (void*)dst._handle, startWithMoveTo ? (byte)1 : (byte)0) != 0;
        }

        public SKPath? GetSegment(float start, float stop, bool startWithMoveTo)
        {
            var dst = new SKPath();
            if (GetSegment(start, stop, dst, startWithMoveTo)) return dst;
            dst.Dispose();
            return null;
        }

        public bool GetSegment(float start, float stop, SKPathBuilder dst, bool startWithMoveTo)
        {
            if (dst is null) return false;
            using var tmp = new SKPath();
            if (!GetSegment(start, stop, tmp, startWithMoveTo)) return false;
            dst.AddPath(tmp);
            return true;
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->PathMeasureDestroy((void*)_handle);
        }
    }
}
