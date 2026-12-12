#nullable enable
using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using FerroUI.SkiaSharp.Interop;

namespace SkiaSharp
{
    /// <summary>
    /// High-performance SKPaint maintaining a 16-byte inline POD shadow in managed memory.
    /// Mutating Color, Style, StrokeWidth, IsAntialias, BlendMode, etc. performs ZERO P/Invoke
    /// and ZERO native allocations; when drawn on SKCanvas without Shader/Filters/PathEffect,
    /// the 16-byte POD is encoded inline into FerroSkiaRing!
    /// </summary>
    public unsafe partial class SKPaint
    {
        private uint _color = 0xFF000000u;
        private SKPaintStyle _style = SKPaintStyle.Fill;
        private SKStrokeCap _strokeCap = SKStrokeCap.Butt;
        private SKStrokeJoin _strokeJoin = SKStrokeJoin.Miter;
        private SKBlendMode _blendMode = SKBlendMode.SrcOver;
        private bool _isAntialias;
        private bool _isDither;
        private float _strokeWidth;
        private float _strokeMiter = 4f;
        private SKFilterQuality _filterQuality;

        // Legacy text properties on SKPaint (SkiaSharp compat)
        private float _textSize = 12f;
        private float _textScaleX = 1f;
        private float _textSkewX;
        private SKTextAlign _textAlign = SKTextAlign.Left;
        private SKTextEncoding _textEncoding = SKTextEncoding.Utf8;
        private SKTypeface? _typeface;
        private bool _subpixelText;
        private bool _fakeBoldText;
        private bool _isLinearText;
        private bool _lcdRenderText;

        // Attached native effects
        private SKShader? _shader;
        private SKColorFilter? _colorFilter;
        private SKImageFilter? _imageFilter;
        private SKMaskFilter? _maskFilter;
        private SKPathEffect? _pathEffect;

        private bool _podDirty = true;

        public SKPaint() { }

        public SKPaint(SKFont font)
        {
            if (font != null)
            {
                _typeface = font.Typeface;
                _textSize = font.Size;
                _textScaleX = font.ScaleX;
                _textSkewX = font.SkewX;
                _subpixelText = font.Subpixel;
                _fakeBoldText = font.Embolden;
                _isLinearText = font.LinearMetrics;
            }
        }

        internal bool HasNativeEffects
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => _shader != null || _colorFilter != null || _imageFilter != null || _maskFilter != null || _pathEffect != null;
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal FerroSkiaInlinePaintNative PackInlinePod()
        {
            uint flags = ((uint)_style & 0x3u)
                | (((uint)_strokeCap & 0x3u) << 2)
                | (((uint)_strokeJoin & 0x3u) << 4)
                | (((uint)_blendMode & 0x3Fu) << 6)
                | (_isAntialias ? (1u << 12) : 0u)
                | (_isDither ? (1u << 13) : 0u);
            return new FerroSkiaInlinePaintNative
            {
                Color = _color,
                Flags = flags,
                StrokeWidth = _strokeWidth,
                StrokeMiter = _strokeMiter,
            };
        }

        /// <summary>
        /// Returns null when the paint can use the zero-overhead inline POD fast path,
        /// or a synchronized native `skia_safe::Paint*` when effects/shaders are attached.
        /// </summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal void* ResolveNativePaintIfNeeded(out FerroSkiaInlinePaintNative pod)
        {
            pod = PackInlinePod();
            if (!HasNativeEffects) return null;
            return EnsureNativePaintSynced(in pod);
        }

        internal void* EnsureNativePaintSynced()
        {
            var pod = PackInlinePod();
            return EnsureNativePaintSynced(in pod);
        }

        internal void* EnsureNativePaintSynced(in FerroSkiaInlinePaintNative pod)
        {
            if (Handle == IntPtr.Zero)
            {
                Handle = (nint)FerroSkiaNative.Api->PaintNew();
                _podDirty = true;
                SyncEffectsToNative();
            }
            if (_podDirty)
            {
                FerroSkiaRing.FlushCurrentIfNativeRefs();
                var copy = pod;
                FerroSkiaNative.Api->PaintSyncPod((void*)Handle, &copy);
                _podDirty = false;
            }
            return (void*)Handle;
        }

        private void SyncEffectsToNative()
        {
            if (Handle == IntPtr.Zero) return;
            var api = FerroSkiaNative.Api;
            void* p = (void*)Handle;
            if (_shader != null) api->PaintSetShader(p, (void*)_shader.Handle);
            if (_colorFilter != null) api->PaintSetColorFilter(p, (void*)_colorFilter.Handle);
            if (_imageFilter != null) api->PaintSetImageFilter(p, (void*)_imageFilter.Handle);
            if (_maskFilter != null) api->PaintSetMaskFilter(p, (void*)_maskFilter.Handle);
            if (_pathEffect != null) api->PaintSetPathEffect(p, (void*)_pathEffect.Handle);
        }

        public SKColor Color
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => new(_color);
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set { if (_color != value._color) { _color = value._color; _podDirty = true; } }
        }

        public SKColorF ColorF
        {
            get => (SKColorF)Color;
            set => Color = (SKColor)value;
        }

        public void SetColor(SKColorF color, SKColorSpace? colorspace) => ColorF = color;

        public SKPaintStyle Style
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => _style;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set { if (_style != value) { _style = value; _podDirty = true; } }
        }

        public bool IsStroke
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => _style == SKPaintStyle.Stroke;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set => Style = value ? SKPaintStyle.Stroke : SKPaintStyle.Fill;
        }

        public float StrokeWidth
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => _strokeWidth;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set { if (_strokeWidth != value) { _strokeWidth = value; _podDirty = true; } }
        }

        public float StrokeMiter
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => _strokeMiter;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set { if (_strokeMiter != value) { _strokeMiter = value; _podDirty = true; } }
        }

        public SKStrokeCap StrokeCap
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => _strokeCap;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set { if (_strokeCap != value) { _strokeCap = value; _podDirty = true; } }
        }

        public SKStrokeJoin StrokeJoin
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => _strokeJoin;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set { if (_strokeJoin != value) { _strokeJoin = value; _podDirty = true; } }
        }

        public SKBlendMode BlendMode
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => _blendMode;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set { if (_blendMode != value) { _blendMode = value; _podDirty = true; } }
        }

        public bool IsAntialias
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => _isAntialias;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set { if (_isAntialias != value) { _isAntialias = value; _podDirty = true; } }
        }

        public bool IsDither
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => _isDither;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set { if (_isDither != value) { _isDither = value; _podDirty = true; } }
        }

        public SKFilterQuality FilterQuality { get => _filterQuality; set => _filterQuality = value; }

        public SKShader? Shader
        {
            get => _shader;
            set
            {
                _shader = value;
                if (Handle != IntPtr.Zero)
                {
                    FerroSkiaRing.FlushCurrentIfNativeRefs();
                    FerroSkiaNative.Api->PaintSetShader((void*)Handle, value != null ? (void*)value.Handle : null);
                }
            }
        }

        public SKColorFilter? ColorFilter
        {
            get => _colorFilter;
            set
            {
                _colorFilter = value;
                if (Handle != IntPtr.Zero)
                {
                    FerroSkiaRing.FlushCurrentIfNativeRefs();
                    FerroSkiaNative.Api->PaintSetColorFilter((void*)Handle, value != null ? (void*)value.Handle : null);
                }
            }
        }

        public SKImageFilter? ImageFilter
        {
            get => _imageFilter;
            set
            {
                _imageFilter = value;
                if (Handle != IntPtr.Zero)
                {
                    FerroSkiaRing.FlushCurrentIfNativeRefs();
                    FerroSkiaNative.Api->PaintSetImageFilter((void*)Handle, value != null ? (void*)value.Handle : null);
                }
            }
        }

        public SKMaskFilter? MaskFilter
        {
            get => _maskFilter;
            set
            {
                _maskFilter = value;
                if (Handle != IntPtr.Zero)
                {
                    FerroSkiaRing.FlushCurrentIfNativeRefs();
                    FerroSkiaNative.Api->PaintSetMaskFilter((void*)Handle, value != null ? (void*)value.Handle : null);
                }
            }
        }

        public SKPathEffect? PathEffect
        {
            get => _pathEffect;
            set
            {
                _pathEffect = value;
                if (Handle != IntPtr.Zero)
                {
                    FerroSkiaRing.FlushCurrentIfNativeRefs();
                    FerroSkiaNative.Api->PaintSetPathEffect((void*)Handle, value != null ? (void*)value.Handle : null);
                }
            }
        }

        public float TextSize { get => _textSize; set => _textSize = value; }
        public float TextScaleX { get => _textScaleX; set => _textScaleX = value; }
        public float TextSkewX { get => _textSkewX; set => _textSkewX = value; }
        public SKTextAlign TextAlign { get => _textAlign; set => _textAlign = value; }
        public SKTextEncoding TextEncoding { get => _textEncoding; set => _textEncoding = value; }
        public SKTypeface? Typeface { get => _typeface; set => _typeface = value; }
        public bool SubpixelText { get => _subpixelText; set => _subpixelText = value; }
        public bool FakeBoldText { get => _fakeBoldText; set => _fakeBoldText = value; }
        public bool IsLinearText { get => _isLinearText; set => _isLinearText = value; }
        public bool LcdRenderText { get => _lcdRenderText; set => _lcdRenderText = value; }

        public SKFont ToFont()
        {
            var f = new SKFont(_typeface ?? SKTypeface.Default, _textSize, _textScaleX, _textSkewX);
            f.Subpixel = _subpixelText;
            f.Embolden = _fakeBoldText;
            f.LinearMetrics = _isLinearText;
            return f;
        }

        public float FontSpacing { get { using var f = ToFont(); return f.Spacing; } }
        public SKFontMetrics FontMetrics { get { using var f = ToFont(); return f.Metrics; } }
        public float GetFontMetrics(out SKFontMetrics metrics) { using var f = ToFont(); return f.GetFontMetrics(out metrics); }
        public float MeasureText(string text) { using var f = ToFont(); return f.MeasureText(text, this); }
        public float MeasureText(ReadOnlySpan<char> text) { using var f = ToFont(); return f.MeasureText(text, this); }
        public float MeasureText(string text, ref SKRect bounds) { using var f = ToFont(); float w = f.MeasureText(text, out var b, this); bounds = b; return w; }
        public float MeasureText(ReadOnlySpan<char> text, ref SKRect bounds) { using var f = ToFont(); float w = f.MeasureText(text, out var b, this); bounds = b; return w; }

        public void Reset()
        {
            _color = 0xFF000000u; _style = SKPaintStyle.Fill; _strokeCap = SKStrokeCap.Butt;
            _strokeJoin = SKStrokeJoin.Miter; _blendMode = SKBlendMode.SrcOver;
            _isAntialias = false; _isDither = false; _strokeWidth = 0f; _strokeMiter = 4f;
            _shader = null; _colorFilter = null; _imageFilter = null; _maskFilter = null; _pathEffect = null;
            _textSize = 12f; _textScaleX = 1f; _textSkewX = 0f; _textAlign = SKTextAlign.Left; _typeface = null;
            _podDirty = true;
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->PaintReset((void*)Handle);
        }

        public SKPaint Clone()
        {
            var p = new SKPaint
            {
                _color = _color, _style = _style, _strokeCap = _strokeCap, _strokeJoin = _strokeJoin,
                _blendMode = _blendMode, _isAntialias = _isAntialias, _isDither = _isDither,
                _strokeWidth = _strokeWidth, _strokeMiter = _strokeMiter, _filterQuality = _filterQuality,
                _textSize = _textSize, _textScaleX = _textScaleX, _textSkewX = _textSkewX,
                _textAlign = _textAlign, _textEncoding = _textEncoding, _typeface = _typeface,
                _subpixelText = _subpixelText, _fakeBoldText = _fakeBoldText, _isLinearText = _isLinearText,
                _lcdRenderText = _lcdRenderText, _shader = _shader, _colorFilter = _colorFilter,
                _imageFilter = _imageFilter, _maskFilter = _maskFilter, _pathEffect = _pathEffect,
                _podDirty = true,
            };
            return p;
        }

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero)
                FerroSkiaNative.Api->PaintDestroy((void*)Handle);
        }
    }

    /// <summary>
    /// High-performance SKPath with managed verb/point batching:
    /// - Recording MoveTo/LineTo/QuadTo/ConicTo/CubicTo/Close/AddPoly performs ZERO P/Invoke per vertex!
    /// - Single-contour MoveTo+LineTo(+Close) polylines can be streamed straight into FerroSkiaRing
    ///   without even creating a native skia_safe::Path!
    /// - Complex paths upload all verbs & points in ONE single bulk C ABI call.
    /// </summary>
    public unsafe partial class SKPath
    {
        private byte[] _verbs = Array.Empty<byte>();
        private int _verbCount;
        private float[] _xy = Array.Empty<float>();
        private int _pointCount;
        private float[] _conics = Array.Empty<float>();
        private int _conicCount;
        private SKPathFillType _fillType = SKPathFillType.Winding;
        private bool _nativeDirty;
        private bool _managedOnly = true;
        private int _moveCount;
        private bool _hasCurves;
        private bool _closed;

        public SKPath() { }

        internal SKPath(nint nativeHandle, bool owns) : base(nativeHandle, owns)
        {
            _managedOnly = false;
            _nativeDirty = false;
            if (nativeHandle != IntPtr.Zero)
                _fillType = (SKPathFillType)FerroSkiaNative.Api->PathGetFillType((void*)nativeHandle);
        }

        public SKPath(SKPath path)
        {
            if (path is null) return;
            _fillType = path._fillType;
            if (path._managedOnly)
            {
                _verbCount = path._verbCount;
                _pointCount = path._pointCount;
                _conicCount = path._conicCount;
                if (_verbCount > 0) { _verbs = new byte[_verbCount]; Array.Copy(path._verbs, _verbs, _verbCount); }
                if (_pointCount > 0) { _xy = new float[_pointCount * 2]; Array.Copy(path._xy, _xy, _pointCount * 2); }
                if (_conicCount > 0) { _conics = new float[_conicCount]; Array.Copy(path._conics, _conics, _conicCount); }
                _moveCount = path._moveCount;
                _hasCurves = path._hasCurves;
                _closed = path._closed;
                _managedOnly = true;
                _nativeDirty = true;
            }
            else
            {
                void* src = path.SyncNativeHandle();
                Handle = (nint)FerroSkiaNative.Api->PathClone(src);
                _managedOnly = false;
                _nativeDirty = false;
            }
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal bool TryGetSimplePolyline(out ReadOnlySpan<float> xyPairs, out int pointCount, out bool closed)
        {
            if (_managedOnly && !_hasCurves && _moveCount == 1 && _pointCount >= 2 && _fillType == SKPathFillType.Winding)
            {
                xyPairs = _xy.AsSpan(0, _pointCount * 2);
                pointCount = _pointCount;
                closed = _closed;
                return true;
            }
            xyPairs = default;
            pointCount = 0;
            closed = false;
            return false;
        }

        private void EnsureVerbCap(int add)
        {
            int need = _verbCount + add;
            if (need <= _verbs.Length) return;
            int newCap = Math.Max(16, Math.Max(_verbs.Length * 2, need));
            Array.Resize(ref _verbs, newCap);
        }

        private void EnsurePointCap(int addPoints)
        {
            int need = (_pointCount + addPoints) * 2;
            if (need <= _xy.Length) return;
            int newCap = Math.Max(32, Math.Max(_xy.Length * 2, need));
            Array.Resize(ref _xy, newCap);
        }

        private void EnsureConicCap(int add)
        {
            int need = _conicCount + add;
            if (need <= _conics.Length) return;
            int newCap = Math.Max(8, Math.Max(_conics.Length * 2, need));
            Array.Resize(ref _conics, newCap);
        }

        internal void* SyncNativeHandle()
        {
            if (Handle == IntPtr.Zero)
            {
                Handle = (nint)FerroSkiaNative.Api->PathNew();
                _nativeDirty = true;
            }
            if (_nativeDirty && _managedOnly)
            {
                fixed (byte* v = _verbs)
                fixed (float* xy = _xy)
                fixed (float* cw = _conics)
                {
                    FerroSkiaNative.Api->PathSetVerbsPoints(
                        (void*)Handle, (int)_fillType,
                        v, _verbCount, xy, _pointCount, cw, _conicCount);
                }
                _nativeDirty = false;
            }
            return (void*)Handle;
        }

        private void PromoteToNative()
        {
            SyncNativeHandle();
            _managedOnly = false;
            _verbCount = 0;
            _pointCount = 0;
            _conicCount = 0;
        }

        public SKPathFillType FillType
        {
            get => _fillType;
            set
            {
                _fillType = value;
                if (_managedOnly) _nativeDirty = true;
                else if (Handle != IntPtr.Zero) FerroSkiaNative.Api->PathSetFillType((void*)Handle, (int)value);
            }
        }

        public int PointCount => _managedOnly ? _pointCount : FerroSkiaNative.Api->PathPointCount(SyncNativeHandle());
        public int VerbCount => _managedOnly ? _verbCount : FerroSkiaNative.Api->PathVerbCount(SyncNativeHandle());
        public bool IsEmpty => VerbCount == 0;

        public SKPoint LastPoint => _managedOnly && _pointCount > 0
            ? new SKPoint(_xy[(_pointCount - 1) * 2], _xy[(_pointCount - 1) * 2 + 1])
            : SKPoint.Empty;

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void MoveTo(float x, float y)
        {
            if (!_managedOnly)
            {
                // Append via native path fallback
                var tmp = new SKPath(); tmp.MoveTo(x, y); AddPath(tmp); tmp.Dispose(); return;
            }
            EnsureVerbCap(1); EnsurePointCap(1);
            _verbs[_verbCount++] = 0;
            int i = _pointCount++ * 2;
            _xy[i] = x; _xy[i + 1] = y;
            _moveCount++;
            _nativeDirty = true;
        }
        public void MoveTo(SKPoint point) => MoveTo(point.X, point.Y);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void LineTo(float x, float y)
        {
            if (!_managedOnly)
            {
                var tmp = new SKPath(); tmp.MoveTo(LastPoint); tmp.LineTo(x, y); AddPath(tmp, SKPathAddMode.Extend); tmp.Dispose(); return;
            }
            if (_verbCount == 0) MoveTo(0f, 0f);
            EnsureVerbCap(1); EnsurePointCap(1);
            _verbs[_verbCount++] = 1;
            int i = _pointCount++ * 2;
            _xy[i] = x; _xy[i + 1] = y;
            _nativeDirty = true;
        }
        public void LineTo(SKPoint point) => LineTo(point.X, point.Y);

        public void QuadTo(float x0, float y0, float x1, float y1)
        {
            if (!_managedOnly) { PromoteToNative(); }
            if (_verbCount == 0) MoveTo(0f, 0f);
            EnsureVerbCap(1); EnsurePointCap(2);
            _verbs[_verbCount++] = 2;
            int i = _pointCount * 2; _pointCount += 2;
            _xy[i] = x0; _xy[i + 1] = y0; _xy[i + 2] = x1; _xy[i + 3] = y1;
            _hasCurves = true; _nativeDirty = true;
        }
        public void QuadTo(SKPoint point0, SKPoint point1) => QuadTo(point0.X, point0.Y, point1.X, point1.Y);

        public void ConicTo(float x0, float y0, float x1, float y1, float w)
        {
            if (_verbCount == 0) MoveTo(0f, 0f);
            EnsureVerbCap(1); EnsurePointCap(2); EnsureConicCap(1);
            _verbs[_verbCount++] = 3;
            int i = _pointCount * 2; _pointCount += 2;
            _xy[i] = x0; _xy[i + 1] = y0; _xy[i + 2] = x1; _xy[i + 3] = y1;
            _conics[_conicCount++] = w;
            _hasCurves = true; _nativeDirty = true;
        }
        public void ConicTo(SKPoint point0, SKPoint point1, float w) => ConicTo(point0.X, point0.Y, point1.X, point1.Y, w);

        public void CubicTo(float x0, float y0, float x1, float y1, float x2, float y2)
        {
            if (_verbCount == 0) MoveTo(0f, 0f);
            EnsureVerbCap(1); EnsurePointCap(3);
            _verbs[_verbCount++] = 4;
            int i = _pointCount * 2; _pointCount += 3;
            _xy[i] = x0; _xy[i + 1] = y0; _xy[i + 2] = x1; _xy[i + 3] = y1; _xy[i + 4] = x2; _xy[i + 5] = y2;
            _hasCurves = true; _nativeDirty = true;
        }
        public void CubicTo(SKPoint point0, SKPoint point1, SKPoint point2) => CubicTo(point0.X, point0.Y, point1.X, point1.Y, point2.X, point2.Y);

        public void Close()
        {
            if (_managedOnly)
            {
                EnsureVerbCap(1);
                _verbs[_verbCount++] = 5;
                _closed = true;
                _nativeDirty = true;
            }
        }

        public void RMoveTo(float dx, float dy) { var lp = LastPoint; MoveTo(lp.X + dx, lp.Y + dy); }
        public void RMoveTo(SKPoint point) => RMoveTo(point.X, point.Y);
        public void RLineTo(float dx, float dy) { var lp = LastPoint; LineTo(lp.X + dx, lp.Y + dy); }
        public void RLineTo(SKPoint point) => RLineTo(point.X, point.Y);
        public void RQuadTo(float dx0, float dy0, float dx1, float dy1) { var lp = LastPoint; QuadTo(lp.X + dx0, lp.Y + dy0, lp.X + dx1, lp.Y + dy1); }
        public void RQuadTo(SKPoint p0, SKPoint p1) => RQuadTo(p0.X, p0.Y, p1.X, p1.Y);
        public void RCubicTo(float dx0, float dy0, float dx1, float dy1, float dx2, float dy2) { var lp = LastPoint; CubicTo(lp.X + dx0, lp.Y + dy0, lp.X + dx1, lp.Y + dy1, lp.X + dx2, lp.Y + dy2); }
        public void RCubicTo(SKPoint p0, SKPoint p1, SKPoint p2) => RCubicTo(p0.X, p0.Y, p1.X, p1.Y, p2.X, p2.Y);

        public void AddPoly(ReadOnlySpan<SKPoint> points, bool close = true)
        {
            if (points.IsEmpty) return;
            MoveTo(points[0].X, points[0].Y);
            for (int i = 1; i < points.Length; i++) LineTo(points[i].X, points[i].Y);
            if (close) Close();
        }
        public void AddPoly(SKPoint[] points, bool close = true) => AddPoly((ReadOnlySpan<SKPoint>)points, close);

        public void AddRect(SKRect rect, SKPathDirection direction = SKPathDirection.Clockwise)
        {
            PromoteToNative();
            var r = new FerroSkiaRectNative { Left = rect.Left, Top = rect.Top, Right = rect.Right, Bottom = rect.Bottom };
            FerroSkiaNative.Api->PathAddRect((void*)Handle, &r, (int)direction);
        }
        public void AddRect(SKRect rect, SKPathDirection direction, uint startIndex) => AddRect(rect, direction);

        public void AddRoundRect(SKRect rect, float rx, float ry, SKPathDirection dir = SKPathDirection.Clockwise)
        {
            PromoteToNative();
            var r = new FerroSkiaRectNative { Left = rect.Left, Top = rect.Top, Right = rect.Right, Bottom = rect.Bottom };
            FerroSkiaNative.Api->PathAddRoundRect((void*)Handle, &r, rx, ry, (int)dir);
        }
        public void AddRoundRect(SKRoundRect rect, SKPathDirection direction = SKPathDirection.Clockwise)
            => AddRoundRect(rect.Rect, rect.GetRadii(SKRoundRectCorner.UpperLeft).X, rect.GetRadii(SKRoundRectCorner.UpperLeft).Y, direction);
        public void AddRoundRect(SKRoundRect rect, SKPathDirection direction, uint startIndex) => AddRoundRect(rect, direction);

        public void AddOval(SKRect rect, SKPathDirection direction = SKPathDirection.Clockwise)
        {
            PromoteToNative();
            var r = new FerroSkiaRectNative { Left = rect.Left, Top = rect.Top, Right = rect.Right, Bottom = rect.Bottom };
            FerroSkiaNative.Api->PathAddOval((void*)Handle, &r, (int)direction);
        }

        public void AddCircle(float x, float y, float radius, SKPathDirection dir = SKPathDirection.Clockwise)
        {
            PromoteToNative();
            FerroSkiaNative.Api->PathAddCircle((void*)Handle, x, y, radius, (int)dir);
        }

        public void AddArc(SKRect oval, float startAngle, float sweepAngle)
        {
            PromoteToNative();
            var r = new FerroSkiaRectNative { Left = oval.Left, Top = oval.Top, Right = oval.Right, Bottom = oval.Bottom };
            FerroSkiaNative.Api->PathAddArc((void*)Handle, &r, startAngle, sweepAngle);
        }

        public void AddPath(SKPath other, float dx, float dy, SKPathAddMode mode = SKPathAddMode.Append)
        {
            if (other is null) return;
            PromoteToNative();
            FerroSkiaNative.Api->PathAddPath((void*)Handle, other.SyncNativeHandle(), dx, dy, (int)mode);
        }
        public void AddPath(SKPath other, SKPathAddMode mode = SKPathAddMode.Append) => AddPath(other, 0f, 0f, mode);
        public void AddPath(SKPath other, in SKMatrix matrix, SKPathAddMode mode = SKPathAddMode.Append)
        {
            if (other is null) return;
            using var copy = new SKPath(other);
            copy.Transform(in matrix);
            AddPath(copy, 0f, 0f, mode);
        }

        public void Transform(in SKMatrix matrix)
        {
            PromoteToNative();
            Span<float> m = stackalloc float[9];
            matrix.CopyTo(m);
            fixed (float* mp = m) FerroSkiaNative.Api->PathTransform((void*)Handle, mp);
        }
        public void Transform(SKMatrix matrix) => Transform(in matrix);
        public void Transform(in SKMatrix matrix, SKPath destination)
        {
            using var copy = new SKPath(this);
            copy.Transform(in matrix);
            destination.Reset();
            destination.AddPath(copy);
        }
        public void Transform(SKMatrix matrix, SKPath destination) => Transform(in matrix, destination);

        public void Offset(float dx, float dy)
        {
            if (_managedOnly)
            {
                for (int i = 0; i < _pointCount * 2; i += 2) { _xy[i] += dx; _xy[i + 1] += dy; }
                _nativeDirty = true;
                return;
            }
            FerroSkiaNative.Api->PathOffset(SyncNativeHandle(), dx, dy);
        }
        public void Offset(SKPoint offset) => Offset(offset.X, offset.Y);

        public bool Contains(float x, float y) => FerroSkiaNative.Api->PathContains(SyncNativeHandle(), x, y) != 0;

        public SKRect Bounds
        {
            get
            {
                FerroSkiaRectNative r;
                FerroSkiaNative.Api->PathGetBounds(SyncNativeHandle(), &r);
                return new SKRect(r.Left, r.Top, r.Right, r.Bottom);
            }
        }
        public bool GetBounds(out SKRect rect) { rect = Bounds; return !rect.IsEmpty; }

        public SKRect ComputeTightBounds()
        {
            FerroSkiaRectNative r;
            FerroSkiaNative.Api->PathComputeTightBounds(SyncNativeHandle(), &r);
            return new SKRect(r.Left, r.Top, r.Right, r.Bottom);
        }
        public SKRect TightBounds => ComputeTightBounds();
        public bool GetTightBounds(out SKRect result) { result = ComputeTightBounds(); return !result.IsEmpty; }

        public void Reset()
        {
            _verbCount = 0; _pointCount = 0; _conicCount = 0; _moveCount = 0; _hasCurves = false; _closed = false;
            _managedOnly = true; _nativeDirty = true;
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->PathReset((void*)Handle);
        }

        public void Rewind()
        {
            _verbCount = 0; _pointCount = 0; _conicCount = 0; _moveCount = 0; _hasCurves = false; _closed = false;
            _managedOnly = true; _nativeDirty = true;
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->PathRewind((void*)Handle);
        }

        public string ToSvgPathData()
        {
            void* p = SyncNativeHandle();
            int len = FerroSkiaNative.Api->PathToSvg(p, null, 0);
            if (len <= 0) return string.Empty;
            byte[] buf = new byte[len];
            fixed (byte* bp = buf) FerroSkiaNative.Api->PathToSvg(p, bp, len);
            return Encoding.UTF8.GetString(buf);
        }

        public static SKPath? ParseSvgPathData(string svgPath)
        {
            if (string.IsNullOrEmpty(svgPath)) return new SKPath();
            byte[] utf8 = Encoding.UTF8.GetBytes(svgPath);
            fixed (byte* bp = utf8)
            {
                void* p = FerroSkiaNative.Api->PathFromSvg(bp, utf8.Length);
                return p != null ? new SKPath((nint)p, true) : null;
            }
        }

        public bool Op(SKPath other, SKPathOp op, SKPath result)
        {
            if (other is null || result is null) return false;
            result.PromoteToNative();
            return FerroSkiaNative.Api->PathOp(SyncNativeHandle(), other.SyncNativeHandle(), (int)op, (void*)result.Handle) != 0;
        }

        public SKPath? Op(SKPath other, SKPathOp op)
        {
            var res = new SKPath();
            if (Op(other, op, res)) return res;
            res.Dispose();
            return null;
        }

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero)
                FerroSkiaNative.Api->PathDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKShader
    {
        internal SKShader(nint handle, bool owns) : base(handle, owns) { }

        public static SKShader CreateColor(SKColor color) => new((nint)FerroSkiaNative.Api->ShaderNewColor(color._color), true);
        public static SKShader CreateColor(SKColorF color, SKColorSpace? colorspace) => CreateColor((SKColor)color);

        public static SKShader? CreateLinearGradient(SKPoint start, SKPoint end, SKColor[] colors, SKShaderTileMode mode)
            => CreateLinearGradient(start, end, colors, null, mode);
        public static SKShader? CreateLinearGradient(SKPoint start, SKPoint end, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode)
        {
            if (colors is null || colors.Length == 0) return null;
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            {
                void* h = FerroSkiaNative.Api->ShaderNewLinearGradient(start.X, start.Y, end.X, end.Y, (uint*)cp, pp, colors.Length, (int)mode, null);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }
        public static SKShader? CreateLinearGradient(SKPoint start, SKPoint end, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode, SKMatrix localMatrix)
        {
            if (colors is null || colors.Length == 0) return null;
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->ShaderNewLinearGradient(start.X, start.Y, end.X, end.Y, (uint*)cp, pp, colors.Length, (int)mode, mp);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }

        public static SKShader? CreateRadialGradient(SKPoint center, float radius, SKColor[] colors, SKShaderTileMode mode)
            => CreateRadialGradient(center, radius, colors, null, mode);
        public static SKShader? CreateRadialGradient(SKPoint center, float radius, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode)
        {
            if (colors is null || colors.Length == 0) return null;
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            {
                void* h = FerroSkiaNative.Api->ShaderNewRadialGradient(center.X, center.Y, radius, (uint*)cp, pp, colors.Length, (int)mode, null);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }
        public static SKShader? CreateRadialGradient(SKPoint center, float radius, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode, SKMatrix localMatrix)
        {
            if (colors is null || colors.Length == 0) return null;
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->ShaderNewRadialGradient(center.X, center.Y, radius, (uint*)cp, pp, colors.Length, (int)mode, mp);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }

        public static SKShader? CreateSweepGradient(SKPoint center, SKColor[] colors)
            => CreateSweepGradient(center, colors, null, SKShaderTileMode.Clamp, 0f, 360f);
        public static SKShader? CreateSweepGradient(SKPoint center, SKColor[] colors, float[]? colorPos)
            => CreateSweepGradient(center, colors, colorPos, SKShaderTileMode.Clamp, 0f, 360f);
        public static SKShader? CreateSweepGradient(SKPoint center, SKColor[] colors, float[]? colorPos, SKShaderTileMode tileMode, float startAngle, float endAngle)
        {
            if (colors is null || colors.Length == 0) return null;
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            {
                void* h = FerroSkiaNative.Api->ShaderNewSweepGradient(center.X, center.Y, startAngle, endAngle, (uint*)cp, pp, colors.Length, (int)tileMode, null);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }

        public static SKShader? CreateTwoPointConicalGradient(SKPoint start, float startRadius, SKPoint end, float endRadius, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode)
        {
            if (colors is null || colors.Length == 0) return null;
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            {
                void* h = FerroSkiaNative.Api->ShaderNewTwoPointConicalGradient(start.X, start.Y, startRadius, end.X, end.Y, endRadius, (uint*)cp, pp, colors.Length, (int)mode, null);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }

        public static SKShader? CreateCompose(SKShader shaderA, SKShader shaderB, SKBlendMode mode)
        {
            if (shaderA is null || shaderB is null) return null;
            void* h = FerroSkiaNative.Api->ShaderNewCompose((void*)shaderA.Handle, (void*)shaderB.Handle, (int)mode);
            return h != null ? new SKShader((nint)h, true) : null;
        }
        public static SKShader? CreateCompose(SKShader shaderA, SKShader shaderB) => CreateCompose(shaderA, shaderB, SKBlendMode.SrcOver);
        public static SKShader? CreateBlend(SKBlendMode mode, SKShader shaderA, SKShader shaderB) => CreateCompose(shaderA, shaderB, mode);

        public SKShader WithLocalMatrix(SKMatrix localMatrix)
        {
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (float* mp = m)
                return new SKShader((nint)FerroSkiaNative.Api->ShaderWithLocalMatrix((void*)Handle, mp), true);
        }

        public static SKShader? CreateImage(SKImage src, SKShaderTileMode tmx = SKShaderTileMode.Clamp, SKShaderTileMode tmy = SKShaderTileMode.Clamp)
            => src?.ToShader(tmx, tmy);
        public static SKShader? CreateBitmap(SKBitmap src, SKShaderTileMode tmx = SKShaderTileMode.Clamp, SKShaderTileMode tmy = SKShaderTileMode.Clamp)
            => src?.ToShader(tmx, tmy);

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->ShaderDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKColorFilter
    {
        internal SKColorFilter(nint handle, bool owns) : base(handle, owns) { }

        public static SKColorFilter? CreateBlendMode(SKColor c, SKBlendMode mode)
        {
            void* h = FerroSkiaNative.Api->ColorFilterNewBlendMode(c._color, (int)mode);
            return h != null ? new SKColorFilter((nint)h, true) : null;
        }

        public static SKColorFilter? CreateColorMatrix(ReadOnlySpan<float> matrix)
        {
            if (matrix.Length < 20) return null;
            fixed (float* mp = matrix)
            {
                void* h = FerroSkiaNative.Api->ColorFilterNewColorMatrix(mp);
                return h != null ? new SKColorFilter((nint)h, true) : null;
            }
        }
        public static SKColorFilter? CreateColorMatrix(float[] matrix) => CreateColorMatrix((ReadOnlySpan<float>)matrix);

        public static SKColorFilter? CreateLighting(SKColor mul, SKColor add)
        {
            void* h = FerroSkiaNative.Api->ColorFilterNewLighting(mul._color, add._color);
            return h != null ? new SKColorFilter((nint)h, true) : null;
        }

        public static SKColorFilter? CreateCompose(SKColorFilter outer, SKColorFilter inner)
        {
            if (outer is null || inner is null) return null;
            void* h = FerroSkiaNative.Api->ColorFilterNewCompose((void*)outer.Handle, (void*)inner.Handle);
            return h != null ? new SKColorFilter((nint)h, true) : null;
        }

        public static SKColorFilter CreateLumaColor() => new((nint)FerroSkiaNative.Api->ColorFilterNewLuma(), true);

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->ColorFilterDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKImageFilter
    {
        internal SKImageFilter(nint handle, bool owns) : base(handle, owns) { }

        public static SKImageFilter? CreateBlur(float sigmaX, float sigmaY, SKShaderTileMode tileMode = SKShaderTileMode.Decal, SKImageFilter? input = null)
        {
            void* h = FerroSkiaNative.Api->ImageFilterNewBlur(sigmaX, sigmaY, (int)tileMode, input != null ? (void*)input.Handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateBlur(float sigmaX, float sigmaY) => CreateBlur(sigmaX, sigmaY, SKShaderTileMode.Decal, null);
        public static SKImageFilter? CreateBlur(float sigmaX, float sigmaY, SKImageFilter? input) => CreateBlur(sigmaX, sigmaY, SKShaderTileMode.Decal, input);

        public static SKImageFilter? CreateDropShadow(float dx, float dy, float sigmaX, float sigmaY, SKColor color, SKImageFilter? input = null)
        {
            void* h = FerroSkiaNative.Api->ImageFilterNewDropShadow(dx, dy, sigmaX, sigmaY, color._color, 0, input != null ? (void*)input.Handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateDropShadowOnly(float dx, float dy, float sigmaX, float sigmaY, SKColor color, SKImageFilter? input = null)
        {
            void* h = FerroSkiaNative.Api->ImageFilterNewDropShadow(dx, dy, sigmaX, sigmaY, color._color, 1, input != null ? (void*)input.Handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateOffset(float dx, float dy, SKImageFilter? input = null)
        {
            void* h = FerroSkiaNative.Api->ImageFilterNewOffset(dx, dy, input != null ? (void*)input.Handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateColorFilter(SKColorFilter cf, SKImageFilter? input = null)
        {
            if (cf is null) return null;
            void* h = FerroSkiaNative.Api->ImageFilterNewColorFilter((void*)cf.Handle, input != null ? (void*)input.Handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateCompose(SKImageFilter outer, SKImageFilter inner)
        {
            if (outer is null || inner is null) return null;
            void* h = FerroSkiaNative.Api->ImageFilterNewCompose((void*)outer.Handle, (void*)inner.Handle);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->ImageFilterDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKMaskFilter
    {
        internal SKMaskFilter(nint handle, bool owns) : base(handle, owns) { }

        public static float ConvertRadiusToSigma(float radius) => radius > 0f ? 0.57735f * radius + 0.5f : 0f;
        public static float ConvertSigmaToRadius(float sigma) => sigma > 0.5f ? (sigma - 0.5f) / 0.57735f : 0f;

        public static SKMaskFilter? CreateBlur(SKBlurStyle blurStyle, float sigma, bool respectCTM)
        {
            void* h = FerroSkiaNative.Api->MaskFilterNewBlur((int)blurStyle, sigma, respectCTM ? (byte)1 : (byte)0);
            return h != null ? new SKMaskFilter((nint)h, true) : null;
        }
        public static SKMaskFilter? CreateBlur(SKBlurStyle blurStyle, float sigma) => CreateBlur(blurStyle, sigma, true);

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->MaskFilterDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKPathEffect
    {
        internal SKPathEffect(nint handle, bool owns) : base(handle, owns) { }

        public static SKPathEffect? CreateDash(float[] intervals, float phase)
        {
            if (intervals is null || intervals.Length == 0) return null;
            fixed (float* ip = intervals)
            {
                void* h = FerroSkiaNative.Api->PathEffectNewDash(ip, intervals.Length, phase);
                return h != null ? new SKPathEffect((nint)h, true) : null;
            }
        }

        public static SKPathEffect? CreateCorner(float radius)
        {
            void* h = FerroSkiaNative.Api->PathEffectNewCorner(radius);
            return h != null ? new SKPathEffect((nint)h, true) : null;
        }

        public static SKPathEffect? CreateDiscrete(float segLength, float deviation, uint seedAssist = 0u)
        {
            void* h = FerroSkiaNative.Api->PathEffectNewDiscrete(segLength, deviation, seedAssist);
            return h != null ? new SKPathEffect((nint)h, true) : null;
        }

        public static SKPathEffect? CreateCompose(SKPathEffect outer, SKPathEffect inner)
        {
            if (outer is null || inner is null) return null;
            void* h = FerroSkiaNative.Api->PathEffectNewCompose((void*)outer.Handle, (void*)inner.Handle);
            return h != null ? new SKPathEffect((nint)h, true) : null;
        }

        public static SKPathEffect? CreateSum(SKPathEffect first, SKPathEffect second)
        {
            if (first is null || second is null) return null;
            void* h = FerroSkiaNative.Api->PathEffectNewSum((void*)first.Handle, (void*)second.Handle);
            return h != null ? new SKPathEffect((nint)h, true) : null;
        }

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->PathEffectDestroy((void*)Handle);
        }
    }
}
