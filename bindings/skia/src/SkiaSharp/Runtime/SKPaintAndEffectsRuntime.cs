#nullable enable
using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using FerroUI.SkiaSharp.Interop;

namespace SkiaSharp
{
    /// <summary>
    /// High-performance SKPaint maintaining a pre-packed 16-byte inline POD shadow in managed memory.
    /// Mutating Color, Style, StrokeWidth, IsAntialias, BlendMode, etc. performs ZERO P/Invoke
    /// and ZERO native allocations; when drawn on SKCanvas without Shader/Filters/PathEffect,
    /// the pre-packed 16-byte POD is copied straight into FerroSkiaRing (or elided completely via
    /// FlagReuseLastPaint when unchanged!).
    /// </summary>
    public unsafe partial class SKPaint
    {
        private const uint DefaultFlags = ((uint)SKBlendMode.SrcOver & 0x3Fu) << 6;

        private FerroSkiaInlinePaintNative _cachedPod = new()
        {
            Color = 0xFF000000u,
            Flags = DefaultFlags,
            StrokeWidth = 0f,
            StrokeMiter = 4f,
        };
        private byte _effectMask; // bit0=shader, bit1=colorFilter, bit2=imageFilter, bit3=maskFilter, bit4=pathEffect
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
        private SKFont? _cachedFont;
        private bool _fontDirty = true;

        // Attached native effects (eagerly retained by native sk_sp when assigned)
        private SKShader? _shader;
        private SKColorFilter? _colorFilter;
        private SKImageFilter? _imageFilter;
        private SKMaskFilter? _maskFilter;
        private SKPathEffect? _pathEffect;

        private bool _podDirty = true;

        public SKPaint() : base(IntPtr.Zero, owns: false) { }

        public SKPaint(SKFont font) : base(IntPtr.Zero, owns: false)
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
                _fontDirty = true;
            }
        }

        internal bool HasNativeEffects
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => _effectMask != 0;
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal FerroSkiaInlinePaintNative PackInlinePod() => _cachedPod;

        /// <summary>
        /// Returns null when the paint can use the zero-overhead inline POD fast path,
        /// or a synchronized native `skia_safe::Paint*` when effects/shaders are attached.
        /// </summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal void* ResolveNativePaintIfNeeded(out FerroSkiaInlinePaintNative pod)
        {
            pod = _cachedPod;
            if (_effectMask == 0) return null;
            return EnsureNativePaintSynced(in _cachedPod);
        }

        internal void* EnsureNativePaintSynced() => EnsureNativePaintSynced(in _cachedPod);

        internal void* EnsureNativePaintSynced(in FerroSkiaInlinePaintNative pod)
        {
            ThrowIfDisposed();
            if (Handle == IntPtr.Zero)
            {
                AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->PaintNew());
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

        private void EnsureNativeHandleForEffect()
        {
            ThrowIfDisposed();
            if (Handle == IntPtr.Zero)
            {
                AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->PaintNew());
                _podDirty = true;
            }
            else
            {
                FerroSkiaRing.FlushCurrentIfNativeRefs();
            }
        }

        private void SyncEffectsToNative()
        {
            if (Handle == IntPtr.Zero) return;
            var api = FerroSkiaNative.Api;
            void* p = (void*)Handle;
            if (_shader != null && _shader.Handle != IntPtr.Zero) api->PaintSetShader(p, (void*)_shader.Handle);
            if (_colorFilter != null && _colorFilter.Handle != IntPtr.Zero) api->PaintSetColorFilter(p, (void*)_colorFilter.Handle);
            if (_imageFilter != null && _imageFilter.Handle != IntPtr.Zero) api->PaintSetImageFilter(p, (void*)_imageFilter.Handle);
            if (_maskFilter != null && _maskFilter.Handle != IntPtr.Zero) api->PaintSetMaskFilter(p, (void*)_maskFilter.Handle);
            if (_pathEffect != null && _pathEffect.Handle != IntPtr.Zero) api->PaintSetPathEffect(p, (void*)_pathEffect.Handle);
        }

        public SKColor Color
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => new(_cachedPod.Color);
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set
            {
                if (_cachedPod.Color != value._color)
                {
                    _cachedPod.Color = value._color;
                    _podDirty = true;
                }
            }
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
            get => (SKPaintStyle)(_cachedPod.Flags & 0x3u);
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set
            {
                uint bits = (uint)value & 0x3u;
                uint cur = _cachedPod.Flags & 0x3u;
                if (cur != bits)
                {
                    _cachedPod.Flags = (_cachedPod.Flags & ~0x3u) | bits;
                    _podDirty = true;
                }
            }
        }

        public bool IsStroke
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => Style == SKPaintStyle.Stroke;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set => Style = value ? SKPaintStyle.Stroke : SKPaintStyle.Fill;
        }

        public float StrokeWidth
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => _cachedPod.StrokeWidth;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set
            {
                if (BitConverter.SingleToInt32Bits(_cachedPod.StrokeWidth) != BitConverter.SingleToInt32Bits(value))
                {
                    _cachedPod.StrokeWidth = value;
                    _podDirty = true;
                }
            }
        }

        public float StrokeMiter
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => _cachedPod.StrokeMiter;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set
            {
                if (BitConverter.SingleToInt32Bits(_cachedPod.StrokeMiter) != BitConverter.SingleToInt32Bits(value))
                {
                    _cachedPod.StrokeMiter = value;
                    _podDirty = true;
                }
            }
        }

        public SKStrokeCap StrokeCap
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => (SKStrokeCap)((_cachedPod.Flags >> 2) & 0x3u);
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set
            {
                uint bits = ((uint)value & 0x3u) << 2;
                if ((_cachedPod.Flags & (0x3u << 2)) != bits)
                {
                    _cachedPod.Flags = (_cachedPod.Flags & ~(0x3u << 2)) | bits;
                    _podDirty = true;
                }
            }
        }

        public SKStrokeJoin StrokeJoin
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => (SKStrokeJoin)((_cachedPod.Flags >> 4) & 0x3u);
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set
            {
                uint bits = ((uint)value & 0x3u) << 4;
                if ((_cachedPod.Flags & (0x3u << 4)) != bits)
                {
                    _cachedPod.Flags = (_cachedPod.Flags & ~(0x3u << 4)) | bits;
                    _podDirty = true;
                }
            }
        }

        public SKBlendMode BlendMode
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => (SKBlendMode)((_cachedPod.Flags >> 6) & 0x3Fu);
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set
            {
                uint bits = ((uint)value & 0x3Fu) << 6;
                if ((_cachedPod.Flags & (0x3Fu << 6)) != bits)
                {
                    _cachedPod.Flags = (_cachedPod.Flags & ~(0x3Fu << 6)) | bits;
                    _podDirty = true;
                }
            }
        }

        public bool IsAntialias
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => (_cachedPod.Flags & (1u << 12)) != 0;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set
            {
                uint bit = value ? (1u << 12) : 0u;
                if ((_cachedPod.Flags & (1u << 12)) != bit)
                {
                    _cachedPod.Flags = (_cachedPod.Flags & ~(1u << 12)) | bit;
                    _podDirty = true;
                    _fontDirty = true;
                }
            }
        }

        public bool IsDither
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => (_cachedPod.Flags & (1u << 13)) != 0;
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set
            {
                uint bit = value ? (1u << 13) : 0u;
                if ((_cachedPod.Flags & (1u << 13)) != bit)
                {
                    _cachedPod.Flags = (_cachedPod.Flags & ~(1u << 13)) | bit;
                    _podDirty = true;
                }
            }
        }

        public SKFilterQuality FilterQuality { get => _filterQuality; set => _filterQuality = value; }

        public SKShader? Shader
        {
            get => _shader;
            set
            {
                _shader = value;
                if (value != null)
                {
                    _effectMask |= 1 << 0;
                    // Eagerly materialize native SkPaint so Skia retains sk_sp<SkShader> even if caller disposes `value`!
                    EnsureNativeHandleForEffect();
                    FerroSkiaNative.Api->PaintSetShader((void*)Handle, (void*)value.Handle);
                }
                else
                {
                    _effectMask = (byte)(_effectMask & ~(1 << 0));
                    if (Handle != IntPtr.Zero)
                    {
                        FerroSkiaRing.FlushCurrentIfNativeRefs();
                        FerroSkiaNative.Api->PaintSetShader((void*)Handle, null);
                    }
                }
            }
        }

        public SKColorFilter? ColorFilter
        {
            get => _colorFilter;
            set
            {
                _colorFilter = value;
                if (value != null)
                {
                    _effectMask |= 1 << 1;
                    EnsureNativeHandleForEffect();
                    FerroSkiaNative.Api->PaintSetColorFilter((void*)Handle, (void*)value.Handle);
                }
                else
                {
                    _effectMask = (byte)(_effectMask & ~(1 << 1));
                    if (Handle != IntPtr.Zero)
                    {
                        FerroSkiaRing.FlushCurrentIfNativeRefs();
                        FerroSkiaNative.Api->PaintSetColorFilter((void*)Handle, null);
                    }
                }
            }
        }

        public SKImageFilter? ImageFilter
        {
            get => _imageFilter;
            set
            {
                _imageFilter = value;
                if (value != null)
                {
                    _effectMask |= 1 << 2;
                    EnsureNativeHandleForEffect();
                    FerroSkiaNative.Api->PaintSetImageFilter((void*)Handle, (void*)value.Handle);
                }
                else
                {
                    _effectMask = (byte)(_effectMask & ~(1 << 2));
                    if (Handle != IntPtr.Zero)
                    {
                        FerroSkiaRing.FlushCurrentIfNativeRefs();
                        FerroSkiaNative.Api->PaintSetImageFilter((void*)Handle, null);
                    }
                }
            }
        }

        public SKMaskFilter? MaskFilter
        {
            get => _maskFilter;
            set
            {
                _maskFilter = value;
                if (value != null)
                {
                    _effectMask |= 1 << 3;
                    EnsureNativeHandleForEffect();
                    FerroSkiaNative.Api->PaintSetMaskFilter((void*)Handle, (void*)value.Handle);
                }
                else
                {
                    _effectMask = (byte)(_effectMask & ~(1 << 3));
                    if (Handle != IntPtr.Zero)
                    {
                        FerroSkiaRing.FlushCurrentIfNativeRefs();
                        FerroSkiaNative.Api->PaintSetMaskFilter((void*)Handle, null);
                    }
                }
            }
        }

        public SKPathEffect? PathEffect
        {
            get => _pathEffect;
            set
            {
                _pathEffect = value;
                if (value != null)
                {
                    _effectMask |= 1 << 4;
                    EnsureNativeHandleForEffect();
                    FerroSkiaNative.Api->PaintSetPathEffect((void*)Handle, (void*)value.Handle);
                }
                else
                {
                    _effectMask = (byte)(_effectMask & ~(1 << 4));
                    if (Handle != IntPtr.Zero)
                    {
                        FerroSkiaRing.FlushCurrentIfNativeRefs();
                        FerroSkiaNative.Api->PaintSetPathEffect((void*)Handle, null);
                    }
                }
            }
        }

        public float TextSize { get => _textSize; set { if (_textSize != value) { _textSize = value; _fontDirty = true; } } }
        public float TextScaleX { get => _textScaleX; set { if (_textScaleX != value) { _textScaleX = value; _fontDirty = true; } } }
        public float TextSkewX { get => _textSkewX; set { if (_textSkewX != value) { _textSkewX = value; _fontDirty = true; } } }
        public SKTextAlign TextAlign { get => _textAlign; set => _textAlign = value; }
        public SKTextEncoding TextEncoding { get => _textEncoding; set => _textEncoding = value; }
        public SKTypeface? Typeface { get => _typeface; set { if (!ReferenceEquals(_typeface, value)) { _typeface = value; _fontDirty = true; } } }
        public bool SubpixelText { get => _subpixelText; set { if (_subpixelText != value) { _subpixelText = value; _fontDirty = true; } } }
        public bool FakeBoldText { get => _fakeBoldText; set { if (_fakeBoldText != value) { _fakeBoldText = value; _fontDirty = true; } } }
        public bool IsLinearText { get => _isLinearText; set { if (_isLinearText != value) { _isLinearText = value; _fontDirty = true; } } }
        public bool LcdRenderText { get => _lcdRenderText; set { if (_lcdRenderText != value) { _lcdRenderText = value; _fontDirty = true; } } }

        public SKFont ToFont()
        {
            var f = new SKFont(_typeface ?? SKTypeface.Default, _textSize, _textScaleX, _textSkewX);
            f.Subpixel = _subpixelText;
            f.Embolden = _fakeBoldText;
            f.LinearMetrics = _isLinearText;
            f.Edging = _lcdRenderText ? SKFontEdging.SubpixelAntialias
                : (IsAntialias ? SKFontEdging.Antialias : SKFontEdging.Alias);
            return f;
        }

        internal SKFont GetOrCreateCachedFont()
        {
            if (_cachedFont == null)
            {
                _cachedFont = ToFont();
                _fontDirty = false;
                return _cachedFont;
            }
            if (_fontDirty)
            {
                var desiredTypeface = _typeface ?? SKTypeface.Default;
                if (!ReferenceEquals(_cachedFont.Typeface, desiredTypeface))
                    _cachedFont.Typeface = desiredTypeface;
                _cachedFont.Size = _textSize;
                _cachedFont.ScaleX = _textScaleX;
                _cachedFont.SkewX = _textSkewX;
                _cachedFont.Subpixel = _subpixelText;
                _cachedFont.Embolden = _fakeBoldText;
                _cachedFont.LinearMetrics = _isLinearText;
                _cachedFont.Edging = _lcdRenderText ? SKFontEdging.SubpixelAntialias
                    : (IsAntialias ? SKFontEdging.Antialias : SKFontEdging.Alias);
                _fontDirty = false;
            }
            return _cachedFont;
        }

        public float FontSpacing => GetOrCreateCachedFont().Spacing;
        public SKFontMetrics FontMetrics => GetOrCreateCachedFont().Metrics;
        public float GetFontMetrics(out SKFontMetrics metrics) => GetOrCreateCachedFont().GetFontMetrics(out metrics);
        public float MeasureText(string text) => GetOrCreateCachedFont().MeasureText(text, this);
        public float MeasureText(ReadOnlySpan<char> text) => GetOrCreateCachedFont().MeasureText(text, this);
        public float MeasureText(string text, ref SKRect bounds) { float w = GetOrCreateCachedFont().MeasureText(text, out var b, this); bounds = b; return w; }
        public float MeasureText(ReadOnlySpan<char> text, ref SKRect bounds) { float w = GetOrCreateCachedFont().MeasureText(text, out var b, this); bounds = b; return w; }

        public void Reset()
        {
            if (Handle != IntPtr.Zero)
                FerroSkiaRing.FlushCurrentIfNativeRefs();
            _cachedPod = new FerroSkiaInlinePaintNative
            {
                Color = 0xFF000000u,
                Flags = DefaultFlags,
                StrokeWidth = 0f,
                StrokeMiter = 4f,
            };
            _effectMask = 0;
            _filterQuality = SKFilterQuality.None;
            _shader = null; _colorFilter = null; _imageFilter = null; _maskFilter = null; _pathEffect = null;
            _textSize = 12f; _textScaleX = 1f; _textSkewX = 0f; _textAlign = SKTextAlign.Left;
            _textEncoding = SKTextEncoding.Utf8; _typeface = null;
            _subpixelText = false; _fakeBoldText = false; _isLinearText = false; _lcdRenderText = false;
            _fontDirty = true;
            _podDirty = true;
            if (Handle != IntPtr.Zero)
                FerroSkiaNative.Api->PaintReset((void*)Handle);
        }

        public SKPaint Clone()
        {
            var p = new SKPaint
            {
                _cachedPod = _cachedPod,
                _effectMask = _effectMask,
                _filterQuality = _filterQuality,
                _textSize = _textSize, _textScaleX = _textScaleX, _textSkewX = _textSkewX,
                _textAlign = _textAlign, _textEncoding = _textEncoding, _typeface = _typeface,
                _subpixelText = _subpixelText, _fakeBoldText = _fakeBoldText, _isLinearText = _isLinearText,
                _lcdRenderText = _lcdRenderText, _shader = _shader, _colorFilter = _colorFilter,
                _imageFilter = _imageFilter, _maskFilter = _maskFilter, _pathEffect = _pathEffect,
                _fontDirty = true,
                _podDirty = true,
            };
            if (Handle != IntPtr.Zero)
            {
                // Sync POD into native paint before cloning so native sk_sp shaders/filters survive even if original wrappers were disposed.
                void* synced = EnsureNativePaintSynced(in _cachedPod);
                p.Handle = (nint)FerroSkiaNative.Api->PaintClone(synced);
                p._podDirty = false;
            }
            return p;
        }

        protected override void DisposeManaged()
        {
            _cachedFont?.Dispose();
            _cachedFont = null;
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
    /// - Single-contour MoveTo+LineTo(+Close) polylines stream straight into FerroSkiaRing
    ///   without creating a native skia_safe::Path!
    /// - Complex paths upload all verbs &amp; points in ONE single bulk C ABI call.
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
        private bool _verbAfterClose;

        public SKPath() : base(IntPtr.Zero, owns: false) { }

        internal SKPath(nint nativeHandle, bool owns) : base(nativeHandle, owns)
        {
            _managedOnly = false;
            _nativeDirty = false;
            if (nativeHandle != IntPtr.Zero)
                _fillType = (SKPathFillType)FerroSkiaNative.Api->PathGetFillType((void*)nativeHandle);
        }

        public SKPath(SKPath path) : base(IntPtr.Zero, owns: false)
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
                _verbAfterClose = path._verbAfterClose;
                _managedOnly = true;
                _nativeDirty = true;
            }
            else
            {
                void* src = path.SyncNativeHandle();
                AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->PathClone(src));
                _managedOnly = false;
                _nativeDirty = false;
            }
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal bool TryGetSimplePolyline(out ReadOnlySpan<float> xyPairs, out int pointCount, out bool closed)
        {
            if (_managedOnly && !_hasCurves && !_verbAfterClose && _moveCount == 1 && _pointCount >= 2 && _fillType == SKPathFillType.Winding)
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
            ThrowIfDisposed();
            if (Handle == IntPtr.Zero)
            {
                AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->PathNew());
                _nativeDirty = true;
            }
            if (_nativeDirty && _managedOnly)
            {
                // Flush ring first so any pending draw referencing this path sees its previous geometry.
                FerroSkiaRing.FlushCurrentIfNativeRefs();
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
            if (!_managedOnly)
                FerroSkiaRing.FlushCurrentIfNativeRefs();
            _managedOnly = false;
            _verbCount = 0;
            _pointCount = 0;
            _conicCount = 0;
            _moveCount = 0;
            _hasCurves = false;
            _closed = false;
            _verbAfterClose = false;
        }

        public SKPathFillType FillType
        {
            get => _fillType;
            set
            {
                if (_fillType == value) return;
                _fillType = value;
                if (_managedOnly) _nativeDirty = true;
                else if (Handle != IntPtr.Zero)
                {
                    FerroSkiaRing.FlushCurrentIfNativeRefs();
                    FerroSkiaNative.Api->PathSetFillType((void*)Handle, (int)value);
                }
            }
        }

        public int PointCount => _managedOnly ? _pointCount : FerroSkiaNative.Api->PathPointCount(SyncNativeHandle());
        public int VerbCount => _managedOnly ? _verbCount : FerroSkiaNative.Api->PathVerbCount(SyncNativeHandle());
        public bool IsEmpty => VerbCount == 0;

        public SKPoint LastPoint
        {
            get
            {
                if (_managedOnly)
                {
                    return _pointCount > 0
                        ? new SKPoint(_xy[(_pointCount - 1) * 2], _xy[(_pointCount - 1) * 2 + 1])
                        : SKPoint.Empty;
                }
                int count = PointCount;
                return count > 0 ? GetPoint(count - 1) : SKPoint.Empty;
            }
        }

        public SKPoint[] Points => GetPoints(PointCount);

        public SKPoint GetPoint(int index)
        {
            if (index < 0) return SKPoint.Empty;
            if (_managedOnly)
            {
                return index < _pointCount
                    ? new SKPoint(_xy[index * 2], _xy[index * 2 + 1])
                    : SKPoint.Empty;
            }
            int count = PointCount;
            if (index >= count) return SKPoint.Empty;
            var pts = GetPoints(count);
            return index < pts.Length ? pts[index] : SKPoint.Empty;
        }

        public SKPoint[] GetPoints(int max)
        {
            if (max <= 0) return Array.Empty<SKPoint>();
            if (_managedOnly)
            {
                int n = Math.Min(max, _pointCount);
                if (n <= 0) return Array.Empty<SKPoint>();
                var arr = new SKPoint[n];
                MemoryMarshal.Cast<float, SKPoint>(_xy.AsSpan(0, n * 2)).CopyTo(arr);
                return arr;
            }
            int total = PointCount;
            int count = Math.Min(max, total);
            if (count <= 0) return Array.Empty<SKPoint>();
            var res = new SKPoint[count];
            int got = GetPoints(res, count);
            if (got < count) Array.Resize(ref res, Math.Max(0, got));
            return res;
        }

        public int GetPoints(SKPoint[] points, int max)
        {
            if (points is null || max <= 0) return 0;
            int cap = Math.Min(max, points.Length);
            if (_managedOnly)
            {
                int n = Math.Min(cap, _pointCount);
                if (n > 0)
                    MemoryMarshal.Cast<float, SKPoint>(_xy.AsSpan(0, n * 2)).CopyTo(points);
                return n;
            }
            if (!FerroSkiaNative.HasV2) return 0;
            var floats = MemoryMarshal.Cast<SKPoint, float>(points.AsSpan(0, cap));
            fixed (float* fp = floats)
                return FerroSkiaNative.Api->PathGetPoints(SyncNativeHandle(), fp, cap);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void MoveTo(float x, float y)
        {
            if (!_managedOnly)
            {
                using var tmp = new SKPath(); tmp.MoveTo(x, y); AddPath(tmp); return;
            }
            if (_closed) _verbAfterClose = true;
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
                using var tmp = new SKPath(); tmp.MoveTo(LastPoint); tmp.LineTo(x, y); AddPath(tmp, SKPathAddMode.Extend); return;
            }
            if (_closed) _verbAfterClose = true;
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
            if (!_managedOnly)
            {
                using var tmp = new SKPath(); tmp.MoveTo(LastPoint); tmp.QuadTo(x0, y0, x1, y1); AddPath(tmp, SKPathAddMode.Extend); return;
            }
            if (_closed) _verbAfterClose = true;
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
            if (!_managedOnly)
            {
                using var tmp = new SKPath(); tmp.MoveTo(LastPoint); tmp.ConicTo(x0, y0, x1, y1, w); AddPath(tmp, SKPathAddMode.Extend); return;
            }
            if (_closed) _verbAfterClose = true;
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
            if (!_managedOnly)
            {
                using var tmp = new SKPath(); tmp.MoveTo(LastPoint); tmp.CubicTo(x0, y0, x1, y1, x2, y2); AddPath(tmp, SKPathAddMode.Extend); return;
            }
            if (_closed) _verbAfterClose = true;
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
            else
            {
                using var tmp = new SKPath(); tmp.MoveTo(LastPoint); tmp.Close(); AddPath(tmp, SKPathAddMode.Extend);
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

        public void ArcTo(SKRect oval, float startAngle, float sweepAngle, bool forceMoveTo)
        {
            PromoteToNative();
            if (FerroSkiaNative.HasV2)
            {
                var r = new FerroSkiaRectNative { Left = oval.Left, Top = oval.Top, Right = oval.Right, Bottom = oval.Bottom };
                FerroSkiaNative.Api->PathArcTo((void*)Handle, &r, startAngle, sweepAngle, forceMoveTo ? (byte)1 : (byte)0);
            }
            else
            {
                var r = new FerroSkiaRectNative { Left = oval.Left, Top = oval.Top, Right = oval.Right, Bottom = oval.Bottom };
                FerroSkiaNative.Api->PathAddArc((void*)Handle, &r, startAngle, sweepAngle);
            }
        }

        public void AddPoly(ReadOnlySpan<SKPoint> points, bool close = true)
        {
            if (points.IsEmpty) return;
            if (_managedOnly)
            {
                if (_closed) _verbAfterClose = true;
                int n = points.Length;
                EnsureVerbCap(n + (close ? 1 : 0));
                EnsurePointCap(n);
                _verbs[_verbCount++] = 0;
                for (int i = 1; i < n; i++) _verbs[_verbCount++] = 1;
                if (close)
                {
                    _verbs[_verbCount++] = 5;
                    _closed = true;
                }
                MemoryMarshal.Cast<SKPoint, float>(points).CopyTo(_xy.AsSpan(_pointCount * 2, n * 2));
                _pointCount += n;
                _moveCount++;
                _nativeDirty = true;
                return;
            }
            using var tmp = new SKPath();
            tmp.AddPoly(points, close);
            AddPath(tmp);
        }
        public void AddPoly(SKPoint[] points, bool close = true)
        {
            if (points != null) AddPoly((ReadOnlySpan<SKPoint>)points, close);
        }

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
        {
            if (rect is null) return;
            PromoteToNative();
            var r = new FerroSkiaRectNative { Left = rect._rect.Left, Top = rect._rect.Top, Right = rect._rect.Right, Bottom = rect._rect.Bottom };
            if (FerroSkiaNative.HasV2)
            {
                Span<float> rad = stackalloc float[8];
                for (int i = 0; i < 4; i++) { rad[i * 2] = rect._radii[i].X; rad[i * 2 + 1] = rect._radii[i].Y; }
                fixed (float* rp = rad)
                    FerroSkiaNative.Api->PathAddRrectRadii((void*)Handle, &r, rp, (int)direction);
            }
            else
            {
                FerroSkiaNative.Api->PathAddRoundRect((void*)Handle, &r, rect._radii[0].X, rect._radii[0].Y, (int)direction);
            }
        }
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
            void* src = other.SyncNativeHandle();
            PromoteToNative();
            FerroSkiaNative.Api->PathAddPath((void*)Handle, src, dx, dy, (int)mode);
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
            if (destination is null) return;
            var ft = _fillType;
            using var copy = new SKPath(this);
            copy.Transform(in matrix);
            destination.Reset();
            destination.FillType = ft;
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
            FerroSkiaRing.FlushCurrentIfNativeRefs();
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
            if (Handle != IntPtr.Zero) FerroSkiaRing.FlushCurrentIfNativeRefs();
            _verbCount = 0; _pointCount = 0; _conicCount = 0; _moveCount = 0;
            _hasCurves = false; _closed = false; _verbAfterClose = false;
            _fillType = SKPathFillType.Winding;
            _managedOnly = true; _nativeDirty = true;
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->PathReset((void*)Handle);
        }

        public void Rewind()
        {
            if (Handle != IntPtr.Zero) FerroSkiaRing.FlushCurrentIfNativeRefs();
            _verbCount = 0; _pointCount = 0; _conicCount = 0; _moveCount = 0;
            _hasCurves = false; _closed = false; _verbAfterClose = false;
            // Rewind preserves _fillType per Skia semantics!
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
            void* a = SyncNativeHandle();
            void* b = other.SyncNativeHandle();
            result.PromoteToNative();
            bool ok = FerroSkiaNative.Api->PathOp(a, b, (int)op, (void*)result.Handle) != 0;
            if (ok && result.Handle != IntPtr.Zero)
                result._fillType = (SKPathFillType)FerroSkiaNative.Api->PathGetFillType((void*)result.Handle);
            return ok;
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

        private static bool IsValidColorPos(SKColor[] colors, float[]? colorPos)
            => colorPos is null || colorPos.Length >= colors.Length;

        public static SKShader CreateColor(SKColor color) => new((nint)FerroSkiaNative.Api->ShaderNewColor(color._color), true);
        public static SKShader CreateColor(SKColorF color, SKColorSpace? colorspace) => CreateColor((SKColor)color);

        public static SKShader? CreateLinearGradient(SKPoint start, SKPoint end, SKColor[] colors, SKShaderTileMode mode)
            => CreateLinearGradient(start, end, colors, null, mode);
        public static SKShader? CreateLinearGradient(SKPoint start, SKPoint end, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode)
        {
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors, colorPos)) return null;
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            {
                void* h = FerroSkiaNative.Api->ShaderNewLinearGradient(start.X, start.Y, end.X, end.Y, (uint*)cp, pp, colors.Length, (int)mode, null);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }
        public static SKShader? CreateLinearGradient(SKPoint start, SKPoint end, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode, SKMatrix localMatrix)
        {
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors, colorPos)) return null;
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
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors, colorPos)) return null;
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            {
                void* h = FerroSkiaNative.Api->ShaderNewRadialGradient(center.X, center.Y, radius, (uint*)cp, pp, colors.Length, (int)mode, null);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }
        public static SKShader? CreateRadialGradient(SKPoint center, float radius, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode, SKMatrix localMatrix)
        {
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors, colorPos)) return null;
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
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors, colorPos)) return null;
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            {
                void* h = FerroSkiaNative.Api->ShaderNewSweepGradient(center.X, center.Y, startAngle, endAngle, (uint*)cp, pp, colors.Length, (int)tileMode, null);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }

        public static SKShader? CreateTwoPointConicalGradient(SKPoint start, float startRadius, SKPoint end, float endRadius, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode)
        {
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors, colorPos)) return null;
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            {
                void* h = FerroSkiaNative.Api->ShaderNewTwoPointConicalGradient(start.X, start.Y, startRadius, end.X, end.Y, endRadius, (uint*)cp, pp, colors.Length, (int)mode, null);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }

        public static SKShader? CreateCompose(SKShader shaderA, SKShader shaderB, SKBlendMode mode)
        {
            if (shaderA is null || shaderB is null || shaderA.Handle == IntPtr.Zero || shaderB.Handle == IntPtr.Zero) return null;
            void* h = FerroSkiaNative.Api->ShaderNewCompose((void*)shaderA.Handle, (void*)shaderB.Handle, (int)mode);
            return h != null ? new SKShader((nint)h, true) : null;
        }
        public static SKShader? CreateCompose(SKShader shaderA, SKShader shaderB) => CreateCompose(shaderA, shaderB, SKBlendMode.SrcOver);
        public static SKShader? CreateBlend(SKBlendMode mode, SKShader shaderA, SKShader shaderB) => CreateCompose(shaderA, shaderB, mode);

        public SKShader? WithLocalMatrix(SKMatrix localMatrix)
        {
            if (Handle == IntPtr.Zero) return null;
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->ShaderWithLocalMatrix((void*)Handle, mp);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }

        public static SKShader? CreateImage(SKImage src) => src?.ToShader();
        public static SKShader? CreateImage(SKImage src, SKShaderTileMode tmx, SKShaderTileMode tmy)
            => src?.ToShader(tmx, tmy);
        public static SKShader? CreateImage(SKImage src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKSamplingOptions sampling)
            => src?.ToShader(tmx, tmy, sampling);
        public static SKShader? CreateImage(SKImage src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterQuality quality)
            => src?.ToShader(tmx, tmy, SKSamplingOptions.FromFilterQuality(quality));
        public static SKShader? CreateImage(SKImage src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKMatrix localMatrix)
            => src?.ToShader(tmx, tmy, SKSamplingOptions.Default, localMatrix);
        public static SKShader? CreateImage(SKImage src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKSamplingOptions sampling, SKMatrix localMatrix)
            => src?.ToShader(tmx, tmy, sampling, localMatrix);
        public static SKShader? CreateImage(SKImage src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterQuality quality, SKMatrix localMatrix)
            => src?.ToShader(tmx, tmy, SKSamplingOptions.FromFilterQuality(quality), localMatrix);

        public static SKShader? CreateBitmap(SKBitmap src) => src?.ToShader();
        public static SKShader? CreateBitmap(SKBitmap src, SKShaderTileMode tmx, SKShaderTileMode tmy)
            => src?.ToShader(tmx, tmy);
        public static SKShader? CreateBitmap(SKBitmap src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKMatrix localMatrix)
            => src?.ToShader(tmx, tmy, SKSamplingOptions.Default, localMatrix);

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
        public static SKColorFilter? CreateColorMatrix(float[] matrix)
            => matrix is null ? null : CreateColorMatrix((ReadOnlySpan<float>)matrix);

        public static SKColorFilter? CreateLighting(SKColor mul, SKColor add)
        {
            void* h = FerroSkiaNative.Api->ColorFilterNewLighting(mul._color, add._color);
            return h != null ? new SKColorFilter((nint)h, true) : null;
        }

        public static SKColorFilter? CreateCompose(SKColorFilter outer, SKColorFilter inner)
        {
            if (outer is null || inner is null || outer.Handle == IntPtr.Zero || inner.Handle == IntPtr.Zero) return null;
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

        public static SKImageFilter? CreateBlur(float sigmaX, float sigmaY)
            => CreateBlur(sigmaX, sigmaY, SKShaderTileMode.Decal, null);
        public static SKImageFilter? CreateBlur(float sigmaX, float sigmaY, SKShaderTileMode tileMode)
            => CreateBlur(sigmaX, sigmaY, tileMode, null);
        public static SKImageFilter? CreateBlur(float sigmaX, float sigmaY, SKImageFilter? input)
            => CreateBlur(sigmaX, sigmaY, SKShaderTileMode.Decal, input);
        public static SKImageFilter? CreateBlur(float sigmaX, float sigmaY, SKShaderTileMode tileMode, SKImageFilter? input)
        {
            void* h = FerroSkiaNative.Api->ImageFilterNewBlur(sigmaX, sigmaY, (int)tileMode, input != null ? (void*)input.Handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateDropShadow(float dx, float dy, float sigmaX, float sigmaY, SKColor color)
            => CreateDropShadow(dx, dy, sigmaX, sigmaY, color, null);
        public static SKImageFilter? CreateDropShadow(float dx, float dy, float sigmaX, float sigmaY, SKColor color, SKImageFilter? input)
        {
            void* h = FerroSkiaNative.Api->ImageFilterNewDropShadow(dx, dy, sigmaX, sigmaY, color._color, 0, input != null ? (void*)input.Handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateDropShadowOnly(float dx, float dy, float sigmaX, float sigmaY, SKColor color)
            => CreateDropShadowOnly(dx, dy, sigmaX, sigmaY, color, null);
        public static SKImageFilter? CreateDropShadowOnly(float dx, float dy, float sigmaX, float sigmaY, SKColor color, SKImageFilter? input)
        {
            void* h = FerroSkiaNative.Api->ImageFilterNewDropShadow(dx, dy, sigmaX, sigmaY, color._color, 1, input != null ? (void*)input.Handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateOffset(float dx, float dy)
            => CreateOffset(dx, dy, null);
        public static SKImageFilter? CreateOffset(float dx, float dy, SKImageFilter? input)
        {
            void* h = FerroSkiaNative.Api->ImageFilterNewOffset(dx, dy, input != null ? (void*)input.Handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateColorFilter(SKColorFilter cf)
            => CreateColorFilter(cf, null);
        public static SKImageFilter? CreateColorFilter(SKColorFilter cf, SKImageFilter? input)
        {
            if (cf is null || cf.Handle == IntPtr.Zero) return null;
            void* h = FerroSkiaNative.Api->ImageFilterNewColorFilter((void*)cf.Handle, input != null ? (void*)input.Handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateCompose(SKImageFilter outer, SKImageFilter inner)
        {
            if (outer is null || inner is null || outer.Handle == IntPtr.Zero || inner.Handle == IntPtr.Zero) return null;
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
            if (outer is null || inner is null || outer.Handle == IntPtr.Zero || inner.Handle == IntPtr.Zero) return null;
            void* h = FerroSkiaNative.Api->PathEffectNewCompose((void*)outer.Handle, (void*)inner.Handle);
            return h != null ? new SKPathEffect((nint)h, true) : null;
        }

        public static SKPathEffect? CreateSum(SKPathEffect first, SKPathEffect second)
        {
            if (first is null || second is null || first.Handle == IntPtr.Zero || second.Handle == IntPtr.Zero) return null;
            void* h = FerroSkiaNative.Api->PathEffectNewSum((void*)first.Handle, (void*)second.Handle);
            return h != null ? new SKPathEffect((nint)h, true) : null;
        }

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->PathEffectDestroy((void*)Handle);
        }
    }
}
