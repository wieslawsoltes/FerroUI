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
        public bool IsFixedPitch => _handle != IntPtr.Zero && FerroSkiaNative.HasV3 && FerroSkiaNative.Api->TypefaceIsFixedPitch((void*)_handle) != 0;
        public int GlyphCount => _handle != IntPtr.Zero ? FerroSkiaNative.Api->TypefaceGlyphCount((void*)_handle) : 0;
        public int UnitsPerEm => _handle != IntPtr.Zero ? FerroSkiaNative.Api->TypefaceUnitsPerEm((void*)_handle) : 0;
        public ushort GetGlyph(int codepoint) => _handle != IntPtr.Zero ? FerroSkiaNative.Api->TypefaceGetGlyph((void*)_handle, (uint)codepoint) : (ushort)0;
        public bool ContainsGlyph(int codepoint) => GetGlyph(codepoint) != 0;

        private static SKTypeface? s_empty;
        public static SKTypeface Empty
        {
            get
            {
                var e = Volatile.Read(ref s_empty);
                if (e != null) return e;
                var created = new SKTypeface(IntPtr.Zero, owns: false) { IgnorePublicDispose = true };
                return Interlocked.CompareExchange(ref s_empty, created, null) ?? created;
            }
        }
        public bool IsEmpty => _handle == IntPtr.Zero || GlyphCount == 0;

        public int TableCount => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? Math.Max(0, FerroSkiaNative.Api->TypefaceTableTags((void*)_handle, null, 0))
            : 0;

        public uint[] GetTableTags()
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return Array.Empty<uint>();
            int n = FerroSkiaNative.Api->TypefaceTableTags((void*)_handle, null, 0);
            if (n <= 0) return Array.Empty<uint>();
            var tags = new uint[n];
            fixed (uint* tp = tags)
                FerroSkiaNative.Api->TypefaceTableTags((void*)_handle, tp, n);
            return tags;
        }

        public bool TryGetTableTags(out uint[] tags)
        {
            tags = GetTableTags();
            return tags.Length > 0;
        }

        public int GetTableSize(uint tag) => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? (int)FerroSkiaNative.Api->TypefaceGetTableSize((void*)_handle, tag)
            : 0;

        public byte[] GetTableData(uint tag) => TryGetTableData(tag, out var d) ? d : Array.Empty<byte>();

        public bool TryGetTableData(uint tag, out byte[] tableData)
        {
            int sz = GetTableSize(tag);
            if (sz <= 0) { tableData = Array.Empty<byte>(); return false; }
            tableData = new byte[sz];
            fixed (byte* bp = tableData)
                return FerroSkiaNative.Api->TypefaceGetTableData((void*)_handle, tag, bp, (nuint)sz) > 0;
        }

        public bool TryGetTableData(uint tag, int offset, int length, nint tableData)
        {
            if (_handle == IntPtr.Zero || tableData == IntPtr.Zero || length <= 0 || offset < 0 || !FerroSkiaNative.HasV3) return false;
            if (offset == 0)
                return FerroSkiaNative.Api->TypefaceGetTableData((void*)_handle, tag, (byte*)tableData, (nuint)length) > 0;
            if (!TryGetTableData(tag, out var all) || offset >= all.Length) return false;
            int copy = Math.Min(length, all.Length - offset);
            all.AsSpan(offset, copy).CopyTo(new Span<byte>((void*)tableData, copy));
            return copy > 0;
        }

        public int VariationDesignParameterCount => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? Math.Max(0, FerroSkiaNative.Api->TypefaceVariationParams((void*)_handle, null, 0))
            : 0;

        public int GetVariationDesignParameters(Span<SKFontVariationAxis> axes)
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return 0;
            int count = FerroSkiaNative.Api->TypefaceVariationParams((void*)_handle, null, 0);
            if (count <= 0 || axes.IsEmpty) return Math.Max(0, count);
            int take = Math.Min(count, axes.Length);
            FerroSkiaVariationAxisNative* tmp = stackalloc FerroSkiaVariationAxisNative[take];
            int got = FerroSkiaNative.Api->TypefaceVariationParams((void*)_handle, tmp, take);
            for (int i = 0; i < got; i++)
            {
                axes[i] = new SKFontVariationAxis
                {
                    Tag = new SKFourByteTag(tmp[i].Tag),
                    Min = tmp[i].Min,
                    Default = tmp[i].Def,
                    Max = tmp[i].Max,
                    IsHidden = tmp[i].Hidden != 0,
                };
            }
            return got;
        }

        public SKFontVariationAxis[] VariationDesignParameters
        {
            get
            {
                int n = VariationDesignParameterCount;
                if (n <= 0) return Array.Empty<SKFontVariationAxis>();
                var arr = new SKFontVariationAxis[n];
                GetVariationDesignParameters(arr);
                return arr;
            }
        }

        public int VariationDesignPositionCount => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? Math.Max(0, FerroSkiaNative.Api->TypefaceVariationPosition((void*)_handle, null, 0))
            : 0;

        public int GetVariationDesignPosition(Span<SKFontVariationPositionCoordinate> coordinates)
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return 0;
            int count = FerroSkiaNative.Api->TypefaceVariationPosition((void*)_handle, null, 0);
            if (count <= 0 || coordinates.IsEmpty) return Math.Max(0, count);
            int take = Math.Min(count, coordinates.Length);
            FerroSkiaVariationCoordNative* tmp = stackalloc FerroSkiaVariationCoordNative[take];
            int got = FerroSkiaNative.Api->TypefaceVariationPosition((void*)_handle, tmp, take);
            for (int i = 0; i < got; i++)
                coordinates[i] = new SKFontVariationPositionCoordinate { Axis = new SKFourByteTag(tmp[i].Axis), Value = tmp[i].Value };
            return got;
        }

        public SKFontVariationPositionCoordinate[] VariationDesignPosition
        {
            get
            {
                int n = VariationDesignPositionCount;
                if (n <= 0) return Array.Empty<SKFontVariationPositionCoordinate>();
                var arr = new SKFontVariationPositionCoordinate[n];
                GetVariationDesignPosition(arr);
                return arr;
            }
        }

        public SKTypeface? Clone(SKFontArguments args)
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            var coords = args.VariationDesignPosition;
            var overrides = args.PaletteOverrides;
            Span<FerroSkiaVariationCoordNative> cSpan = coords.Length > 0 ? stackalloc FerroSkiaVariationCoordNative[coords.Length] : default;
            for (int i = 0; i < coords.Length; i++)
                cSpan[i] = new FerroSkiaVariationCoordNative { Axis = (uint)coords[i].Axis, Value = coords[i].Value };
            Span<FerroSkiaPaletteOverrideNative> pSpan = overrides.Length > 0 ? stackalloc FerroSkiaPaletteOverrideNative[overrides.Length] : default;
            for (int i = 0; i < overrides.Length; i++)
                pSpan[i] = new FerroSkiaPaletteOverrideNative { Index = overrides[i].Index, Color = overrides[i].Color };
            fixed (FerroSkiaVariationCoordNative* cPtr = cSpan)
            fixed (FerroSkiaPaletteOverrideNative* pPtr = pSpan)
            {
                void* h = FerroSkiaNative.Api->TypefaceCloneWithArgs(
                    (void*)_handle, args.CollectionIndex, cPtr, coords.Length, args.PaletteIndex, pPtr, overrides.Length);
                return h != null ? new SKTypeface((nint)h, true) : null;
            }
        }

        public SKTypeface? Clone(ReadOnlySpan<SKFontVariationPositionCoordinate> position)
            => Clone(new SKFontArguments { VariationDesignPosition = position });

        public SKTypeface? Clone(int paletteIndex)
            => Clone(new SKFontArguments { PaletteIndex = paletteIndex });

        public SKFont ToFont() => new(this);
        public SKFont ToFont(float size, float scaleX = 1f, float skewX = 0f) => new(this, size, scaleX, skewX);

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->TypefaceDestroy((void*)_handle);
        }
    }

    public readonly partial struct SKFourByteTag
    {
        private readonly uint _value;

        public SKFourByteTag(uint value) => _value = value;
        public SKFourByteTag(char c1, char c2, char c3, char c4)
            => _value = ((uint)(byte)c1 << 24) | ((uint)(byte)c2 << 16) | ((uint)(byte)c3 << 8) | (byte)c4;

        public static SKFourByteTag Parse(string tag)
        {
            if (tag is null || tag.Length != 4)
                throw new ArgumentException("Tag must be exactly 4 characters.", nameof(tag));
            return new(tag[0], tag[1], tag[2], tag[3]);
        }

        public static SKFourByteTag Parse(ReadOnlySpan<char> tag)
        {
            if (tag.Length != 4)
                throw new ArgumentException("Tag must be exactly 4 characters.", nameof(tag));
            return new(tag[0], tag[1], tag[2], tag[3]);
        }

        public override string ToString()
        {
            Span<char> chars = stackalloc char[4];
            chars[0] = (char)((_value >> 24) & 0xFF);
            chars[1] = (char)((_value >> 16) & 0xFF);
            chars[2] = (char)((_value >> 8) & 0xFF);
            chars[3] = (char)(_value & 0xFF);
            return new string(chars);
        }

        public bool Equals(SKFourByteTag other) => _value == other._value;
        public override bool Equals(object? obj) => obj is SKFourByteTag other && _value == other._value;
        public override int GetHashCode() => _value.GetHashCode();
        public static implicit operator uint(SKFourByteTag tag) => tag._value;
        public static implicit operator SKFourByteTag(uint tag) => new(tag);
        public static bool operator ==(SKFourByteTag left, SKFourByteTag right) => left._value == right._value;
        public static bool operator !=(SKFourByteTag left, SKFourByteTag right) => left._value != right._value;
    }

    public partial struct SKFontVariationAxis
    {
        public SKFourByteTag Tag { get; set; }
        public float Min { get; set; }
        public float Default { get; set; }
        public float Max { get; set; }
        public bool IsHidden { get; set; }

        public bool Equals(SKFontVariationAxis obj) => Tag == obj.Tag && Min == obj.Min && Default == obj.Default && Max == obj.Max && IsHidden == obj.IsHidden;
        public override bool Equals(object? obj) => obj is SKFontVariationAxis a && Equals(a);
        public override int GetHashCode() => HashCode.Combine(Tag, Min, Default, Max, IsHidden);
        public static bool operator ==(SKFontVariationAxis left, SKFontVariationAxis right) => left.Equals(right);
        public static bool operator !=(SKFontVariationAxis left, SKFontVariationAxis right) => !left.Equals(right);
    }

    public partial struct SKFontVariationPositionCoordinate
    {
        public SKFourByteTag Axis { get; set; }
        public float Value { get; set; }

        public bool Equals(SKFontVariationPositionCoordinate obj) => Axis == obj.Axis && Value == obj.Value;
        public override bool Equals(object? obj) => obj is SKFontVariationPositionCoordinate c && Equals(c);
        public override int GetHashCode() => HashCode.Combine(Axis, Value);
        public static bool operator ==(SKFontVariationPositionCoordinate left, SKFontVariationPositionCoordinate right) => left.Equals(right);
        public static bool operator !=(SKFontVariationPositionCoordinate left, SKFontVariationPositionCoordinate right) => !left.Equals(right);
    }

    public partial struct SKFontPaletteOverride
    {
        public ushort Index { get; set; }
        public uint Color { get; set; }

        public bool Equals(SKFontPaletteOverride obj) => Index == obj.Index && Color == obj.Color;
        public override bool Equals(object? obj) => obj is SKFontPaletteOverride o && Equals(o);
        public override int GetHashCode() => HashCode.Combine(Index, Color);
        public static bool operator ==(SKFontPaletteOverride left, SKFontPaletteOverride right) => left.Equals(right);
        public static bool operator !=(SKFontPaletteOverride left, SKFontPaletteOverride right) => !left.Equals(right);
    }

    public ref partial struct SKFontArguments
    {
        public ReadOnlySpan<SKFontVariationPositionCoordinate> VariationDesignPosition { get; set; }
        public int CollectionIndex { get; set; }
        public int PaletteIndex { get; set; }
        public ReadOnlySpan<SKFontPaletteOverride> PaletteOverrides { get; set; }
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
            _handle = (nint)FerroSkiaNative.Api->FontNew(_typeface != null ? (void*)_typeface._handle : null, size, scaleX, skewX);
            _dirty = false;
        }

        internal void* EnsureNativeSynced()
        {
            ThrowIfDisposed();
            if (_handle == IntPtr.Zero)
            {
                AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->FontNew(_typeface != null ? (void*)_typeface._handle : null, _size, _scaleX, _skewX));
                _dirty = true;
            }
            if (_dirty)
            {
                FerroSkiaRing.FlushCurrentIfNativeRefs();
                FerroSkiaNative.Api->FontSetProps(
                    (void*)_handle, _size, _scaleX, _skewX, (int)_edging, (int)_hinting,
                    _subpixel ? (byte)1 : (byte)0, _embolden ? (byte)1 : (byte)0, _linearMetrics ? (byte)1 : (byte)0);
                _dirty = false;
            }
            return (void*)_handle;
        }

        public SKTypeface? Typeface
        {
            get => _typeface;
            set
            {
                ThrowIfDisposed();
                _typeface = value;
                if (_handle != IntPtr.Zero)
                {
                    FerroSkiaRing.FlushCurrentIfNativeRefs();
                    var old = _handle;
                    _handle = IntPtr.Zero;
                    FerroSkiaNative.Api->FontDestroy((void*)old);
                }
                AdoptOwnedNativeHandle((nint)FerroSkiaNative.Api->FontNew(value != null ? (void*)value._handle : null, _size, _scaleX, _skewX));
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
            var xy = MemoryMarshal.Cast<SKPoint, float>(positions[..n]);
            fixed (ushort* gp = glyphs)
            fixed (float* pp = xy)
                FerroSkiaNative.Api->FontGetGlyphPositions(EnsureNativeSynced(), gp, n, pp, origin.X, origin.Y);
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

        public SKPath? GetGlyphPath(ushort glyph)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* p = FerroSkiaNative.Api->FontGetGlyphPath(EnsureNativeSynced(), glyph);
            return p != null ? new SKPath((nint)p, true) : null;
        }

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
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->FontDestroy((void*)_handle);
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
                if (_handle == IntPtr.Zero) return SKRect.Empty;
                FerroSkiaRectNative r;
                FerroSkiaNative.Api->TextBlobBounds((void*)_handle, &r);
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
            if (_handle != IntPtr.Zero) FerroSkiaNative.Api->TextBlobDestroy((void*)_handle);
        }
    }

    public partial class SKRunBuffer
    {
        internal ushort[] _glyphs = Array.Empty<ushort>();

        protected internal SKRunBuffer() { }
        internal SKRunBuffer(int count) { _glyphs = count > 0 ? new ushort[count] : Array.Empty<ushort>(); }

        public int Size => _glyphs.Length;
        public Span<ushort> Glyphs => _glyphs;
        public Span<ushort> GetGlyphSpan() => _glyphs;
        public void SetGlyphs(ReadOnlySpan<ushort> glyphs) => glyphs.Slice(0, Math.Min(glyphs.Length, _glyphs.Length)).CopyTo(_glyphs);
    }

    public sealed partial class SKPositionedRunBuffer
    {
        internal SKPoint[] _positions = Array.Empty<SKPoint>();
        internal SKPositionedRunBuffer(int count) : base(count) { _positions = count > 0 ? new SKPoint[count] : Array.Empty<SKPoint>(); }
        public Span<SKPoint> Positions => _positions;
        public Span<SKPoint> GetPositionSpan() => _positions;
        public void SetPositions(ReadOnlySpan<SKPoint> positions) => positions.Slice(0, Math.Min(positions.Length, _positions.Length)).CopyTo(_positions);
    }

    public sealed partial class SKHorizontalRunBuffer
    {
        internal float[] _positions = Array.Empty<float>();
        internal SKHorizontalRunBuffer(int count) : base(count) { _positions = count > 0 ? new float[count] : Array.Empty<float>(); }
        public Span<float> Positions => _positions;
        public Span<float> GetPositionSpan() => _positions;
        public void SetPositions(ReadOnlySpan<float> positions) => positions.Slice(0, Math.Min(positions.Length, _positions.Length)).CopyTo(_positions);
    }

    public sealed partial class SKRotationScaleRunBuffer
    {
        internal SKRotationScaleMatrix[] _positions = Array.Empty<SKRotationScaleMatrix>();
        internal SKRotationScaleRunBuffer(int count) : base(count) { _positions = count > 0 ? new SKRotationScaleMatrix[count] : Array.Empty<SKRotationScaleMatrix>(); }
        public Span<SKRotationScaleMatrix> Positions => _positions;
        public Span<SKRotationScaleMatrix> GetRotationScaleSpan() => _positions;
        public void SetPositions(ReadOnlySpan<SKRotationScaleMatrix> positions) => positions.Slice(0, Math.Min(positions.Length, _positions.Length)).CopyTo(_positions);
        public void SetRotationScale(ReadOnlySpan<SKRotationScaleMatrix> positions) => SetPositions(positions);
    }

    public unsafe partial class SKTextBlobBuilder
    {
        private enum RunKind { Default, Horizontal, Positioned, RotationScale }

        private sealed class PendingRun
        {
            public RunKind Kind;
            public SKFont Font = null!;
            public SKRunBuffer Buffer = null!;
            public SKPoint Origin;
            public float Y;
        }

        private readonly List<PendingRun> _runs = new();

        public SKTextBlobBuilder() : base(IntPtr.Zero, owns: false) { }

        public SKRunBuffer AllocateRun(SKFont font, int count, float x, float y, SKRect? bounds = null)
        {
            var buf = new SKRunBuffer(Math.Max(0, count));
            _runs.Add(new PendingRun { Kind = RunKind.Default, Font = font, Buffer = buf, Origin = new SKPoint(x, y) });
            return buf;
        }

        public SKHorizontalRunBuffer AllocateHorizontalRun(SKFont font, int count, float y, SKRect? bounds = null)
        {
            var buf = new SKHorizontalRunBuffer(Math.Max(0, count));
            _runs.Add(new PendingRun { Kind = RunKind.Horizontal, Font = font, Buffer = buf, Y = y });
            return buf;
        }

        public SKPositionedRunBuffer AllocatePositionedRun(SKFont font, int count, SKRect? bounds = null)
        {
            var buf = new SKPositionedRunBuffer(Math.Max(0, count));
            _runs.Add(new PendingRun { Kind = RunKind.Positioned, Font = font, Buffer = buf });
            return buf;
        }

        public SKRotationScaleRunBuffer AllocateRotationScaleRun(SKFont font, int count, SKRect? bounds = null)
        {
            var buf = new SKRotationScaleRunBuffer(Math.Max(0, count));
            _runs.Add(new PendingRun { Kind = RunKind.RotationScale, Font = font, Buffer = buf });
            return buf;
        }

        public void AddRun(ReadOnlySpan<ushort> glyphs, SKFont font, SKPoint origin = default)
        {
            var buf = AllocateRun(font, glyphs.Length, origin.X, origin.Y);
            buf.SetGlyphs(glyphs);
        }

        public void AddHorizontalRun(ReadOnlySpan<ushort> glyphs, SKFont font, ReadOnlySpan<float> positions, float y)
        {
            var buf = AllocateHorizontalRun(font, glyphs.Length, y);
            buf.SetGlyphs(glyphs);
            buf.SetPositions(positions);
        }

        public void AddPositionedRun(ReadOnlySpan<ushort> glyphs, SKFont font, ReadOnlySpan<SKPoint> positions)
        {
            var buf = AllocatePositionedRun(font, glyphs.Length);
            buf.SetGlyphs(glyphs);
            buf.SetPositions(positions);
        }

        public void AddRotationScaleRun(ReadOnlySpan<ushort> glyphs, SKFont font, ReadOnlySpan<SKRotationScaleMatrix> positions)
        {
            var buf = AllocateRotationScaleRun(font, glyphs.Length);
            buf.SetGlyphs(glyphs);
            buf.SetPositions(positions);
        }

        public SKTextBlob? Build()
        {
            if (_runs.Count == 0 || !FerroSkiaNative.HasV3) return null;
            var run = _runs[^1];
            _runs.Clear();
            if (run.Font is null || run.Buffer.Size == 0) return null;
            void* fontPtr = run.Font.EnsureNativeSynced();
            fixed (ushort* gp = run.Buffer._glyphs)
            {
                void* h = null;
                switch (run.Kind)
                {
                    case RunKind.Default:
                    {
                        var pos = run.Font.GetGlyphPositions(run.Buffer._glyphs, run.Origin);
                        var xy = MemoryMarshal.Cast<SKPoint, float>(pos.AsSpan());
                        fixed (float* pp = xy)
                            h = FerroSkiaNative.Api->TextBlobCreateFromGlyphsPos(fontPtr, gp, pp, run.Buffer.Size);
                        break;
                    }
                    case RunKind.Horizontal:
                    {
                        var hbuf = (SKHorizontalRunBuffer)run.Buffer;
                        fixed (float* xp = hbuf._positions)
                            h = FerroSkiaNative.Api->TextBlobCreateFromGlyphsHPos(fontPtr, gp, xp, run.Y, run.Buffer.Size);
                        break;
                    }
                    case RunKind.Positioned:
                    {
                        var pbuf = (SKPositionedRunBuffer)run.Buffer;
                        var xy = MemoryMarshal.Cast<SKPoint, float>(pbuf._positions.AsSpan());
                        fixed (float* pp = xy)
                            h = FerroSkiaNative.Api->TextBlobCreateFromGlyphsPos(fontPtr, gp, pp, run.Buffer.Size);
                        break;
                    }
                    case RunKind.RotationScale:
                    {
                        var rbuf = (SKRotationScaleRunBuffer)run.Buffer;
                        var rs = MemoryMarshal.Cast<SKRotationScaleMatrix, float>(rbuf._positions.AsSpan());
                        fixed (float* rp = rs)
                            h = FerroSkiaNative.Api->TextBlobCreateFromGlyphsRSXform(fontPtr, gp, rp, run.Buffer.Size);
                        break;
                    }
                }
                return h != null ? new SKTextBlob((nint)h, true) : null;
            }
        }
    }
}
