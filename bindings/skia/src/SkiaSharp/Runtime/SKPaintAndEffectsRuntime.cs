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

        internal FerroSkiaInlinePaintNative _cachedPod = new()
        {
            Color = 0xFF000000u,
            Flags = DefaultFlags,
            StrokeWidth = 0f,
            StrokeMiter = 4f,
        };
        internal byte _effectMask; // bit0=shader, bit1=colorFilter, bit2=imageFilter, bit3=maskFilter, bit4=pathEffect, bit5=blender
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
        private SKBlender? _blender;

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

        internal ref readonly FerroSkiaInlinePaintNative InlinePodRef
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => ref _cachedPod;
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal FerroSkiaInlinePaintNative PackInlinePod() => _cachedPod;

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
            if (_handle == IntPtr.Zero)
            {
                AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->PaintNew());
                _podDirty = true;
                SyncEffectsToNative();
            }
            if (_podDirty)
            {
                FerroSkiaRing.FlushCurrentIfNativeRefs();
                var copy = pod;
                FerroSkiaNative.Api->PaintSyncPod((void*)_handle, &copy);
                _podDirty = false;
            }
            return (void*)_handle;
        }

        private void EnsureNativeHandleForEffect()
        {
            ThrowIfDisposed();
            if (_handle == IntPtr.Zero)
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
            if (_handle == IntPtr.Zero) return;
            var api = FerroSkiaNative.Api;
            void* p = (void*)_handle;
            if (_shader != null && _shader._handle != IntPtr.Zero) api->PaintSetShader(p, (void*)_shader._handle);
            if (_colorFilter != null && _colorFilter._handle != IntPtr.Zero) api->PaintSetColorFilter(p, (void*)_colorFilter._handle);
            if (_imageFilter != null && _imageFilter._handle != IntPtr.Zero) api->PaintSetImageFilter(p, (void*)_imageFilter._handle);
            if (_maskFilter != null && _maskFilter._handle != IntPtr.Zero) api->PaintSetMaskFilter(p, (void*)_maskFilter._handle);
            if (_pathEffect != null && _pathEffect._handle != IntPtr.Zero) api->PaintSetPathEffect(p, (void*)_pathEffect._handle);
            if (_blender != null && _blender._handle != IntPtr.Zero && FerroSkiaNative.HasV3) api->PaintSetBlender(p, (void*)_blender._handle);
        }

        public SKColor Color
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get => new(_cachedPod.Color);
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            set
            {
                _cachedPod.Color = value._color;
                _podDirty = true;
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
                if (_blender != null)
                    Blender = null;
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
                    EnsureNativeHandleForEffect();
                    FerroSkiaNative.Api->PaintSetShader((void*)_handle, (void*)value._handle);
                }
                else
                {
                    _effectMask = (byte)(_effectMask & ~(1 << 0));
                    if (_handle != IntPtr.Zero)
                    {
                        FerroSkiaRing.FlushCurrentIfNativeRefs();
                        FerroSkiaNative.Api->PaintSetShader((void*)_handle, null);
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
                    FerroSkiaNative.Api->PaintSetColorFilter((void*)_handle, (void*)value._handle);
                }
                else
                {
                    _effectMask = (byte)(_effectMask & ~(1 << 1));
                    if (_handle != IntPtr.Zero)
                    {
                        FerroSkiaRing.FlushCurrentIfNativeRefs();
                        FerroSkiaNative.Api->PaintSetColorFilter((void*)_handle, null);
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
                    FerroSkiaNative.Api->PaintSetImageFilter((void*)_handle, (void*)value._handle);
                }
                else
                {
                    _effectMask = (byte)(_effectMask & ~(1 << 2));
                    if (_handle != IntPtr.Zero)
                    {
                        FerroSkiaRing.FlushCurrentIfNativeRefs();
                        FerroSkiaNative.Api->PaintSetImageFilter((void*)_handle, null);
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
                    FerroSkiaNative.Api->PaintSetMaskFilter((void*)_handle, (void*)value._handle);
                }
                else
                {
                    _effectMask = (byte)(_effectMask & ~(1 << 3));
                    if (_handle != IntPtr.Zero)
                    {
                        FerroSkiaRing.FlushCurrentIfNativeRefs();
                        FerroSkiaNative.Api->PaintSetMaskFilter((void*)_handle, null);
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
                    FerroSkiaNative.Api->PaintSetPathEffect((void*)_handle, (void*)value._handle);
                }
                else
                {
                    _effectMask = (byte)(_effectMask & ~(1 << 4));
                    if (_handle != IntPtr.Zero)
                    {
                        FerroSkiaRing.FlushCurrentIfNativeRefs();
                        FerroSkiaNative.Api->PaintSetPathEffect((void*)_handle, null);
                    }
                }
            }
        }

        public SKBlender? Blender
        {
            get => _blender;
            set
            {
                _blender = value;
                if (value != null)
                {
                    _effectMask |= 1 << 5;
                    EnsureNativeHandleForEffect();
                    if (FerroSkiaNative.HasV3)
                        FerroSkiaNative.Api->PaintSetBlender((void*)_handle, (void*)value._handle);
                }
                else
                {
                    _effectMask = (byte)(_effectMask & ~(1 << 5));
                    if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                    {
                        FerroSkiaRing.FlushCurrentIfNativeRefs();
                        FerroSkiaNative.Api->PaintSetBlender((void*)_handle, null);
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

        public bool GetFillPath(SKPath src, SKPath dst, SKRect cullRect, float resScale)
        {
            if (src is null || dst is null || !FerroSkiaNative.HasV3) return false;
            void* p = EnsureNativePaintSynced();
            void* s = src.SyncNativeHandle();
            dst.PromoteToNative();
            var cr = new FerroSkiaRectNative { Left = cullRect.Left, Top = cullRect.Top, Right = cullRect.Right, Bottom = cullRect.Bottom };
            return FerroSkiaNative.Api->PaintGetFillPath(p, s, (void*)dst._handle, cullRect.IsEmpty ? null : &cr, resScale) != 0;
        }
        public bool GetFillPath(SKPath src, SKPath dst, float resScale)
            => GetFillPath(src, dst, SKRect.Empty, resScale);
        public bool GetFillPath(SKPath src, SKPath dst, SKRect cullRect)
            => GetFillPath(src, dst, cullRect, 1f);
        public SKPath? GetFillPath(SKPath src, float resScale)
        {
            var dst = new SKPath();
            if (GetFillPath(src, dst, SKRect.Empty, resScale)) return dst;
            dst.Dispose();
            return null;
        }
        public SKPath? GetFillPath(SKPath src, SKRect cullRect, float resScale)
        {
            var dst = new SKPath();
            if (GetFillPath(src, dst, cullRect, resScale)) return dst;
            dst.Dispose();
            return null;
        }

        // SkiaSharp v4 SKPathBuilder overloads
        public bool GetFillPath(SKPath src, SKPathBuilder dst, SKRect cullRect, float resScale)
        {
            if (src is null || dst is null) return false;
            using var tmp = new SKPath();
            if (!GetFillPath(src, tmp, cullRect, resScale)) return false;
            dst.Reset();
            dst.FillType = tmp.FillType;
            dst.AddPath(tmp);
            return true;
        }
        public bool GetFillPath(SKPath src, SKPathBuilder dst) => GetFillPath(src, dst, SKRect.Empty, 1f);
        public bool GetFillPath(SKPath src, SKPathBuilder dst, float resScale) => GetFillPath(src, dst, SKRect.Empty, resScale);
        public bool GetFillPath(SKPath src, SKPathBuilder dst, SKRect cullRect) => GetFillPath(src, dst, cullRect, 1f);
        public bool GetFillPath(SKPath src, SKPathBuilder dst, SKMatrix matrix)
            => GetFillPath(src, dst, SKRect.Empty, MathF.Max(MathF.Abs(matrix.ScaleX), MathF.Abs(matrix.ScaleY)) is > 0f and var s ? s : 1f);
        public bool GetFillPath(SKPath src, SKPathBuilder dst, SKRect cullRect, SKMatrix matrix)
            => GetFillPath(src, dst, cullRect, MathF.Max(MathF.Abs(matrix.ScaleX), MathF.Abs(matrix.ScaleY)) is > 0f and var s ? s : 1f);

        public bool GetFastBounds(SKRect bounds, out SKRect fastBounds)
        {
            if (!FerroSkiaNative.HasV3)
            {
                fastBounds = bounds;
                return true;
            }
            void* p = EnsureNativePaintSynced();
            var orig = new FerroSkiaRectNative { Left = bounds.Left, Top = bounds.Top, Right = bounds.Right, Bottom = bounds.Bottom };
            FerroSkiaRectNative outR;
            FerroSkiaNative.Api->PaintComputeFastBounds(p, &orig, &outR);
            fastBounds = new SKRect(outR.Left, outR.Top, outR.Right, outR.Bottom);
            return true;
        }

        public void Reset()
        {
            if (_handle != IntPtr.Zero)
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
            _shader = null; _colorFilter = null; _imageFilter = null; _maskFilter = null; _pathEffect = null; _blender = null;
            _textSize = 12f; _textScaleX = 1f; _textSkewX = 0f; _textAlign = SKTextAlign.Left;
            _textEncoding = SKTextEncoding.Utf8; _typeface = null;
            _subpixelText = false; _fakeBoldText = false; _isLinearText = false; _lcdRenderText = false;
            _fontDirty = true;
            _podDirty = true;
            if (_handle != IntPtr.Zero)
                FerroSkiaNative.Api->PaintReset((void*)_handle);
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
                _imageFilter = _imageFilter, _maskFilter = _maskFilter, _pathEffect = _pathEffect, _blender = _blender,
                _fontDirty = true,
                _podDirty = true,
            };
            if (_handle != IntPtr.Zero)
            {
                void* synced = EnsureNativePaintSynced(in _cachedPod);
                p.AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->PaintClone(synced));
                p._podDirty = false;
            }
            return p;
        }

        protected override void DisposeManaged()
        {
            _cachedFont?.Dispose();
            _cachedFont = null;
        }

        protected override void DisposeUnownedManaged() => DisposeManaged();

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero)
                FerroSkiaNative.Api->PaintDestroy((void*)_handle);
        }
    }

    /// <summary>
    /// High-performance SKPath with managed verb/point batching:
    /// - Recording MoveTo/LineTo/QuadTo/ConicTo/CubicTo/Close/AddPoly performs ZERO P/Invoke per vertex!
    /// - Single-contour polylines stream straight into `SKOP_DRAW_POLYLINE` (zero native SKPath!).
    /// - General managed-only curved/multi-contour paths stream straight into `SKOP_DRAW_RAW_PATH`
    ///   (single `sk::Path::raw` call on Rust side, zero owned native SKPath allocation!).
    /// - When native handle is requested, all verbs &amp; points upload in ONE single `sk::Path::raw` call.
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
        private bool _pooledVerbs;
        private bool _pooledXy;
        private bool _pooledConics;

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

        internal void LoadFromManagedArrays(
            SKPathFillType fillType,
            byte[] verbs, int verbCount,
            float[] xy, int pointCount,
            float[] conics, int conicCount,
            int moveCount, bool hasCurves, bool closed, bool verbAfterClose,
            bool pooledVerbs = false, bool pooledXy = false, bool pooledConics = false)
        {
            ReturnPooledArrays();
            _fillType = fillType;
            _verbs = verbs;
            _verbCount = verbCount;
            _xy = xy;
            _pointCount = pointCount;
            _conics = conics;
            _conicCount = conicCount;
            _moveCount = moveCount;
            _hasCurves = hasCurves;
            _closed = closed;
            _verbAfterClose = verbAfterClose;
            _pooledVerbs = pooledVerbs;
            _pooledXy = pooledXy;
            _pooledConics = pooledConics;
            _managedOnly = true;
            _nativeDirty = true;
        }

        private void ReturnPooledArrays()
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

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal bool TryGetRawPathData(
            out int fillType,
            out ReadOnlySpan<byte> verbs,
            out ReadOnlySpan<float> xyPairs,
            out int pointCount,
            out ReadOnlySpan<float> conics)
        {
            if (_managedOnly && _verbCount > 0)
            {
                fillType = (int)_fillType;
                verbs = _verbs.AsSpan(0, _verbCount);
                xyPairs = _xy.AsSpan(0, _pointCount * 2);
                pointCount = _pointCount;
                conics = _conicCount > 0 ? _conics.AsSpan(0, _conicCount) : ReadOnlySpan<float>.Empty;
                return true;
            }
            fillType = 0;
            verbs = default;
            xyPairs = default;
            pointCount = 0;
            conics = default;
            return false;
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void GrowVerbs(int need)
        {
            int newCap = Math.Max(32, Math.Max(_verbs.Length * 2, need));
            if (_pooledVerbs)
            {
                var next = System.Buffers.ArrayPool<byte>.Shared.Rent(newCap);
                if (_verbCount > 0) Array.Copy(_verbs, next, _verbCount);
                var old = _verbs;
                _verbs = next;
                if (old.Length > 0) System.Buffers.ArrayPool<byte>.Shared.Return(old);
            }
            else
            {
                Array.Resize(ref _verbs, newCap);
            }
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void GrowPoints(int needFloats)
        {
            int newCap = Math.Max(64, Math.Max(_xy.Length * 2, needFloats));
            if (_pooledXy)
            {
                var next = System.Buffers.ArrayPool<float>.Shared.Rent(newCap);
                if (_pointCount > 0) Array.Copy(_xy, next, _pointCount * 2);
                var old = _xy;
                _xy = next;
                if (old.Length > 0) System.Buffers.ArrayPool<float>.Shared.Return(old);
            }
            else
            {
                Array.Resize(ref _xy, newCap);
            }
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void GrowConics(int need)
        {
            int newCap = Math.Max(8, Math.Max(_conics.Length * 2, need));
            if (_pooledConics)
            {
                var next = System.Buffers.ArrayPool<float>.Shared.Rent(newCap);
                if (_conicCount > 0) Array.Copy(_conics, next, _conicCount);
                var old = _conics;
                _conics = next;
                if (old.Length > 0) System.Buffers.ArrayPool<float>.Shared.Return(old);
            }
            else
            {
                Array.Resize(ref _conics, newCap);
            }
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private void EnsureVerbCap(int add)
        {
            int need = _verbCount + add;
            if (need > _verbs.Length) GrowVerbs(need);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private void EnsurePointCap(int addPoints)
        {
            int need = (_pointCount + addPoints) * 2;
            if (need > _xy.Length) GrowPoints(need);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private void EnsureConicCap(int add)
        {
            int need = _conicCount + add;
            if (need > _conics.Length) GrowConics(need);
        }

        internal void* SyncNativeHandle()
        {
            ThrowIfDisposed();
            if (_handle == IntPtr.Zero)
            {
                AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->PathNew());
                _nativeDirty = true;
            }
            if (_nativeDirty && _managedOnly)
            {
                FerroSkiaRing.FlushCurrentIfNativeRefs();
                fixed (byte* v = _verbs)
                fixed (float* xy = _xy)
                fixed (float* cw = _conics)
                {
                    FerroSkiaNative.Api->PathSetVerbsPoints(
                        (void*)_handle, (int)_fillType,
                        v, _verbCount, xy, _pointCount, cw, _conicCount);
                }
                _nativeDirty = false;
            }
            return (void*)_handle;
        }

        internal void PromoteToNative()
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

        internal void* NativeWrite()
        {
            PromoteToNative();
            return (void*)_handle;
        }

        internal void NativeWritten() => _fillType = (SKPathFillType)FerroSkiaNative.Api->PathGetFillType((void*)_handle);

        public SKPathFillType FillType
        {
            get => _fillType;
            set
            {
                if (_fillType == value) return;
                _fillType = value;
                if (_managedOnly) _nativeDirty = true;
                else if (_handle != IntPtr.Zero)
                {
                    FerroSkiaRing.FlushCurrentIfNativeRefs();
                    FerroSkiaNative.Api->PathSetFillType((void*)_handle, (int)value);
                }
            }
        }

        public int PointCount => _managedOnly ? _pointCount : FerroSkiaNative.Api->PathPointCount(SyncNativeHandle());
        public int VerbCount => _managedOnly ? _verbCount : FerroSkiaNative.Api->PathVerbCount(SyncNativeHandle());
        public bool IsEmpty => VerbCount == 0;
        public bool IsConvex => FerroSkiaNative.HasV3 && FerroSkiaNative.Api->PathIsConvex(SyncNativeHandle()) != 0;
        public bool IsConcave => !IsConvex;

        public bool IsRect
        {
            get
            {
                if (!FerroSkiaNative.HasV3) return false;
                FerroSkiaRectNative r;
                return FerroSkiaNative.Api->PathIsRect(SyncNativeHandle(), &r) != 0;
            }
        }

        public SKRect GetRect()
        {
            if (!FerroSkiaNative.HasV3) return SKRect.Empty;
            FerroSkiaRectNative r;
            return FerroSkiaNative.Api->PathIsRect(SyncNativeHandle(), &r) != 0
                ? new SKRect(r.Left, r.Top, r.Right, r.Bottom)
                : SKRect.Empty;
        }

        public bool IsOval
        {
            get
            {
                if (!FerroSkiaNative.HasV3) return false;
                FerroSkiaRectNative r;
                return FerroSkiaNative.Api->PathIsOval(SyncNativeHandle(), &r) != 0;
            }
        }

        public SKRect GetOvalBounds()
        {
            if (!FerroSkiaNative.HasV3) return SKRect.Empty;
            FerroSkiaRectNative r;
            return FerroSkiaNative.Api->PathIsOval(SyncNativeHandle(), &r) != 0
                ? new SKRect(r.Left, r.Top, r.Right, r.Bottom)
                : SKRect.Empty;
        }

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
        public SKPoint this[int index] => GetPoint(index);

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
                MoveToNativeFallback(x, y);
                return;
            }
            if (_closed) _verbAfterClose = true;
            int vc = _verbCount;
            int pc2 = _pointCount * 2;
            if ((uint)vc >= (uint)_verbs.Length) GrowVerbs(vc + 1);
            if ((uint)(pc2 + 1) >= (uint)_xy.Length) GrowPoints(pc2 + 2);
            _verbs[vc] = 0;
            _verbCount = vc + 1;
            _xy[pc2] = x;
            _xy[pc2 + 1] = y;
            _pointCount++;
            _moveCount++;
            _nativeDirty = true;
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void MoveToNativeFallback(float x, float y)
        {
            using var tmp = new SKPath(); tmp.MoveTo(x, y); AddPath(tmp);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void MoveTo(SKPoint point) => MoveTo(point.X, point.Y);

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void LineTo(float x, float y)
        {
            if (!_managedOnly)
            {
                LineToNativeFallback(x, y);
                return;
            }
            int vc = _verbCount;
            if (vc == 0)
            {
                MoveTo(0f, 0f);
                vc = _verbCount;
            }
            if (_closed) _verbAfterClose = true;
            int pc2 = _pointCount * 2;
            if ((uint)vc >= (uint)_verbs.Length) GrowVerbs(vc + 1);
            if ((uint)(pc2 + 1) >= (uint)_xy.Length) GrowPoints(pc2 + 2);
            _verbs[vc] = 1;
            _verbCount = vc + 1;
            _xy[pc2] = x;
            _xy[pc2 + 1] = y;
            _pointCount++;
            _nativeDirty = true;
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void LineToNativeFallback(float x, float y)
        {
            using var tmp = new SKPath(); tmp.MoveTo(LastPoint); tmp.LineTo(x, y); AddPath(tmp, SKPathAddMode.Extend);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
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
        public void RQuadTo(SKPoint point0, SKPoint point1) => RQuadTo(point0.X, point0.Y, point1.X, point1.Y);
        public void RConicTo(float dx0, float dy0, float dx1, float dy1, float w) { var lp = LastPoint; ConicTo(lp.X + dx0, lp.Y + dy0, lp.X + dx1, lp.Y + dy1, w); }
        public void RConicTo(SKPoint point0, SKPoint point1, float w) => RConicTo(point0.X, point0.Y, point1.X, point1.Y, w);
        public void RCubicTo(float dx0, float dy0, float dx1, float dy1, float dx2, float dy2) { var lp = LastPoint; CubicTo(lp.X + dx0, lp.Y + dy0, lp.X + dx1, lp.Y + dy1, lp.X + dx2, lp.Y + dy2); }
        public void RCubicTo(SKPoint point0, SKPoint point1, SKPoint point2) => RCubicTo(point0.X, point0.Y, point1.X, point1.Y, point2.X, point2.Y);

        public void ArcTo(SKRect oval, float startAngle, float sweepAngle, bool forceMoveTo)
        {
            PromoteToNative();
            var r = new FerroSkiaRectNative { Left = oval.Left, Top = oval.Top, Right = oval.Right, Bottom = oval.Bottom };
            FerroSkiaNative.Api->PathArcTo((void*)_handle, &r, startAngle, sweepAngle, forceMoveTo ? (byte)1 : (byte)0);
        }

        public void ArcTo(float rx, float ry, float xAxisRotate, SKPathArcSize largeArc, SKPathDirection sweep, float x, float y)
        {
            PromoteToNative();
            if (FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->PathArcToRotated((void*)_handle, rx, ry, xAxisRotate, (int)largeArc, (int)sweep, x, y);
        }
        public void ArcTo(SKPoint r, float xAxisRotate, SKPathArcSize largeArc, SKPathDirection sweep, SKPoint xy)
            => ArcTo(r.X, r.Y, xAxisRotate, largeArc, sweep, xy.X, xy.Y);

        public void RArcTo(float rx, float ry, float xAxisRotate, SKPathArcSize largeArc, SKPathDirection sweep, float x, float y)
        {
            var lp = LastPoint;
            ArcTo(rx, ry, xAxisRotate, largeArc, sweep, lp.X + x, lp.Y + y);
        }
        public void RArcTo(SKPoint r, float xAxisRotate, SKPathArcSize largeArc, SKPathDirection sweep, SKPoint xy)
            => RArcTo(r.X, r.Y, xAxisRotate, largeArc, sweep, xy.X, xy.Y);

        public void ArcTo(float x1, float y1, float x2, float y2, float radius)
        {
            PromoteToNative();
            if (FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->PathArcToTangent((void*)_handle, x1, y1, x2, y2, radius);
        }
        public void ArcTo(SKPoint point1, SKPoint point2, float radius) => ArcTo(point1.X, point1.Y, point2.X, point2.Y, radius);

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
                if (n > 1)
                    _verbs.AsSpan(_verbCount, n - 1).Fill(1);
                _verbCount += n - 1;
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
            FerroSkiaNative.Api->PathAddRect((void*)_handle, &r, (int)direction);
        }

        public void AddRoundRect(SKRect rect, float rx, float ry, SKPathDirection dir = SKPathDirection.Clockwise)
        {
            PromoteToNative();
            var r = new FerroSkiaRectNative { Left = rect.Left, Top = rect.Top, Right = rect.Right, Bottom = rect.Bottom };
            FerroSkiaNative.Api->PathAddRoundRect((void*)_handle, &r, rx, ry, (int)dir);
        }
        public void AddRoundRect(SKRoundRect rect, SKPathDirection direction = SKPathDirection.Clockwise)
        {
            if (rect is null) return;
            PromoteToNative();
            var r = new FerroSkiaRectNative { Left = rect._rect.Left, Top = rect._rect.Top, Right = rect._rect.Right, Bottom = rect._rect.Bottom };
            Span<float> rad = stackalloc float[8];
            for (int i = 0; i < 4; i++) { rad[i * 2] = rect._radii[i].X; rad[i * 2 + 1] = rect._radii[i].Y; }
            fixed (float* rp = rad)
                FerroSkiaNative.Api->PathAddRrectRadii((void*)_handle, &r, rp, (int)direction);
        }

        public void AddOval(SKRect rect, SKPathDirection direction = SKPathDirection.Clockwise)
        {
            PromoteToNative();
            var r = new FerroSkiaRectNative { Left = rect.Left, Top = rect.Top, Right = rect.Right, Bottom = rect.Bottom };
            FerroSkiaNative.Api->PathAddOval((void*)_handle, &r, (int)direction);
        }

        public void AddCircle(float x, float y, float radius, SKPathDirection dir = SKPathDirection.Clockwise)
        {
            PromoteToNative();
            FerroSkiaNative.Api->PathAddCircle((void*)_handle, x, y, radius, (int)dir);
        }

        public void AddArc(SKRect oval, float startAngle, float sweepAngle)
        {
            PromoteToNative();
            var r = new FerroSkiaRectNative { Left = oval.Left, Top = oval.Top, Right = oval.Right, Bottom = oval.Bottom };
            FerroSkiaNative.Api->PathAddArc((void*)_handle, &r, startAngle, sweepAngle);
        }

        public void AddPath(SKPath other, float dx, float dy, SKPathAddMode mode = SKPathAddMode.Append)
        {
            if (other is null) return;
            void* src = other.SyncNativeHandle();
            PromoteToNative();
            FerroSkiaNative.Api->PathAddPath((void*)_handle, src, dx, dy, (int)mode);
        }
        public void AddPath(SKPath other, SKPathAddMode mode = SKPathAddMode.Append) => AddPath(other, 0f, 0f, mode);
        public void AddPath(SKPath other, in SKMatrix matrix, SKPathAddMode mode = SKPathAddMode.Append)
        {
            if (other is null) return;
            using var copy = new SKPath(other);
            copy.Transform(in matrix);
            AddPath(copy, 0f, 0f, mode);
        }

        public void AddPathReverse(SKPath other)
        {
            if (other is null || other.IsEmpty) return;
            var pts = other.Points;
            if (pts.Length == 0) return;
            // Skia gives no function for it: only what is right for one open contour of lines is answered.
            if (!other._managedOnly || other._moveCount != 1 || other._hasCurves || other._closed) throw new NotSupportedException("A path with curves, or with a closed or a second contour, is not reversed by FerroUI.SkiaSharp yet.");
            Array.Reverse(pts);
            AddPoly(pts, close: false);
        }

        public void Transform(in SKMatrix matrix)
        {
            PromoteToNative();
            Span<float> m = stackalloc float[9];
            matrix.CopyTo(m);
            fixed (float* mp = m) FerroSkiaNative.Api->PathTransform((void*)_handle, mp);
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
            if (_handle != IntPtr.Zero) FerroSkiaRing.FlushCurrentIfNativeRefs();
            _verbCount = 0; _pointCount = 0; _conicCount = 0; _moveCount = 0;
            _hasCurves = false; _closed = false; _verbAfterClose = false;
            _fillType = SKPathFillType.Winding;
            _managedOnly = true; _nativeDirty = true;
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->PathReset((void*)_handle);
        }

        public void Rewind()
        {
            if (_handle != IntPtr.Zero) FerroSkiaRing.FlushCurrentIfNativeRefs();
            _verbCount = 0; _pointCount = 0; _conicCount = 0; _moveCount = 0;
            _hasCurves = false; _closed = false; _verbAfterClose = false;
            _managedOnly = true; _nativeDirty = true;
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->PathRewind((void*)_handle);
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
            bool ok = FerroSkiaNative.Api->PathOp(a, b, (int)op, (void*)result._handle) != 0;
            if (ok && result._handle != IntPtr.Zero)
                result._fillType = (SKPathFillType)FerroSkiaNative.Api->PathGetFillType((void*)result._handle);
            return ok;
        }

        public SKPath? Op(SKPath other, SKPathOp op)
        {
            var res = new SKPath();
            if (Op(other, op, res)) return res;
            res.Dispose();
            return null;
        }

        public bool Simplify(SKPath result)
        {
            if (result is null || !FerroSkiaNative.HasV3) return false;
            void* src = SyncNativeHandle();
            result.PromoteToNative();
            bool ok = FerroSkiaNative.Api->PathSimplify(src, (void*)result._handle) != 0;
            if (ok && result._handle != IntPtr.Zero)
                result._fillType = (SKPathFillType)FerroSkiaNative.Api->PathGetFillType((void*)result._handle);
            return ok;
        }

        public SKPath? Simplify()
        {
            var res = new SKPath();
            if (Simplify(res)) return res;
            res.Dispose();
            return null;
        }

        public bool ToWinding(SKPath result)
        {
            if (result is null || !FerroSkiaNative.HasV3) return false;
            void* src = SyncNativeHandle();
            result.PromoteToNative();
            bool ok = FerroSkiaNative.Api->PathAsWinding(src, (void*)result._handle) != 0;
            if (ok && result._handle != IntPtr.Zero)
                result._fillType = (SKPathFillType)FerroSkiaNative.Api->PathGetFillType((void*)result._handle);
            return ok;
        }

        public SKPath? ToWinding()
        {
            var res = new SKPath();
            if (ToWinding(res)) return res;
            res.Dispose();
            return null;
        }

        protected override void DisposeManaged() => ReturnPooledArrays();
        protected override void DisposeUnownedManaged() => ReturnPooledArrays();

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero)
                FerroSkiaNative.Api->PathDestroy((void*)_handle);
        }
    }

    public unsafe partial class SKShader
    {
        internal SKShader(nint handle, bool owns) : base(handle, owns) { }

        private static bool IsValidColorPos(int colorCount, float[]? colorPos)
            => colorPos is null || colorPos.Length >= colorCount;

        private static SKColor[] ConvertColors(SKColorF[] colors)
        {
            var arr = new SKColor[colors.Length];
            for (int i = 0; i < colors.Length; i++) arr[i] = (SKColor)colors[i];
            return arr;
        }

        public static SKShader CreateEmpty()
            => FerroSkiaNative.HasV3 ? new((nint)FerroSkiaNative.Api->ShaderNewEmpty(), true) : CreateColor(SKColors.Empty);

        public static SKShader CreateColor(SKColor color) => new((nint)FerroSkiaNative.Api->ShaderNewColor(color._color), true);
        public static SKShader CreateColor(SKColorF color, SKColorSpace? colorspace) => CreateColor((SKColor)color);

        public static SKShader? CreateLinearGradient(SKPoint start, SKPoint end, SKColor[] colors, SKShaderTileMode mode)
            => CreateLinearGradient(start, end, colors, null, mode);
        public static SKShader? CreateLinearGradient(SKPoint start, SKPoint end, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode)
        {
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors.Length, colorPos)) return null;
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            {
                void* h = FerroSkiaNative.Api->ShaderNewLinearGradient(start.X, start.Y, end.X, end.Y, (uint*)cp, pp, colors.Length, (int)mode, null);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }
        public static SKShader? CreateLinearGradient(SKPoint start, SKPoint end, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode, SKMatrix localMatrix)
        {
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors.Length, colorPos)) return null;
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->ShaderNewLinearGradient(start.X, start.Y, end.X, end.Y, (uint*)cp, pp, colors.Length, (int)mode, mp);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }
        public static SKShader? CreateLinearGradient(SKPoint start, SKPoint end, SKColorF[] colors, SKColorSpace? colorspace, SKShaderTileMode mode)
            => colors is null ? null : CreateLinearGradient(start, end, ConvertColors(colors), null, mode);
        public static SKShader? CreateLinearGradient(SKPoint start, SKPoint end, SKColorF[] colors, SKColorSpace? colorspace, float[]? colorPos, SKShaderTileMode mode)
            => colors is null ? null : CreateLinearGradient(start, end, ConvertColors(colors), colorPos, mode);
        public static SKShader? CreateLinearGradient(SKPoint start, SKPoint end, SKColorF[] colors, SKColorSpace? colorspace, float[]? colorPos, SKShaderTileMode mode, SKMatrix localMatrix)
            => colors is null ? null : CreateLinearGradient(start, end, ConvertColors(colors), colorPos, mode, localMatrix);

        public static SKShader? CreateRadialGradient(SKPoint center, float radius, SKColor[] colors, SKShaderTileMode mode)
            => CreateRadialGradient(center, radius, colors, null, mode);
        public static SKShader? CreateRadialGradient(SKPoint center, float radius, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode)
        {
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors.Length, colorPos)) return null;
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            {
                void* h = FerroSkiaNative.Api->ShaderNewRadialGradient(center.X, center.Y, radius, (uint*)cp, pp, colors.Length, (int)mode, null);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }
        public static SKShader? CreateRadialGradient(SKPoint center, float radius, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode, SKMatrix localMatrix)
        {
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors.Length, colorPos)) return null;
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->ShaderNewRadialGradient(center.X, center.Y, radius, (uint*)cp, pp, colors.Length, (int)mode, mp);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }
        public static SKShader? CreateRadialGradient(SKPoint center, float radius, SKColorF[] colors, SKColorSpace? colorspace, SKShaderTileMode mode)
            => colors is null ? null : CreateRadialGradient(center, radius, ConvertColors(colors), null, mode);
        public static SKShader? CreateRadialGradient(SKPoint center, float radius, SKColorF[] colors, SKColorSpace? colorspace, float[]? colorPos, SKShaderTileMode mode)
            => colors is null ? null : CreateRadialGradient(center, radius, ConvertColors(colors), colorPos, mode);
        public static SKShader? CreateRadialGradient(SKPoint center, float radius, SKColorF[] colors, SKColorSpace? colorspace, float[]? colorPos, SKShaderTileMode mode, SKMatrix localMatrix)
            => colors is null ? null : CreateRadialGradient(center, radius, ConvertColors(colors), colorPos, mode, localMatrix);

        public static SKShader? CreateSweepGradient(SKPoint center, SKColor[] colors)
            => CreateSweepGradient(center, colors, null, SKShaderTileMode.Clamp, 0f, 360f);
        public static SKShader? CreateSweepGradient(SKPoint center, SKColor[] colors, float[]? colorPos)
            => CreateSweepGradient(center, colors, colorPos, SKShaderTileMode.Clamp, 0f, 360f);
        public static SKShader? CreateSweepGradient(SKPoint center, SKColor[] colors, float[]? colorPos, SKMatrix localMatrix)
            => CreateSweepGradient(center, colors, colorPos, SKShaderTileMode.Clamp, 0f, 360f, localMatrix);
        public static SKShader? CreateSweepGradient(SKPoint center, SKColor[] colors, SKShaderTileMode tileMode, float startAngle, float endAngle)
            => CreateSweepGradient(center, colors, null, tileMode, startAngle, endAngle);
        public static SKShader? CreateSweepGradient(SKPoint center, SKColor[] colors, float[]? colorPos, SKShaderTileMode tileMode, float startAngle, float endAngle)
        {
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors.Length, colorPos)) return null;
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            {
                void* h = FerroSkiaNative.Api->ShaderNewSweepGradient(center.X, center.Y, startAngle, endAngle, (uint*)cp, pp, colors.Length, (int)tileMode, null);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }
        public static SKShader? CreateSweepGradient(SKPoint center, SKColor[] colors, float[]? colorPos, SKShaderTileMode tileMode, float startAngle, float endAngle, SKMatrix localMatrix)
        {
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors.Length, colorPos)) return null;
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->ShaderNewSweepGradient(center.X, center.Y, startAngle, endAngle, (uint*)cp, pp, colors.Length, (int)tileMode, mp);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }
        public static SKShader? CreateSweepGradient(SKPoint center, SKColorF[] colors, SKColorSpace? colorspace)
            => colors is null ? null : CreateSweepGradient(center, ConvertColors(colors));
        public static SKShader? CreateSweepGradient(SKPoint center, SKColorF[] colors, SKColorSpace? colorspace, float[]? colorPos)
            => colors is null ? null : CreateSweepGradient(center, ConvertColors(colors), colorPos);
        public static SKShader? CreateSweepGradient(SKPoint center, SKColorF[] colors, SKColorSpace? colorspace, float[]? colorPos, SKMatrix localMatrix)
            => colors is null ? null : CreateSweepGradient(center, ConvertColors(colors), colorPos, localMatrix);
        public static SKShader? CreateSweepGradient(SKPoint center, SKColorF[] colors, SKColorSpace? colorspace, SKShaderTileMode tileMode, float startAngle, float endAngle)
            => colors is null ? null : CreateSweepGradient(center, ConvertColors(colors), tileMode, startAngle, endAngle);
        public static SKShader? CreateSweepGradient(SKPoint center, SKColorF[] colors, SKColorSpace? colorspace, float[]? colorPos, SKShaderTileMode tileMode, float startAngle, float endAngle)
            => colors is null ? null : CreateSweepGradient(center, ConvertColors(colors), colorPos, tileMode, startAngle, endAngle);
        public static SKShader? CreateSweepGradient(SKPoint center, SKColorF[] colors, SKColorSpace? colorspace, float[]? colorPos, SKShaderTileMode tileMode, float startAngle, float endAngle, SKMatrix localMatrix)
            => colors is null ? null : CreateSweepGradient(center, ConvertColors(colors), colorPos, tileMode, startAngle, endAngle, localMatrix);

        public static SKShader? CreateTwoPointConicalGradient(SKPoint start, float startRadius, SKPoint end, float endRadius, SKColor[] colors, SKShaderTileMode mode)
            => CreateTwoPointConicalGradient(start, startRadius, end, endRadius, colors, null, mode);
        public static SKShader? CreateTwoPointConicalGradient(SKPoint start, float startRadius, SKPoint end, float endRadius, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode)
        {
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors.Length, colorPos)) return null;
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            {
                void* h = FerroSkiaNative.Api->ShaderNewTwoPointConicalGradient(start.X, start.Y, startRadius, end.X, end.Y, endRadius, (uint*)cp, pp, colors.Length, (int)mode, null);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }
        public static SKShader? CreateTwoPointConicalGradient(SKPoint start, float startRadius, SKPoint end, float endRadius, SKColor[] colors, float[]? colorPos, SKShaderTileMode mode, SKMatrix localMatrix)
        {
            if (colors is null || colors.Length == 0 || !IsValidColorPos(colors.Length, colorPos)) return null;
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (SKColor* cp = colors)
            fixed (float* pp = colorPos)
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->ShaderNewTwoPointConicalGradient(start.X, start.Y, startRadius, end.X, end.Y, endRadius, (uint*)cp, pp, colors.Length, (int)mode, mp);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }
        public static SKShader? CreateTwoPointConicalGradient(SKPoint start, float startRadius, SKPoint end, float endRadius, SKColorF[] colors, SKColorSpace? colorspace, SKShaderTileMode mode)
            => colors is null ? null : CreateTwoPointConicalGradient(start, startRadius, end, endRadius, ConvertColors(colors), null, mode);
        public static SKShader? CreateTwoPointConicalGradient(SKPoint start, float startRadius, SKPoint end, float endRadius, SKColorF[] colors, SKColorSpace? colorspace, float[]? colorPos, SKShaderTileMode mode)
            => colors is null ? null : CreateTwoPointConicalGradient(start, startRadius, end, endRadius, ConvertColors(colors), colorPos, mode);
        public static SKShader? CreateTwoPointConicalGradient(SKPoint start, float startRadius, SKPoint end, float endRadius, SKColorF[] colors, SKColorSpace? colorspace, float[]? colorPos, SKShaderTileMode mode, SKMatrix localMatrix)
            => colors is null ? null : CreateTwoPointConicalGradient(start, startRadius, end, endRadius, ConvertColors(colors), colorPos, mode, localMatrix);

        public static SKShader? CreatePerlinNoiseFractalNoise(float baseFrequencyX, float baseFrequencyY, int numOctaves, float seed)
            => CreatePerlinNoiseFractalNoise(baseFrequencyX, baseFrequencyY, numOctaves, seed, SKPointI.Empty);
        public static SKShader? CreatePerlinNoiseFractalNoise(float baseFrequencyX, float baseFrequencyY, int numOctaves, float seed, SKPointI tileSize)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ShaderNewPerlinNoise(0, baseFrequencyX, baseFrequencyY, numOctaves, seed, tileSize.X, tileSize.Y);
            return h != null ? new SKShader((nint)h, true) : null;
        }
        public static SKShader? CreatePerlinNoiseFractalNoise(float baseFrequencyX, float baseFrequencyY, int numOctaves, float seed, SKSizeI tileSize)
            => CreatePerlinNoiseFractalNoise(baseFrequencyX, baseFrequencyY, numOctaves, seed, new SKPointI(tileSize.Width, tileSize.Height));

        public static SKShader? CreatePerlinNoiseTurbulence(float baseFrequencyX, float baseFrequencyY, int numOctaves, float seed)
            => CreatePerlinNoiseTurbulence(baseFrequencyX, baseFrequencyY, numOctaves, seed, SKPointI.Empty);
        public static SKShader? CreatePerlinNoiseTurbulence(float baseFrequencyX, float baseFrequencyY, int numOctaves, float seed, SKPointI tileSize)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ShaderNewPerlinNoise(1, baseFrequencyX, baseFrequencyY, numOctaves, seed, tileSize.X, tileSize.Y);
            return h != null ? new SKShader((nint)h, true) : null;
        }
        public static SKShader? CreatePerlinNoiseTurbulence(float baseFrequencyX, float baseFrequencyY, int numOctaves, float seed, SKSizeI tileSize)
            => CreatePerlinNoiseTurbulence(baseFrequencyX, baseFrequencyY, numOctaves, seed, new SKPointI(tileSize.Width, tileSize.Height));

        public static SKShader? CreateCompose(SKShader shaderA, SKShader shaderB, SKBlendMode mode)
        {
            if (shaderA is null || shaderB is null || shaderA._handle == IntPtr.Zero || shaderB._handle == IntPtr.Zero) return null;
            void* h = FerroSkiaNative.Api->ShaderNewCompose((void*)shaderA._handle, (void*)shaderB._handle, (int)mode);
            return h != null ? new SKShader((nint)h, true) : null;
        }
        public static SKShader? CreateCompose(SKShader shaderA, SKShader shaderB) => CreateCompose(shaderA, shaderB, SKBlendMode.SrcOver);
        public static SKShader? CreateBlend(SKBlendMode mode, SKShader shaderA, SKShader shaderB) => CreateCompose(shaderA, shaderB, mode);
        public static SKShader? CreateBlend(SKBlender blender, SKShader shaderA, SKShader shaderB)
        {
            if (blender is null || shaderA is null || shaderB is null || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ShaderNewBlender((void*)blender._handle, (void*)shaderA._handle, (void*)shaderB._handle);
            return h != null ? new SKShader((nint)h, true) : null;
        }

        public SKShader? WithLocalMatrix(SKMatrix localMatrix)
        {
            if (_handle == IntPtr.Zero) return null;
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->ShaderWithLocalMatrix((void*)_handle, mp);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }
        public static SKShader? CreateLocalMatrix(SKShader shader, SKMatrix localMatrix) => shader?.WithLocalMatrix(localMatrix);

        public SKShader? WithColorFilter(SKColorFilter filter)
        {
            if (_handle == IntPtr.Zero || filter is null || filter._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ShaderWithColorFilter((void*)_handle, (void*)filter._handle);
            return h != null ? new SKShader((nint)h, true) : null;
        }
        public static SKShader? CreateColorFilter(SKShader shader, SKColorFilter filter) => shader?.WithColorFilter(filter);

        public static SKShader? CreateImage(SKImage src) => src?.ToShader();
        public static SKShader? CreateImage(SKImage src, SKShaderTileMode tmx, SKShaderTileMode tmy) => src?.ToShader(tmx, tmy);
        public static SKShader? CreateImage(SKImage src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKSamplingOptions sampling) => src?.ToShader(tmx, tmy, sampling);
        public static SKShader? CreateImage(SKImage src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterQuality quality) => src?.ToShader(tmx, tmy, SKSamplingOptions.FromFilterQuality(quality));
        public static SKShader? CreateImage(SKImage src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKMatrix localMatrix) => src?.ToShader(tmx, tmy, SKSamplingOptions.Default, localMatrix);
        public static SKShader? CreateImage(SKImage src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKSamplingOptions sampling, SKMatrix localMatrix) => src?.ToShader(tmx, tmy, sampling, localMatrix);
        public static SKShader? CreateImage(SKImage src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterQuality quality, SKMatrix localMatrix) => src?.ToShader(tmx, tmy, SKSamplingOptions.FromFilterQuality(quality), localMatrix);

        public static SKShader? CreateBitmap(SKBitmap src) => src?.ToShader();
        public static SKShader? CreateBitmap(SKBitmap src, SKShaderTileMode tmx, SKShaderTileMode tmy) => src?.ToShader(tmx, tmy);
        public static SKShader? CreateBitmap(SKBitmap src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKMatrix localMatrix) => src?.ToShader(tmx, tmy, SKSamplingOptions.Default, localMatrix);

        public static SKShader? CreatePicture(SKPicture src) => src?.ToShader();
        public static SKShader? CreatePicture(SKPicture src, SKShaderTileMode tmx, SKShaderTileMode tmy) => src?.ToShader(tmx, tmy);
        public static SKShader? CreatePicture(SKPicture src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterMode filterMode) => src?.ToShader(tmx, tmy, filterMode);
        public static SKShader? CreatePicture(SKPicture src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKRect tile) => src?.ToShader(tmx, tmy, tile);
        public static SKShader? CreatePicture(SKPicture src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterMode filterMode, SKRect tile) => src?.ToShader(tmx, tmy, filterMode, tile);
        public static SKShader? CreatePicture(SKPicture src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKMatrix localMatrix, SKRect tile) => src?.ToShader(tmx, tmy, localMatrix, tile);
        public static SKShader? CreatePicture(SKPicture src, SKShaderTileMode tmx, SKShaderTileMode tmy, SKFilterMode filterMode, SKMatrix localMatrix, SKRect tile) => src?.ToShader(tmx, tmy, filterMode, localMatrix, tile);

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->ShaderDestroy((void*)_handle);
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
            if (outer is null || inner is null || outer._handle == IntPtr.Zero || inner._handle == IntPtr.Zero) return null;
            void* h = FerroSkiaNative.Api->ColorFilterNewCompose((void*)outer._handle, (void*)inner._handle);
            return h != null ? new SKColorFilter((nint)h, true) : null;
        }

        public static SKColorFilter CreateLumaColor() => new((nint)FerroSkiaNative.Api->ColorFilterNewLuma(), true);

        public static SKColorFilter? CreateOverdraw(ReadOnlySpan<SKColor> colors)
        {
            if (colors.Length < 6 || !FerroSkiaNative.HasV3) return null;
            fixed (SKColor* cp = colors)
            {
                void* h = FerroSkiaNative.Api->ColorFilterNewOverdraw((uint*)cp);
                return h != null ? new SKColorFilter((nint)h, true) : null;
            }
        }
        public static SKColorFilter? CreateOverdraw(SKColor[] colors)
            => colors is null ? null : CreateOverdraw((ReadOnlySpan<SKColor>)colors);

        public static SKColorFilter? CreateHighContrast(SKHighContrastConfig config)
            => CreateHighContrast(config.Grayscale, config.InvertStyle, config.Contrast);
        public static SKColorFilter? CreateHighContrast(bool grayscale, SKHighContrastConfigInvertStyle invertStyle, float contrast)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ColorFilterNewHighContrast(grayscale ? (byte)1 : (byte)0, (int)invertStyle, contrast);
            return h != null ? new SKColorFilter((nint)h, true) : null;
        }

        public static SKColorFilter? CreateTable(ReadOnlySpan<byte> table)
        {
            if (table.Length < 256 || !FerroSkiaNative.HasV3) return null;
            fixed (byte* tp = table)
            {
                void* h = FerroSkiaNative.Api->ColorFilterNewTable(tp);
                return h != null ? new SKColorFilter((nint)h, true) : null;
            }
        }
        public static SKColorFilter? CreateTable(byte[] table) => table is null ? null : CreateTable((ReadOnlySpan<byte>)table);

        public static SKColorFilter? CreateTable(ReadOnlySpan<byte> tableA, ReadOnlySpan<byte> tableR, ReadOnlySpan<byte> tableG, ReadOnlySpan<byte> tableB)
        {
            if (!FerroSkiaNative.HasV3) return null;
            fixed (byte* a = tableA.Length >= 256 ? tableA : default)
            fixed (byte* r = tableR.Length >= 256 ? tableR : default)
            fixed (byte* g = tableG.Length >= 256 ? tableG : default)
            fixed (byte* b = tableB.Length >= 256 ? tableB : default)
            {
                void* h = FerroSkiaNative.Api->ColorFilterNewTableArgb(a, r, g, b);
                return h != null ? new SKColorFilter((nint)h, true) : null;
            }
        }
        public static SKColorFilter? CreateTable(byte[]? tableA, byte[]? tableR, byte[]? tableG, byte[]? tableB)
            => CreateTable(tableA ?? ReadOnlySpan<byte>.Empty, tableR ?? ReadOnlySpan<byte>.Empty, tableG ?? ReadOnlySpan<byte>.Empty, tableB ?? ReadOnlySpan<byte>.Empty);

        public static SKColorFilter CreateLinearToSrgbGamma()
            => new((nint)FerroSkiaNative.Api->ColorFilterNewLinearToSrgb(), true);
        public static SKColorFilter CreateSrgbToLinearGamma()
            => new((nint)FerroSkiaNative.Api->ColorFilterNewSrgbToLinear(), true);

        public static SKColorFilter? CreateLerp(float weight, SKColorFilter filter0, SKColorFilter filter1)
        {
            if (filter0 is null || filter1 is null || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ColorFilterNewLerp(weight, (void*)filter0._handle, (void*)filter1._handle);
            return h != null ? new SKColorFilter((nint)h, true) : null;
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->ColorFilterDestroy((void*)_handle);
        }
    }

    public unsafe partial class SKImageFilter
    {
        internal SKImageFilter(nint handle, bool owns) : base(handle, owns) { }

        private static FerroSkiaRectNative ToNativeRect(SKRect r) => new() { Left = r.Left, Top = r.Top, Right = r.Right, Bottom = r.Bottom };

        public static SKImageFilter? CreateBlur(float sigmaX, float sigmaY)
            => CreateBlur(sigmaX, sigmaY, SKShaderTileMode.Decal, null);
        public static SKImageFilter? CreateBlur(float sigmaX, float sigmaY, SKShaderTileMode tileMode)
            => CreateBlur(sigmaX, sigmaY, tileMode, null);
        public static SKImageFilter? CreateBlur(float sigmaX, float sigmaY, SKImageFilter? input)
            => CreateBlur(sigmaX, sigmaY, SKShaderTileMode.Decal, input);
        public static SKImageFilter? CreateBlur(float sigmaX, float sigmaY, SKShaderTileMode tileMode, SKImageFilter? input)
        {
            void* h = FerroSkiaNative.Api->ImageFilterNewBlur(sigmaX, sigmaY, (int)tileMode, input != null ? (void*)input._handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateBlur(float sigmaX, float sigmaY, SKImageFilter? input, SKRect cropRect)
            => CreateBlur(sigmaX, sigmaY, SKShaderTileMode.Decal, input, cropRect);
        public static SKImageFilter? CreateBlur(float sigmaX, float sigmaY, SKShaderTileMode tileMode, SKImageFilter? input, SKRect cropRect)
        {
            var inner = CreateBlur(sigmaX, sigmaY, tileMode, input);
            if (inner == null || cropRect.IsEmpty) return inner;
            var cropped = CreateCrop(cropRect, SKShaderTileMode.Decal, inner);
            inner.Dispose();
            return cropped;
        }

        public static SKImageFilter? CreateDropShadow(float dx, float dy, float sigmaX, float sigmaY, SKColor color)
            => CreateDropShadow(dx, dy, sigmaX, sigmaY, color, null);
        public static SKImageFilter? CreateDropShadow(float dx, float dy, float sigmaX, float sigmaY, SKColor color, SKImageFilter? input)
        {
            void* h = FerroSkiaNative.Api->ImageFilterNewDropShadow(dx, dy, sigmaX, sigmaY, color._color, 0, input != null ? (void*)input._handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateDropShadow(float dx, float dy, float sigmaX, float sigmaY, SKColor color, SKImageFilter? input, SKRect cropRect)
        {
            var inner = CreateDropShadow(dx, dy, sigmaX, sigmaY, color, input);
            if (inner == null || cropRect.IsEmpty) return inner;
            var cropped = CreateCrop(cropRect, SKShaderTileMode.Decal, inner);
            inner.Dispose();
            return cropped;
        }

        public static SKImageFilter? CreateDropShadowOnly(float dx, float dy, float sigmaX, float sigmaY, SKColor color)
            => CreateDropShadowOnly(dx, dy, sigmaX, sigmaY, color, null);
        public static SKImageFilter? CreateDropShadowOnly(float dx, float dy, float sigmaX, float sigmaY, SKColor color, SKImageFilter? input)
        {
            void* h = FerroSkiaNative.Api->ImageFilterNewDropShadow(dx, dy, sigmaX, sigmaY, color._color, 1, input != null ? (void*)input._handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateDropShadowOnly(float dx, float dy, float sigmaX, float sigmaY, SKColor color, SKImageFilter? input, SKRect cropRect)
        {
            var inner = CreateDropShadowOnly(dx, dy, sigmaX, sigmaY, color, input);
            if (inner == null || cropRect.IsEmpty) return inner;
            var cropped = CreateCrop(cropRect, SKShaderTileMode.Decal, inner);
            inner.Dispose();
            return cropped;
        }

        public static SKImageFilter? CreateOffset(float radiusX, float radiusY)
            => CreateOffset(radiusX, radiusY, null);
        public static SKImageFilter? CreateOffset(float radiusX, float radiusY, SKImageFilter? input)
        {
            void* h = FerroSkiaNative.Api->ImageFilterNewOffset(radiusX, radiusY, input != null ? (void*)input._handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateOffset(float radiusX, float radiusY, SKImageFilter? input, SKRect cropRect)
        {
            var inner = CreateOffset(radiusX, radiusY, input);
            if (inner == null || cropRect.IsEmpty) return inner;
            var cropped = CreateCrop(cropRect, SKShaderTileMode.Decal, inner);
            inner.Dispose();
            return cropped;
        }

        public static SKImageFilter? CreateColorFilter(SKColorFilter cf)
            => CreateColorFilter(cf, null);
        public static SKImageFilter? CreateColorFilter(SKColorFilter cf, SKImageFilter? input)
        {
            if (cf is null || cf._handle == IntPtr.Zero) return null;
            void* h = FerroSkiaNative.Api->ImageFilterNewColorFilter((void*)cf._handle, input != null ? (void*)input._handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateColorFilter(SKColorFilter cf, SKImageFilter? input, SKRect cropRect)
        {
            var inner = CreateColorFilter(cf, input);
            if (inner == null || cropRect.IsEmpty) return inner;
            var cropped = CreateCrop(cropRect, SKShaderTileMode.Decal, inner);
            inner.Dispose();
            return cropped;
        }

        public static SKImageFilter? CreateCompose(SKImageFilter outer, SKImageFilter inner)
        {
            if (outer is null || inner is null || outer._handle == IntPtr.Zero || inner._handle == IntPtr.Zero) return null;
            void* h = FerroSkiaNative.Api->ImageFilterNewCompose((void*)outer._handle, (void*)inner._handle);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateCrop(SKRect rect) => CreateCrop(rect, SKShaderTileMode.Decal, null);
        public static SKImageFilter? CreateCrop(SKRect rect, SKShaderTileMode tileMode) => CreateCrop(rect, tileMode, null);
        public static SKImageFilter? CreateCrop(SKRect rect, SKShaderTileMode tileMode, SKImageFilter? input)
        {
            if (!FerroSkiaNative.HasV3) return null;
            var r = ToNativeRect(rect);
            void* h = FerroSkiaNative.Api->ImageFilterNewCrop(&r, (int)tileMode, input != null ? (void*)input._handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateEmpty()
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ImageFilterNewEmpty();
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateDilate(float radiusX, float radiusY) => CreateDilate(radiusX, radiusY, null);
        public static SKImageFilter? CreateDilate(float radiusX, float radiusY, SKImageFilter? input)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ImageFilterNewMorphology(0, radiusX, radiusY, input != null ? (void*)input._handle : null, null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateDilate(float radiusX, float radiusY, SKImageFilter? input, SKRect cropRect)
        {
            if (!FerroSkiaNative.HasV3) return null;
            var r = ToNativeRect(cropRect);
            void* h = FerroSkiaNative.Api->ImageFilterNewMorphology(0, radiusX, radiusY, input != null ? (void*)input._handle : null, &r);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateErode(float radiusX, float radiusY) => CreateErode(radiusX, radiusY, null);
        public static SKImageFilter? CreateErode(float radiusX, float radiusY, SKImageFilter? input)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ImageFilterNewMorphology(1, radiusX, radiusY, input != null ? (void*)input._handle : null, null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateErode(float radiusX, float radiusY, SKImageFilter? input, SKRect cropRect)
        {
            if (!FerroSkiaNative.HasV3) return null;
            var r = ToNativeRect(cropRect);
            void* h = FerroSkiaNative.Api->ImageFilterNewMorphology(1, radiusX, radiusY, input != null ? (void*)input._handle : null, &r);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateBlendMode(SKBlendMode mode, SKImageFilter? background)
            => CreateBlendMode(mode, background, null);
        public static SKImageFilter? CreateBlendMode(SKBlendMode mode, SKImageFilter? background, SKImageFilter? foreground)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ImageFilterNewBlend((int)mode, background != null ? (void*)background._handle : null, foreground != null ? (void*)foreground._handle : null, null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateBlendMode(SKBlendMode mode, SKImageFilter? background, SKImageFilter? foreground, SKRect cropRect)
        {
            if (!FerroSkiaNative.HasV3) return null;
            var r = ToNativeRect(cropRect);
            void* h = FerroSkiaNative.Api->ImageFilterNewBlend((int)mode, background != null ? (void*)background._handle : null, foreground != null ? (void*)foreground._handle : null, &r);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateArithmetic(float k1, float k2, float k3, float k4, bool enforcePMColor, SKImageFilter? background)
            => CreateArithmetic(k1, k2, k3, k4, enforcePMColor, background, null);
        public static SKImageFilter? CreateArithmetic(float k1, float k2, float k3, float k4, bool enforcePMColor, SKImageFilter? background, SKImageFilter? foreground)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ImageFilterNewArithmetic(k1, k2, k3, k4, enforcePMColor ? (byte)1 : (byte)0, background != null ? (void*)background._handle : null, foreground != null ? (void*)foreground._handle : null, null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateArithmetic(float k1, float k2, float k3, float k4, bool enforcePMColor, SKImageFilter? background, SKImageFilter? foreground, SKRect cropRect)
        {
            if (!FerroSkiaNative.HasV3) return null;
            var r = ToNativeRect(cropRect);
            void* h = FerroSkiaNative.Api->ImageFilterNewArithmetic(k1, k2, k3, k4, enforcePMColor ? (byte)1 : (byte)0, background != null ? (void*)background._handle : null, foreground != null ? (void*)foreground._handle : null, &r);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateMerge(SKImageFilter? first, SKImageFilter? second)
            => CreateMerge([first, second]);
        public static SKImageFilter? CreateMerge(SKImageFilter? first, SKImageFilter? second, SKRect cropRect)
            => CreateMerge([first, second], cropRect);
        public static SKImageFilter? CreateMerge(ReadOnlySpan<SKImageFilter?> filters)
            => CreateMergeCore(filters, null);
        public static SKImageFilter? CreateMerge(ReadOnlySpan<SKImageFilter?> filters, SKRect cropRect)
        {
            var r = ToNativeRect(cropRect);
            return CreateMergeCore(filters, &r);
        }
        private static SKImageFilter? CreateMergeCore(ReadOnlySpan<SKImageFilter?> filters, FerroSkiaRectNative* crop)
        {
            if (!FerroSkiaNative.HasV3) return null;
            int n = filters.Length;
            void** ptrs = stackalloc void*[Math.Max(1, n)];
            for (int i = 0; i < n; i++) ptrs[i] = filters[i] != null ? (void*)filters[i]!._handle : null;
            void* h = FerroSkiaNative.Api->ImageFilterNewMerge(ptrs, n, crop);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateMatrixConvolution(SKSizeI kernelSize, ReadOnlySpan<float> kernel, float gain, float bias, SKPointI kernelOffset, SKShaderTileMode tileMode, bool convolveAlpha)
            => CreateMatrixConvolution(kernelSize, kernel, gain, bias, kernelOffset, tileMode, convolveAlpha, null);
        public static SKImageFilter? CreateMatrixConvolution(SKSizeI kernelSize, ReadOnlySpan<float> kernel, float gain, float bias, SKPointI kernelOffset, SKShaderTileMode tileMode, bool convolveAlpha, SKImageFilter? input)
        {
            if (!FerroSkiaNative.HasV3 || kernel.Length < kernelSize.Width * kernelSize.Height) return null;
            fixed (float* kp = kernel)
            {
                void* h = FerroSkiaNative.Api->ImageFilterNewMatrixConvolution(kernelSize.Width, kernelSize.Height, kp, gain, bias, kernelOffset.X, kernelOffset.Y, (int)tileMode, convolveAlpha ? (byte)1 : (byte)0, input != null ? (void*)input._handle : null, null);
                return h != null ? new SKImageFilter((nint)h, true) : null;
            }
        }
        public static SKImageFilter? CreateMatrixConvolution(SKSizeI kernelSize, ReadOnlySpan<float> kernel, float gain, float bias, SKPointI kernelOffset, SKShaderTileMode tileMode, bool convolveAlpha, SKImageFilter? input, SKRect cropRect)
        {
            if (!FerroSkiaNative.HasV3 || kernel.Length < kernelSize.Width * kernelSize.Height) return null;
            var r = ToNativeRect(cropRect);
            fixed (float* kp = kernel)
            {
                void* h = FerroSkiaNative.Api->ImageFilterNewMatrixConvolution(kernelSize.Width, kernelSize.Height, kp, gain, bias, kernelOffset.X, kernelOffset.Y, (int)tileMode, convolveAlpha ? (byte)1 : (byte)0, input != null ? (void*)input._handle : null, &r);
                return h != null ? new SKImageFilter((nint)h, true) : null;
            }
        }

        public static SKImageFilter? CreateTile(SKRect src, SKRect dst) => CreateTile(src, dst, null);
        public static SKImageFilter? CreateTile(SKRect src, SKRect dst, SKImageFilter? input)
        {
            if (!FerroSkiaNative.HasV3) return null;
            var s = ToNativeRect(src); var d = ToNativeRect(dst);
            void* h = FerroSkiaNative.Api->ImageFilterNewTile(&s, &d, input != null ? (void*)input._handle : null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateShader(SKShader shader) => CreateShader(shader, false);
        public static SKImageFilter? CreateShader(SKShader shader, bool dither)
        {
            if (shader is null || shader._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ImageFilterNewShader((void*)shader._handle, dither ? (byte)1 : (byte)0, null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateShader(SKShader shader, bool dither, SKRect cropRect)
        {
            if (shader is null || shader._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            var r = ToNativeRect(cropRect);
            void* h = FerroSkiaNative.Api->ImageFilterNewShader((void*)shader._handle, dither ? (byte)1 : (byte)0, &r);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateImage(SKImage image) => CreateImage(image, SKSamplingOptions.Default);
        public static SKImageFilter? CreateImage(SKImage image, SKSamplingOptions sampling)
        {
            if (image is null || image._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            var samp = sampling.ToNative();
            void* h = FerroSkiaNative.Api->ImageFilterNewImage((void*)image._handle, null, null, &samp);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateImage(SKImage image, SKRect src, SKRect dst, SKSamplingOptions sampling)
        {
            if (image is null || image._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            var s = ToNativeRect(src); var d = ToNativeRect(dst); var samp = sampling.ToNative();
            void* h = FerroSkiaNative.Api->ImageFilterNewImage((void*)image._handle, &s, &d, &samp);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateImage(SKImage image, SKRect src, SKRect dst, SKFilterQuality filterQuality)
            => CreateImage(image, src, dst, SKSamplingOptions.FromFilterQuality(filterQuality));

        public static SKImageFilter? CreatePicture(SKPicture picture)
        {
            if (picture is null || picture._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ImageFilterNewPicture((void*)picture._handle, null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreatePicture(SKPicture picture, SKRect cropRect)
        {
            if (picture is null || picture._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            var r = ToNativeRect(cropRect);
            void* h = FerroSkiaNative.Api->ImageFilterNewPicture((void*)picture._handle, &r);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreateDisplacementMapEffect(SKColorChannel xChannelSelector, SKColorChannel yChannelSelector, float scale, SKImageFilter? displacement)
            => CreateDisplacementMapEffect(xChannelSelector, yChannelSelector, scale, displacement, null);
        public static SKImageFilter? CreateDisplacementMapEffect(SKColorChannel xChannelSelector, SKColorChannel yChannelSelector, float scale, SKImageFilter? displacement, SKImageFilter? input)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ImageFilterNewDisplacement((int)xChannelSelector, (int)yChannelSelector, scale, displacement != null ? (void*)displacement._handle : null, input != null ? (void*)input._handle : null, null);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }
        public static SKImageFilter? CreateDisplacementMapEffect(SKColorChannel xChannelSelector, SKColorChannel yChannelSelector, float scale, SKImageFilter? displacement, SKImageFilter? input, SKRect cropRect)
        {
            if (!FerroSkiaNative.HasV3) return null;
            var r = ToNativeRect(cropRect);
            void* h = FerroSkiaNative.Api->ImageFilterNewDisplacement((int)xChannelSelector, (int)yChannelSelector, scale, displacement != null ? (void*)displacement._handle : null, input != null ? (void*)input._handle : null, &r);
            return h != null ? new SKImageFilter((nint)h, true) : null;
        }

        public static SKImageFilter? CreatePaint(SKPaint paint)
            => paint is null ? null : CreateShader(paint.Shader ?? SKShader.CreateColor(paint.Color), paint.IsDither);
        public static SKImageFilter? CreatePaint(SKPaint paint, SKRect cropRect)
            => paint is null ? null : CreateShader(paint.Shader ?? SKShader.CreateColor(paint.Color), paint.IsDither, cropRect);

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->ImageFilterDestroy((void*)_handle);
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

        public static SKMaskFilter? CreateShader(SKShader shader)
        {
            if (shader is null || shader._handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->MaskFilterNewShader((void*)shader._handle);
            return h != null ? new SKMaskFilter((nint)h, true) : null;
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->MaskFilterDestroy((void*)_handle);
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

        public static SKPathEffect? CreateTrim(float start, float stop) => CreateTrim(start, stop, SKTrimPathEffectMode.Normal);
        public static SKPathEffect? CreateTrim(float start, float stop, SKTrimPathEffectMode mode)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->PathEffectNewTrim(start, stop, (byte)mode);
            return h != null ? new SKPathEffect((nint)h, true) : null;
        }

        public static SKPathEffect? Create1DPath(SKPath path, float advance, float phase, SKPath1DPathEffectStyle style)
        {
            if (path is null || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->PathEffectNew1DPath(path.SyncNativeHandle(), advance, phase, (int)style);
            return h != null ? new SKPathEffect((nint)h, true) : null;
        }

        public static SKPathEffect? Create2DLine(float width, SKMatrix matrix)
        {
            if (!FerroSkiaNative.HasV3) return null;
            Span<float> m = stackalloc float[9]; matrix.CopyTo(m);
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->PathEffectNew2DLine(width, mp);
                return h != null ? new SKPathEffect((nint)h, true) : null;
            }
        }

        public static SKPathEffect? Create2DPath(SKMatrix matrix, SKPath path)
        {
            if (path is null || !FerroSkiaNative.HasV3) return null;
            Span<float> m = stackalloc float[9]; matrix.CopyTo(m);
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->PathEffectNew2DPath(mp, path.SyncNativeHandle());
                return h != null ? new SKPathEffect((nint)h, true) : null;
            }
        }

        public static SKPathEffect? CreateCompose(SKPathEffect outer, SKPathEffect inner)
        {
            if (outer is null || inner is null || outer._handle == IntPtr.Zero || inner._handle == IntPtr.Zero) return null;
            void* h = FerroSkiaNative.Api->PathEffectNewCompose((void*)outer._handle, (void*)inner._handle);
            return h != null ? new SKPathEffect((nint)h, true) : null;
        }

        public static SKPathEffect? CreateSum(SKPathEffect first, SKPathEffect second)
        {
            if (first is null || second is null || first._handle == IntPtr.Zero || second._handle == IntPtr.Zero) return null;
            void* h = FerroSkiaNative.Api->PathEffectNewSum((void*)first._handle, (void*)second._handle);
            return h != null ? new SKPathEffect((nint)h, true) : null;
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->PathEffectDestroy((void*)_handle);
        }
    }
}
