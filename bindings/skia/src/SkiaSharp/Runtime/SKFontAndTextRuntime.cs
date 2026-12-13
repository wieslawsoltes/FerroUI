#nullable enable
using System;
using System.Buffers;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using FerroUI.SkiaSharp.Interop;

namespace SkiaSharp
{
    public partial class SKFontStyle
    {
        public static SKFontStyle Normal { get; } = new(SKFontStyleWeight.Normal, SKFontStyleWidth.Normal, SKFontStyleSlant.Upright);
        public static SKFontStyle Bold { get; } = new(SKFontStyleWeight.Bold, SKFontStyleWidth.Normal, SKFontStyleSlant.Upright);
        public static SKFontStyle Italic { get; } = new(SKFontStyleWeight.Normal, SKFontStyleWidth.Normal, SKFontStyleSlant.Italic);
        public static SKFontStyle BoldItalic { get; } = new(SKFontStyleWeight.Bold, SKFontStyleWidth.Normal, SKFontStyleSlant.Italic);

        private readonly int _weight;
        private readonly int _width;
        private readonly SKFontStyleSlant _slant;

        public SKFontStyle() : this(400, 5, SKFontStyleSlant.Upright) { }
        public SKFontStyle(SKFontStyleWeight weight, SKFontStyleWidth width, SKFontStyleSlant slant) : this((int)weight, (int)width, slant) { }
        public SKFontStyle(int weight, int width, SKFontStyleSlant slant)
        {
            _weight = weight; _width = width; _slant = slant;
            // Pure managed value holder — no native handle to finalize.
            GC.SuppressFinalize(this);
        }

        public int Weight => _weight;
        public int Width => _width;
        public SKFontStyleSlant Slant => _slant;
    }

    public unsafe partial class SKTypeface
    {
        private static SKTypeface? s_default;
        private readonly SKFontStyle _style = SKFontStyle.Normal;

        internal SKTypeface(nint handle, bool owns, SKFontStyle? style = null) : base(handle, owns)
        {
            if (style != null)
            {
                _style = style;
            }
            else if (handle != IntPtr.Zero && FerroSkiaNative.HasV2)
            {
                int weight = 400, width = 5, slant = 0;
                if (FerroSkiaNative.Api->TypefaceGetStyle((void*)handle, &weight, &width, &slant) != 0)
                    _style = new SKFontStyle(weight, width, (SKFontStyleSlant)slant);
            }
        }

        public static SKTypeface Default
        {
            get
            {
                var existing = Volatile.Read(ref s_default);
                if (existing != null) return existing;
                var created = CreateDefault();
                created.IgnorePublicDispose = true;
                var prev = Interlocked.CompareExchange(ref s_default, created, null);
                if (prev != null)
                {
                    created.DisposeInternal();
                    return prev;
                }
                return created;
            }
        }

        public static SKTypeface CreateDefault()
        {
            void* h = FerroSkiaNative.Api->TypefaceDefault();
            return new SKTypeface((nint)h, true) { IgnorePublicDispose = false };
        }

        public static SKTypeface FromFamilyName(string familyName, int weight, int width, SKFontStyleSlant slant)
        {
            if (string.IsNullOrEmpty(familyName))
            {
                void* h0 = FerroSkiaNative.Api->TypefaceFromFamilyName(null, 0, weight, width, (int)slant);
                return h0 != null ? new SKTypeface((nint)h0, true) : CreateDefault();
            }
            int maxBytes = Encoding.UTF8.GetMaxByteCount(familyName.Length);
            byte[]? rented = null;
            Span<byte> buf = maxBytes <= 256
                ? stackalloc byte[256]
                : (rented = ArrayPool<byte>.Shared.Rent(maxBytes));
            try
            {
                int n = Encoding.UTF8.GetBytes(familyName, buf);
                fixed (byte* p = buf)
                {
                    void* h = FerroSkiaNative.Api->TypefaceFromFamilyName(p, n, weight, width, (int)slant);
                    return h != null ? new SKTypeface((nint)h, true) : null!;
                }
            }
            finally
            {
                if (rented != null) ArrayPool<byte>.Shared.Return(rented);
            }
        }
        public static SKTypeface FromFamilyName(string familyName) => FromFamilyName(familyName, 400, 5, SKFontStyleSlant.Upright);
        public static SKTypeface FromFamilyName(string familyName, SKFontStyle style)
            => FromFamilyName(familyName, style?.Weight ?? 400, style?.Width ?? 5, style?.Slant ?? SKFontStyleSlant.Upright);
        public static SKTypeface FromFamilyName(string familyName, SKFontStyleWeight weight, SKFontStyleWidth width, SKFontStyleSlant slant)
            => FromFamilyName(familyName, (int)weight, (int)width, slant);

        public static SKTypeface? FromData(SKData data, int index = 0)
        {
            if (data is null || data.IsEmpty) return null;
            void* h = FerroSkiaNative.Api->TypefaceFromData((byte*)data.Data, (nuint)data.Size, index);
            return h != null ? new SKTypeface((nint)h, true) : null;
        }

        public static SKTypeface? FromFile(string path, int index = 0)
        {
            if (string.IsNullOrEmpty(path) || !File.Exists(path)) return null;
            using var data = SKData.Create(path);
            return data != null ? FromData(data, index) : null;
        }

        public static SKTypeface? FromStream(Stream stream, int index = 0)
        {
            if (stream is null) return null;
            using var data = SKData.Create(stream);
            return data != null ? FromData(data, index) : null;
        }

        public string FamilyName
        {
            get
            {
                if (Handle == IntPtr.Zero) return string.Empty;
                int len = FerroSkiaNative.Api->TypefaceFamilyName((void*)Handle, null, 0);
                if (len <= 0) return string.Empty;
                byte[]? rented = null;
                Span<byte> buf = len <= 256 ? stackalloc byte[len] : (rented = ArrayPool<byte>.Shared.Rent(len));
                try
                {
                    fixed (byte* bp = buf) FerroSkiaNative.Api->TypefaceFamilyName((void*)Handle, bp, len);
                    return Encoding.UTF8.GetString(buf[..len]);
                }
                finally
                {
                    if (rented != null) ArrayPool<byte>.Shared.Return(rented);
                }
            }
        }

        public SKFontStyle FontStyle => _style;
        public int FontWeight => _style.Weight;
        public int FontWidth => _style.Width;
        public SKFontStyleSlant FontSlant => _style.Slant;
        public bool IsBold => _style.Weight >= (int)SKFontStyleWeight.SemiBold;
        public bool IsItalic => _style.Slant != SKFontStyleSlant.Upright;
        public int GlyphCount => Handle != IntPtr.Zero ? FerroSkiaNative.Api->TypefaceGlyphCount((void*)Handle) : 0;
        public int UnitsPerEm => Handle != IntPtr.Zero ? FerroSkiaNative.Api->TypefaceUnitsPerEm((void*)Handle) : 0;
        public ushort GetGlyph(int codepoint) => Handle != IntPtr.Zero ? FerroSkiaNative.Api->TypefaceGetGlyph((void*)Handle, (uint)codepoint) : (ushort)0;
        public bool ContainsGlyph(int codepoint) => GetGlyph(codepoint) != 0;

        public SKFont ToFont() => new(this);
        public SKFont ToFont(float size, float scaleX = 1f, float skewX = 0f) => new(this, size, scaleX, skewX);

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->TypefaceDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKFont
    {
        private SKTypeface? _typeface;
        private float _size = 12f;
        private float _scaleX = 1f;
        private float _skewX;
        private SKFontEdging _edging = SKFontEdging.Antialias;
        private SKFontHinting _hinting = SKFontHinting.Normal;
        private bool _subpixel = true;
        private bool _embolden;
        private bool _linearMetrics;
        private bool _dirty = true;

        public SKFont() : this(SKTypeface.Default, 12f, 1f, 0f) { }

        public SKFont(SKTypeface? typeface, float size = 12f, float scaleX = 1f, float skewX = 0f)
        {
            _typeface = typeface ?? SKTypeface.Default;
            _size = size; _scaleX = scaleX; _skewX = skewX;
            Handle = (nint)FerroSkiaNative.Api->FontNew(_typeface != null ? (void*)_typeface.Handle : null, size, scaleX, skewX);
            _dirty = false;
        }

        internal void* EnsureNativeSynced()
        {
            ThrowIfDisposed();
            if (Handle == IntPtr.Zero)
            {
                AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->FontNew(_typeface != null ? (void*)_typeface.Handle : null, _size, _scaleX, _skewX));
                _dirty = true;
            }
            if (_dirty)
            {
                FerroSkiaRing.FlushCurrentIfNativeRefs();
                FerroSkiaNative.Api->FontSetProps(
                    (void*)Handle, _size, _scaleX, _skewX, (int)_edging, (int)_hinting,
                    _subpixel ? (byte)1 : (byte)0, _embolden ? (byte)1 : (byte)0, _linearMetrics ? (byte)1 : (byte)0);
                _dirty = false;
            }
            return (void*)Handle;
        }

        public SKTypeface? Typeface
        {
            get => _typeface;
            set
            {
                ThrowIfDisposed();
                _typeface = value;
                if (Handle != IntPtr.Zero)
                {
                    FerroSkiaRing.FlushCurrentIfNativeRefs();
                    var old = Handle;
                    Handle = IntPtr.Zero;
                    FerroSkiaNative.Api->FontDestroy((void*)old);
                }
                AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->FontNew(value != null ? (void*)value.Handle : null, _size, _scaleX, _skewX));
                _dirty = true;
            }
        }
        public float Size { get => _size; set { if (_size != value) { _size = value; _dirty = true; } } }
        public float ScaleX { get => _scaleX; set { if (_scaleX != value) { _scaleX = value; _dirty = true; } } }
        public float SkewX { get => _skewX; set { if (_skewX != value) { _skewX = value; _dirty = true; } } }
        public SKFontEdging Edging { get => _edging; set { if (_edging != value) { _edging = value; _dirty = true; } } }
        public SKFontHinting Hinting { get => _hinting; set { if (_hinting != value) { _hinting = value; _dirty = true; } } }
        public bool Subpixel { get => _subpixel; set { if (_subpixel != value) { _subpixel = value; _dirty = true; } } }
        public bool Embolden { get => _embolden; set { if (_embolden != value) { _embolden = value; _dirty = true; } } }
        public bool LinearMetrics { get => _linearMetrics; set { if (_linearMetrics != value) { _linearMetrics = value; _dirty = true; } } }

        public float Spacing => GetFontMetrics(out _);
        public SKFontMetrics Metrics { get { GetFontMetrics(out var m); return m; } }

        public float GetFontMetrics(out SKFontMetrics metrics)
        {
            FerroSkiaFontMetricsNative fm;
            float sp = FerroSkiaNative.Api->FontGetMetrics(EnsureNativeSynced(), &fm);
            metrics = SKFontMetrics.FromNative(in fm);
            return sp;
        }

        private static void* ResolvePaintForMeasure(SKPaint? paint)
            => paint != null && (paint.HasNativeEffects || paint.Style != SKPaintStyle.Fill)
                ? paint.EnsureNativePaintSynced()
                : null;

        public float MeasureText(ReadOnlySpan<char> text, out SKRect bounds, SKPaint? paint = null)
        {
            bounds = SKRect.Empty;
            if (text.IsEmpty) return 0f;
            int maxBytes = Encoding.UTF8.GetMaxByteCount(text.Length);
            byte[]? rented = null;
            Span<byte> utf8 = maxBytes <= 512 ? stackalloc byte[512] : (rented = ArrayPool<byte>.Shared.Rent(maxBytes));
            try
            {
                int n = Encoding.UTF8.GetBytes(text, utf8);
                void* p = ResolvePaintForMeasure(paint);
                FerroSkiaRectNative b;
                fixed (byte* bp = utf8)
                {
                    float adv = FerroSkiaNative.Api->FontMeasureText(EnsureNativeSynced(), bp, n, p, &b);
                    bounds = new SKRect(b.Left, b.Top, b.Right, b.Bottom);
                    return adv;
                }
            }
            finally
            {
                if (rented != null) ArrayPool<byte>.Shared.Return(rented);
            }
        }
        public float MeasureText(string text, out SKRect bounds, SKPaint? paint = null)
            => text is null ? (bounds = SKRect.Empty, 0f).Item2 : MeasureText(text.AsSpan(), out bounds, paint);
        public float MeasureText(ReadOnlySpan<char> text, SKPaint? paint = null) => MeasureText(text, out _, paint);
        public float MeasureText(string text, SKPaint? paint = null) => text is null ? 0f : MeasureText(text.AsSpan(), out _, paint);

        public int CountGlyphs(ReadOnlySpan<char> text)
        {
            if (text.IsEmpty) return 0;
            int maxBytes = Encoding.UTF8.GetMaxByteCount(text.Length);
            byte[]? rented = null;
            Span<byte> utf8 = maxBytes <= 512 ? stackalloc byte[512] : (rented = ArrayPool<byte>.Shared.Rent(maxBytes));
            try
            {
                int n = Encoding.UTF8.GetBytes(text, utf8);
                fixed (byte* bp = utf8) return FerroSkiaNative.Api->FontGetGlyphs(EnsureNativeSynced(), bp, n, null, 0);
            }
            finally
            {
                if (rented != null) ArrayPool<byte>.Shared.Return(rented);
            }
        }
        public int CountGlyphs(string text) => text is null ? 0 : CountGlyphs(text.AsSpan());

        public ushort[] GetGlyphs(ReadOnlySpan<char> text)
        {
            if (text.IsEmpty) return Array.Empty<ushort>();
            int maxBytes = Encoding.UTF8.GetMaxByteCount(text.Length);
            byte[]? rented = null;
            Span<byte> utf8 = maxBytes <= 512 ? stackalloc byte[512] : (rented = ArrayPool<byte>.Shared.Rent(maxBytes));
            try
            {
                int byteLen = Encoding.UTF8.GetBytes(text, utf8);
                fixed (byte* bp = utf8)
                {
                    int n = FerroSkiaNative.Api->FontGetGlyphs(EnsureNativeSynced(), bp, byteLen, null, 0);
                    if (n <= 0) return Array.Empty<ushort>();
                    var res = new ushort[n];
                    fixed (ushort* gp = res) FerroSkiaNative.Api->FontGetGlyphs(EnsureNativeSynced(), bp, byteLen, gp, n);
                    return res;
                }
            }
            finally
            {
                if (rented != null) ArrayPool<byte>.Shared.Return(rented);
            }
        }
        public ushort[] GetGlyphs(string text) => text is null ? Array.Empty<ushort>() : GetGlyphs(text.AsSpan());

        public float[] GetGlyphWidths(ReadOnlySpan<ushort> glyphs, SKPaint? paint = null)
        {
            if (glyphs.IsEmpty) return Array.Empty<float>();
            var widths = new float[glyphs.Length];
            void* p = ResolvePaintForMeasure(paint);
            fixed (ushort* gp = glyphs)
            fixed (float* wp = widths)
                FerroSkiaNative.Api->FontGetGlyphWidths(EnsureNativeSynced(), gp, glyphs.Length, wp, p);
            return widths;
        }
        public float[] GetGlyphWidths(string text, SKPaint? paint = null) => GetGlyphWidths(GetGlyphs(text), paint);
        public float[] GetGlyphWidths(ReadOnlySpan<char> text, SKPaint? paint = null) => GetGlyphWidths(GetGlyphs(text), paint);

        public void GetGlyphPositions(ReadOnlySpan<ushort> glyphs, Span<SKPoint> positions, SKPoint origin = default)
        {
            if (glyphs.IsEmpty || positions.IsEmpty) return;
            int n = Math.Min(glyphs.Length, positions.Length);
            if (FerroSkiaNative.HasV2)
            {
                var xy = MemoryMarshal.Cast<SKPoint, float>(positions[..n]);
                fixed (ushort* gp = glyphs)
                fixed (float* pp = xy)
                    FerroSkiaNative.Api->FontGetGlyphPositions(EnsureNativeSynced(), gp, n, pp, origin.X, origin.Y);
                return;
            }
            var widths = GetGlyphWidths(glyphs[..n]);
            float x = origin.X;
            for (int i = 0; i < n; i++)
            {
                positions[i] = new SKPoint(x, origin.Y);
                x += widths[i];
            }
        }
        public SKPoint[] GetGlyphPositions(ReadOnlySpan<ushort> glyphs, SKPoint origin = default)
        {
            if (glyphs.IsEmpty) return Array.Empty<SKPoint>();
            var res = new SKPoint[glyphs.Length];
            GetGlyphPositions(glyphs, res, origin);
            return res;
        }
        public SKPoint[] GetGlyphPositions(ReadOnlySpan<char> text, SKPoint origin = default) => GetGlyphPositions(GetGlyphs(text), origin);
        public SKPoint[] GetGlyphPositions(string text, SKPoint origin = default) => text is null ? Array.Empty<SKPoint>() : GetGlyphPositions(text.AsSpan(), origin);
        public void GetGlyphPositions(ReadOnlySpan<char> text, Span<SKPoint> offsets, SKPoint origin = default) => GetGlyphPositions(GetGlyphs(text), offsets, origin);
        public void GetGlyphPositions(string text, Span<SKPoint> offsets, SKPoint origin = default) { if (text != null) GetGlyphPositions(text.AsSpan(), offsets, origin); }

        public int BreakText(ReadOnlySpan<char> text, float maxWidth, out float measuredWidth, SKPaint? paint = null)
        {
            measuredWidth = 0f;
            if (text.IsEmpty || maxWidth <= 0f) return 0;
            var glyphs = GetGlyphs(text);
            if (glyphs.Length == 0) return 0;
            var widths = GetGlyphWidths(glyphs, paint);
            float acc = 0f;
            int fittedGlyphs = 0;
            for (int i = 0; i < widths.Length; i++)
            {
                if (acc + widths[i] > maxWidth) break;
                acc += widths[i];
                fittedGlyphs++;
            }
            measuredWidth = acc;
            // Map fitted codepoint/glyph count back to UTF-16 char index safely (handling surrogate pairs).
            int charIdx = 0, cpCount = 0;
            while (charIdx < text.Length && cpCount < fittedGlyphs)
            {
                charIdx += charIdx + 1 < text.Length && char.IsSurrogatePair(text[charIdx], text[charIdx + 1]) ? 2 : 1;
                cpCount++;
            }
            return charIdx;
        }
        public int BreakText(ReadOnlySpan<char> text, float maxWidth, SKPaint? paint = null) => BreakText(text, maxWidth, out _, paint);
        public int BreakText(string text, float maxWidth, out float measuredWidth, SKPaint? paint = null)
            => text is null ? (measuredWidth = 0f, 0).Item2 : BreakText(text.AsSpan(), maxWidth, out measuredWidth, paint);
        public int BreakText(string text, float maxWidth, SKPaint? paint = null) => BreakText(text, maxWidth, out _, paint);

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->FontDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKFontManager
    {
        private static SKFontManager? s_default;
        public static SKFontManager Default
        {
            get
            {
                var existing = Volatile.Read(ref s_default);
                if (existing != null) return existing;
                var created = new SKFontManager() { IgnorePublicDispose = true };
                var prev = Interlocked.CompareExchange(ref s_default, created, null);
                if (prev != null)
                {
                    created.DisposeInternal();
                    return prev;
                }
                return created;
            }
        }
        public static SKFontManager CreateDefault() => Default;

        public int FontFamilyCount => FerroSkiaNative.Api->FontMgrFamilyCount();

        public string GetFamilyName(int index)
        {
            int len = FerroSkiaNative.Api->FontMgrFamilyName(index, null, 0);
            if (len <= 0) return string.Empty;
            byte[]? rented = null;
            Span<byte> buf = len <= 256 ? stackalloc byte[len] : (rented = ArrayPool<byte>.Shared.Rent(len));
            try
            {
                fixed (byte* bp = buf) FerroSkiaNative.Api->FontMgrFamilyName(index, bp, len);
                return Encoding.UTF8.GetString(buf[..len]);
            }
            finally
            {
                if (rented != null) ArrayPool<byte>.Shared.Return(rented);
            }
        }

        public string[] GetFontFamilies()
        {
            int n = FontFamilyCount;
            var res = new string[n];
            for (int i = 0; i < n; i++) res[i] = GetFamilyName(i);
            return res;
        }
        public IEnumerable<string> FontFamilies => GetFontFamilies();

        public SKTypeface MatchFamily(string familyName) => SKTypeface.FromFamilyName(familyName);
        public SKTypeface MatchFamily(string familyName, SKFontStyle style) => SKTypeface.FromFamilyName(familyName, style);
        public SKTypeface? CreateTypeface(string path, int index = 0) => SKTypeface.FromFile(path, index);
        public SKTypeface? CreateTypeface(Stream stream, int index = 0) => SKTypeface.FromStream(stream, index);
        public SKTypeface? CreateTypeface(SKData data, int index = 0) => SKTypeface.FromData(data, index);
    }

    public unsafe partial class SKTextBlob
    {
        internal SKTextBlob(nint handle, bool owns) : base(handle, owns) { }

        public SKRect Bounds
        {
            get
            {
                if (Handle == IntPtr.Zero) return SKRect.Empty;
                FerroSkiaRectNative r;
                FerroSkiaNative.Api->TextBlobBounds((void*)Handle, &r);
                return new SKRect(r.Left, r.Top, r.Right, r.Bottom);
            }
        }

        public static SKTextBlob? Create(ReadOnlySpan<char> text, SKFont font, SKPoint origin = default)
        {
            if (text.IsEmpty || font is null) return null;
            if (!origin.IsEmpty)
            {
                var positions = font.GetGlyphPositions(text, origin);
                if (positions.Length > 0)
                    return CreatePositioned(text, font, positions);
            }
            int maxBytes = Encoding.UTF8.GetMaxByteCount(text.Length);
            byte[]? rented = null;
            Span<byte> utf8 = maxBytes <= 512 ? stackalloc byte[512] : (rented = ArrayPool<byte>.Shared.Rent(maxBytes));
            try
            {
                int n = Encoding.UTF8.GetBytes(text, utf8);
                fixed (byte* bp = utf8)
                {
                    void* h = FerroSkiaNative.Api->TextBlobCreate(bp, n, font.EnsureNativeSynced());
                    return h != null ? new SKTextBlob((nint)h, true) : null;
                }
            }
            finally
            {
                if (rented != null) ArrayPool<byte>.Shared.Return(rented);
            }
        }
        public static SKTextBlob? Create(string text, SKFont font, SKPoint origin = default)
            => text is null ? null : Create(text.AsSpan(), font, origin);

        public static SKTextBlob? CreatePositioned(ReadOnlySpan<char> text, SKFont font, ReadOnlySpan<SKPoint> positions)
        {
            if (text.IsEmpty || font is null || positions.IsEmpty) return null;
            int maxBytes = Encoding.UTF8.GetMaxByteCount(text.Length);
            byte[]? rented = null;
            Span<byte> utf8 = maxBytes <= 512 ? stackalloc byte[512] : (rented = ArrayPool<byte>.Shared.Rent(maxBytes));
            try
            {
                int n = Encoding.UTF8.GetBytes(text, utf8);
                var floats = MemoryMarshal.Cast<SKPoint, float>(positions);
                fixed (byte* bp = utf8)
                fixed (float* fp = floats)
                {
                    void* h = FerroSkiaNative.Api->TextBlobCreatePositioned(bp, n, font.EnsureNativeSynced(), fp, positions.Length);
                    return h != null ? new SKTextBlob((nint)h, true) : null;
                }
            }
            finally
            {
                if (rented != null) ArrayPool<byte>.Shared.Return(rented);
            }
        }
        public static SKTextBlob? CreatePositioned(string text, SKFont font, ReadOnlySpan<SKPoint> positions)
            => text is null ? null : CreatePositioned(text.AsSpan(), font, positions);

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->TextBlobDestroy((void*)Handle);
        }
    }
}
