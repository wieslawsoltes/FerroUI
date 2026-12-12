#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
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
            if (style != null) _style = style;
        }

        public static SKTypeface Default => s_default ??= CreateDefault();

        public static SKTypeface CreateDefault()
        {
            void* h = FerroSkiaNative.Api->TypefaceDefault();
            return new SKTypeface((nint)h, true) { IgnorePublicDispose = false };
        }

        public static SKTypeface FromFamilyName(string familyName, int weight, int width, SKFontStyleSlant slant)
        {
            byte[] utf8 = string.IsNullOrEmpty(familyName) ? Array.Empty<byte>() : Encoding.UTF8.GetBytes(familyName);
            fixed (byte* p = utf8)
            {
                void* h = FerroSkiaNative.Api->TypefaceFromFamilyName(p, utf8.Length, weight, width, (int)slant);
                return new SKTypeface((nint)h, true, new SKFontStyle(weight, width, slant));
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
            if (!File.Exists(path)) return null;
            using var data = SKData.Create(path);
            return FromData(data, index);
        }

        public static SKTypeface? FromStream(Stream stream, int index = 0)
        {
            if (stream is null) return null;
            using var data = SKData.Create(stream);
            return FromData(data, index);
        }

        public string FamilyName
        {
            get
            {
                if (Handle == IntPtr.Zero) return string.Empty;
                int len = FerroSkiaNative.Api->TypefaceFamilyName((void*)Handle, null, 0);
                if (len <= 0) return string.Empty;
                byte[] buf = new byte[len];
                fixed (byte* bp = buf) FerroSkiaNative.Api->TypefaceFamilyName((void*)Handle, bp, len);
                return Encoding.UTF8.GetString(buf);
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
            if (Handle == IntPtr.Zero)
            {
                Handle = (nint)FerroSkiaNative.Api->FontNew(_typeface != null ? (void*)_typeface.Handle : null, _size, _scaleX, _skewX);
                _dirty = true;
            }
            if (_dirty)
            {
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
                _typeface = value;
                if (Handle != IntPtr.Zero) FerroSkiaNative.Api->FontDestroy((void*)Handle);
                Handle = (nint)FerroSkiaNative.Api->FontNew(value != null ? (void*)value.Handle : null, _size, _scaleX, _skewX);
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

        public float MeasureText(ReadOnlySpan<char> text, out SKRect bounds, SKPaint? paint = null)
        {
            bounds = SKRect.Empty;
            if (text.IsEmpty) return 0f;
            byte[] utf8 = Encoding.UTF8.GetBytes(text.ToString());
            void* p = paint != null ? paint.EnsureNativePaintSynced() : null;
            FerroSkiaRectNative b;
            fixed (byte* bp = utf8)
            {
                float adv = FerroSkiaNative.Api->FontMeasureText(EnsureNativeSynced(), bp, utf8.Length, p, &b);
                bounds = new SKRect(b.Left, b.Top, b.Right, b.Bottom);
                return adv;
            }
        }
        public float MeasureText(string text, out SKRect bounds, SKPaint? paint = null) => MeasureText(text.AsSpan(), out bounds, paint);
        public float MeasureText(ReadOnlySpan<char> text, SKPaint? paint = null) => MeasureText(text, out _, paint);
        public float MeasureText(string text, SKPaint? paint = null) => MeasureText(text.AsSpan(), out _, paint);

        public int CountGlyphs(ReadOnlySpan<char> text)
        {
            if (text.IsEmpty) return 0;
            byte[] utf8 = Encoding.UTF8.GetBytes(text.ToString());
            fixed (byte* bp = utf8) return FerroSkiaNative.Api->FontGetGlyphs(EnsureNativeSynced(), bp, utf8.Length, null, 0);
        }
        public int CountGlyphs(string text) => CountGlyphs(text.AsSpan());

        public ushort[] GetGlyphs(ReadOnlySpan<char> text)
        {
            if (text.IsEmpty) return Array.Empty<ushort>();
            byte[] utf8 = Encoding.UTF8.GetBytes(text.ToString());
            fixed (byte* bp = utf8)
            {
                int n = FerroSkiaNative.Api->FontGetGlyphs(EnsureNativeSynced(), bp, utf8.Length, null, 0);
                if (n <= 0) return Array.Empty<ushort>();
                var res = new ushort[n];
                fixed (ushort* gp = res) FerroSkiaNative.Api->FontGetGlyphs(EnsureNativeSynced(), bp, utf8.Length, gp, n);
                return res;
            }
        }
        public ushort[] GetGlyphs(string text) => GetGlyphs(text.AsSpan());

        public float[] GetGlyphWidths(ReadOnlySpan<ushort> glyphs, SKPaint? paint = null)
        {
            if (glyphs.IsEmpty) return Array.Empty<float>();
            var widths = new float[glyphs.Length];
            void* p = paint != null ? paint.EnsureNativePaintSynced() : null;
            fixed (ushort* gp = glyphs)
            fixed (float* wp = widths)
                FerroSkiaNative.Api->FontGetGlyphWidths(EnsureNativeSynced(), gp, glyphs.Length, wp, p);
            return widths;
        }
        public float[] GetGlyphWidths(string text, SKPaint? paint = null) => GetGlyphWidths(GetGlyphs(text), paint);
        public float[] GetGlyphWidths(ReadOnlySpan<char> text, SKPaint? paint = null) => GetGlyphWidths(GetGlyphs(text), paint);

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->FontDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKFontManager
    {
        private static SKFontManager? s_default;
        public static SKFontManager Default => s_default ??= new SKFontManager() { IgnorePublicDispose = true };
        public static SKFontManager CreateDefault() => Default;

        public int FontFamilyCount => FerroSkiaNative.Api->FontMgrFamilyCount();

        public string GetFamilyName(int index)
        {
            int len = FerroSkiaNative.Api->FontMgrFamilyName(index, null, 0);
            if (len <= 0) return string.Empty;
            byte[] buf = new byte[len];
            fixed (byte* bp = buf) FerroSkiaNative.Api->FontMgrFamilyName(index, bp, len);
            return Encoding.UTF8.GetString(buf);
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
            byte[] utf8 = Encoding.UTF8.GetBytes(text.ToString());
            fixed (byte* bp = utf8)
            {
                void* h = FerroSkiaNative.Api->TextBlobCreate(bp, utf8.Length, font.EnsureNativeSynced());
                return h != null ? new SKTextBlob((nint)h, true) : null;
            }
        }
        public static SKTextBlob? Create(string text, SKFont font, SKPoint origin = default) => Create(text.AsSpan(), font, origin);

        public static SKTextBlob? CreatePositioned(ReadOnlySpan<char> text, SKFont font, ReadOnlySpan<SKPoint> positions)
        {
            if (text.IsEmpty || font is null || positions.IsEmpty) return null;
            byte[] utf8 = Encoding.UTF8.GetBytes(text.ToString());
            var floats = MemoryMarshal.Cast<SKPoint, float>(positions);
            fixed (byte* bp = utf8)
            fixed (float* fp = floats)
            {
                void* h = FerroSkiaNative.Api->TextBlobCreatePositioned(bp, utf8.Length, font.EnsureNativeSynced(), fp, positions.Length);
                return h != null ? new SKTextBlob((nint)h, true) : null;
            }
        }
        public static SKTextBlob? CreatePositioned(string text, SKFont font, ReadOnlySpan<SKPoint> positions) => CreatePositioned(text.AsSpan(), font, positions);

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero) FerroSkiaNative.Api->TextBlobDestroy((void*)Handle);
        }
    }
}
