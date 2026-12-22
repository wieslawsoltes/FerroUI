#nullable enable
using System;
using System.Globalization;
using System.Numerics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using FerroUI.SkiaSharp.Interop;

namespace SkiaSharp
{
    [StructLayout(LayoutKind.Sequential)]
    public readonly partial struct SKColor
    {
        public static readonly SKColor Empty = new(0);
        internal readonly uint _color;

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public SKColor(uint value) => _color = value;

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public SKColor(byte red, byte green, byte blue)
            => _color = 0xFF000000u | ((uint)red << 16) | ((uint)green << 8) | blue;

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public SKColor(byte red, byte green, byte blue, byte alpha)
            => _color = ((uint)alpha << 24) | ((uint)red << 16) | ((uint)green << 8) | blue;

        public byte Alpha => (byte)((_color >> 24) & 0xFF);
        public byte Red => (byte)((_color >> 16) & 0xFF);
        public byte Green => (byte)((_color >> 8) & 0xFF);
        public byte Blue => (byte)(_color & 0xFF);

        public float Hue
        {
            get { ToHsv(out float h, out _, out _); return h; }
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public SKColor WithRed(byte red) => new((_color & 0xFF00FFFFu) | ((uint)red << 16));
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public SKColor WithGreen(byte green) => new((_color & 0xFFFF00FFu) | ((uint)green << 8));
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public SKColor WithBlue(byte blue) => new((_color & 0xFFFFFF00u) | blue);
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public SKColor WithAlpha(byte alpha) => new((_color & 0x00FFFFFFu) | ((uint)alpha << 24));

        public static SKColor FromHsl(float h, float s, float l, byte a = 255)
        {
            var cf = SKColorF.FromHsl(h, s, l, a / 255f);
            return (SKColor)cf;
        }

        public static SKColor FromHsv(float h, float s, float v, byte a = 255)
        {
            var cf = SKColorF.FromHsv(h, s, v, a / 255f);
            return (SKColor)cf;
        }

        public void ToHsl(out float h, out float s, out float l) => ((SKColorF)this).ToHsl(out h, out s, out l);
        public void ToHsv(out float h, out float s, out float v) => ((SKColorF)this).ToHsv(out h, out s, out v);

        public static SKColor Parse(string hexString)
        {
            if (hexString is null || !TryParse(hexString.AsSpan(), out var color))
                throw new ArgumentException($"Invalid hexadecimal color string: {hexString}", nameof(hexString));
            return color;
        }

        public static SKColor Parse(ReadOnlySpan<char> hexString)
        {
            if (!TryParse(hexString, out var color))
                throw new ArgumentException($"Invalid hexadecimal color string: {hexString.ToString()}", nameof(hexString));
            return color;
        }

        public static bool TryParse(string hexString, out SKColor color)
        {
            if (string.IsNullOrWhiteSpace(hexString)) { color = Empty; return false; }
            return TryParse(hexString.AsSpan(), out color);
        }

        public static bool TryParse(ReadOnlySpan<char> hexString, out SKColor color)
        {
            color = Empty;
            ReadOnlySpan<char> s = hexString.Trim();
            if (s.IsEmpty) return false;
            if (s[0] == '#') s = s[1..];
            if (s.Length == 3 || s.Length == 4)
            {
                Span<char> exp = stackalloc char[s.Length * 2];
                for (int i = 0; i < s.Length; i++) { exp[i * 2] = s[i]; exp[i * 2 + 1] = s[i]; }
                return TryParse6Or8(exp, out color);
            }
            return TryParse6Or8(s, out color);
        }

        private static bool TryParse6Or8(ReadOnlySpan<char> s, out SKColor color)
        {
            color = Empty;
            if (s.Length != 6 && s.Length != 8) return false;
            for (int i = 0; i < s.Length; i++)
            {
                if (!char.IsAsciiHexDigit(s[i])) return false;
            }
            if (s.Length == 6 && uint.TryParse(s, NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out uint rgb))
            {
                color = new SKColor(0xFF000000u | rgb);
                return true;
            }
            if (s.Length == 8 && uint.TryParse(s, NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out uint argb))
            {
                color = new SKColor(argb);
                return true;
            }
            return false;
        }

        public bool Equals(SKColor obj) => _color == obj._color;
        public override bool Equals(object? other) => other is SKColor c && _color == c._color;
        public override int GetHashCode() => _color.GetHashCode();
        public override string ToString() => $"#{Alpha:x2}{Red:x2}{Green:x2}{Blue:x2}";
        public static bool operator ==(SKColor left, SKColor right) => left._color == right._color;
        public static bool operator !=(SKColor left, SKColor right) => left._color != right._color;
        public static implicit operator SKColor(uint color) => new(color);
        public static explicit operator uint(SKColor color) => color._color;
    }

    [StructLayout(LayoutKind.Sequential)]
    public readonly partial struct SKColorF
    {
        public static readonly SKColorF Empty = new(0, 0, 0, 0);
        private readonly float _r, _g, _b, _a;

        public SKColorF(float red, float green, float blue) : this(red, green, blue, 1f) { }
        public SKColorF(float red, float green, float blue, float alpha)
        {
            _r = red; _g = green; _b = blue; _a = alpha;
        }

        public float Red => _r;
        public float Green => _g;
        public float Blue => _b;
        public float Alpha => _a;
        public float Hue { get { ToHsv(out float h, out _, out _); return h; } }

        public SKColorF WithRed(float red) => new(red, _g, _b, _a);
        public SKColorF WithGreen(float green) => new(_r, green, _b, _a);
        public SKColorF WithBlue(float blue) => new(_r, _g, blue, _a);
        public SKColorF WithAlpha(float alpha) => new(_r, _g, _b, alpha);
        public SKColorF Clamp() => new(Math.Clamp(_r, 0f, 1f), Math.Clamp(_g, 0f, 1f), Math.Clamp(_b, 0f, 1f), Math.Clamp(_a, 0f, 1f));

        public static SKColorF FromHsl(float h, float s, float l, float a = 1f)
        {
            h = ((h % 360f) + 360f) % 360f;
            s = Math.Clamp(s / 100f, 0f, 1f);
            l = Math.Clamp(l / 100f, 0f, 1f);
            float c = (1f - MathF.Abs(2f * l - 1f)) * s;
            float x = c * (1f - MathF.Abs((h / 60f) % 2f - 1f));
            float m = l - c / 2f;
            (float r, float g, float b) = h switch
            {
                < 60f => (c, x, 0f),
                < 120f => (x, c, 0f),
                < 180f => (0f, c, x),
                < 240f => (0f, x, c),
                < 300f => (x, 0f, c),
                _ => (c, 0f, x),
            };
            return new SKColorF(r + m, g + m, b + m, a);
        }

        public static SKColorF FromHsv(float h, float s, float v, float a = 1f)
        {
            h = ((h % 360f) + 360f) % 360f;
            s = Math.Clamp(s / 100f, 0f, 1f);
            v = Math.Clamp(v / 100f, 0f, 1f);
            float c = v * s;
            float x = c * (1f - MathF.Abs((h / 60f) % 2f - 1f));
            float m = v - c;
            (float r, float g, float b) = h switch
            {
                < 60f => (c, x, 0f),
                < 120f => (x, c, 0f),
                < 180f => (0f, c, x),
                < 240f => (0f, x, c),
                < 300f => (x, 0f, c),
                _ => (c, 0f, x),
            };
            return new SKColorF(r + m, g + m, b + m, a);
        }

        public void ToHsl(out float h, out float s, out float l)
        {
            float max = MathF.Max(_r, MathF.Max(_g, _b));
            float min = MathF.Min(_r, MathF.Min(_g, _b));
            float d = max - min;
            l = (max + min) * 0.5f;
            if (d <= 0f) { h = 0f; s = 0f; }
            else
            {
                float denom = 1f - MathF.Abs(2f * l - 1f);
                s = denom > 0f ? Math.Clamp(d / denom, 0f, 1f) : 0f;
                h = max == _r ? 60f * (((_g - _b) / d) % 6f)
                  : max == _g ? 60f * (((_b - _r) / d) + 2f)
                  : 60f * (((_r - _g) / d) + 4f);
                if (h < 0f) h += 360f;
            }
            s *= 100f; l *= 100f;
        }

        public void ToHsv(out float h, out float s, out float v)
        {
            float max = MathF.Max(_r, MathF.Max(_g, _b));
            float min = MathF.Min(_r, MathF.Min(_g, _b));
            float d = max - min;
            v = max;
            s = max <= 0f ? 0f : d / max;
            if (d <= 0f) h = 0f;
            else
            {
                h = max == _r ? 60f * (((_g - _b) / d) % 6f)
                  : max == _g ? 60f * (((_b - _r) / d) + 2f)
                  : 60f * (((_r - _g) / d) + 4f);
                if (h < 0f) h += 360f;
            }
            s *= 100f; v *= 100f;
        }

        public bool Equals(SKColorF obj) => _r == obj._r && _g == obj._g && _b == obj._b && _a == obj._a;
        public override bool Equals(object? obj) => obj is SKColorF c && Equals(c);
        public override int GetHashCode() => HashCode.Combine(_r, _g, _b, _a);
        public override string ToString() => ((SKColor)this).ToString();
        public static bool operator ==(SKColorF left, SKColorF right) => left.Equals(right);
        public static bool operator !=(SKColorF left, SKColorF right) => !left.Equals(right);
        public static implicit operator SKColorF(SKColor color) => new(color.Red / 255f, color.Green / 255f, color.Blue / 255f, color.Alpha / 255f);
        private static byte FloatToByte(float v) => float.IsNaN(v) ? (byte)0 : (byte)MathF.Round(Math.Clamp(v, 0f, 1f) * 255f);
        public static explicit operator SKColor(SKColorF color) => new(
            FloatToByte(color._r),
            FloatToByte(color._g),
            FloatToByte(color._b),
            FloatToByte(color._a));
    }

    public partial struct SKColors
    {
        static SKColors()
        {
            AliceBlue = new(0xFFF0F8FF); AntiqueWhite = new(0xFFFAEBD7); Aqua = new(0xFF00FFFF); Aquamarine = new(0xFF7FFFD4);
            Azure = new(0xFFF0FFFF); Beige = new(0xFFF5F5DC); Bisque = new(0xFFFFE4C4); Black = new(0xFF000000);
            BlanchedAlmond = new(0xFFFFEBCD); Blue = new(0xFF0000FF); BlueViolet = new(0xFF8A2BE2); Brown = new(0xFFA52A2A);
            BurlyWood = new(0xFFDEB887); CadetBlue = new(0xFF5F9EA0); Chartreuse = new(0xFF7FFF00); Chocolate = new(0xFFD2691E);
            Coral = new(0xFFFF7F50); CornflowerBlue = new(0xFF6495ED); Cornsilk = new(0xFFFFF8DC); Crimson = new(0xFFDC143C);
            Cyan = new(0xFF00FFFF); DarkBlue = new(0xFF00008B); DarkCyan = new(0xFF008B8B); DarkGoldenrod = new(0xFFB8860B);
            DarkGray = new(0xFFA9A9A9); DarkGreen = new(0xFF006400); DarkKhaki = new(0xFFBDB76B); DarkMagenta = new(0xFF8B008B);
            DarkOliveGreen = new(0xFF556B2F); DarkOrange = new(0xFFFF8C00); DarkOrchid = new(0xFF9932CC); DarkRed = new(0xFF8B0000);
            DarkSalmon = new(0xFFE9967A); DarkSeaGreen = new(0xFF8FBC8B); DarkSlateBlue = new(0xFF483D8B); DarkSlateGray = new(0xFF2F4F4F);
            DarkTurquoise = new(0xFF00CED1); DarkViolet = new(0xFF9400D3); DeepPink = new(0xFFFF1493); DeepSkyBlue = new(0xFF00BFFF);
            DimGray = new(0xFF696969); DodgerBlue = new(0xFF1E90FF); Empty = new(0x00000000); Firebrick = new(0xFFB22222);
            FloralWhite = new(0xFFFFFAF0); ForestGreen = new(0xFF228B22); Fuchsia = new(0xFFFF00FF); Gainsboro = new(0xFFDCDCDC);
            GhostWhite = new(0xFFF8F8FF); Gold = new(0xFFFFD700); Goldenrod = new(0xFFDAA520); Gray = new(0xFF808080);
            Green = new(0xFF008000); GreenYellow = new(0xFFADFF2F); Honeydew = new(0xFFF0FFF0); HotPink = new(0xFFFF69B4);
            IndianRed = new(0xFFCD5C5C); Indigo = new(0xFF4B0082); Ivory = new(0xFFFFFFF0); Khaki = new(0xFFF0E68C);
            Lavender = new(0xFFE6E6FA); LavenderBlush = new(0xFFFFF0F5); LawnGreen = new(0xFF7CFC00); LemonChiffon = new(0xFFFFFACD);
            LightBlue = new(0xFFADD8E6); LightCoral = new(0xFFF08080); LightCyan = new(0xFFE0FFFF); LightGoldenrodYellow = new(0xFFFAFAD2);
            LightGray = new(0xFFD3D3D3); LightGreen = new(0xFF90EE90); LightPink = new(0xFFFFB6C1); LightSalmon = new(0xFFFFA07A);
            LightSeaGreen = new(0xFF20B2AA); LightSkyBlue = new(0xFF87CEFA); LightSlateGray = new(0xFF778899); LightSteelBlue = new(0xFFB0C4DE);
            LightYellow = new(0xFFFFFFE0); Lime = new(0xFF00FF00); LimeGreen = new(0xFF32CD32); Linen = new(0xFFFAF0E6);
            Magenta = new(0xFFFF00FF); Maroon = new(0xFF800000); MediumAquamarine = new(0xFF66CDAA); MediumBlue = new(0xFF0000CD);
            MediumOrchid = new(0xFFBA55D3); MediumPurple = new(0xFF9370DB); MediumSeaGreen = new(0xFF3CB371); MediumSlateBlue = new(0xFF7B68EE);
            MediumSpringGreen = new(0xFF00FA9A); MediumTurquoise = new(0xFF48D1CC); MediumVioletRed = new(0xFFC71585); MidnightBlue = new(0xFF191970);
            MintCream = new(0xFFF5FFFA); MistyRose = new(0xFFFFE4E1); Moccasin = new(0xFFFFE4B5); NavajoWhite = new(0xFFFFDEAD);
            Navy = new(0xFF000080); OldLace = new(0xFFFDF5E6); Olive = new(0xFF808000); OliveDrab = new(0xFF6B8E23);
            Orange = new(0xFFFFA500); OrangeRed = new(0xFFFF4500); Orchid = new(0xFFDA70D6); PaleGoldenrod = new(0xFFEEE8AA);
            PaleGreen = new(0xFF98FB98); PaleTurquoise = new(0xFFAFEEEE); PaleVioletRed = new(0xFFDB7093); PapayaWhip = new(0xFFFFEFD5);
            PeachPuff = new(0xFFFFDAB9); Peru = new(0xFFCD853F); Pink = new(0xFFFFC0CB); Plum = new(0xFFDDA0DD);
            PowderBlue = new(0xFFB0E0E6); Purple = new(0xFF800080); Red = new(0xFFFF0000); RosyBrown = new(0xFFBC8F8F);
            RoyalBlue = new(0xFF4169E1); SaddleBrown = new(0xFF8B4513); Salmon = new(0xFFFA8072); SandyBrown = new(0xFFF4A460);
            SeaGreen = new(0xFF2E8B57); SeaShell = new(0xFFFFF5EE); Sienna = new(0xFFA0522D); Silver = new(0xFFC0C0C0);
            SkyBlue = new(0xFF87CEEB); SlateBlue = new(0xFF6A5ACD); SlateGray = new(0xFF708090); Snow = new(0xFFFFFAFA);
            SpringGreen = new(0xFF00FF7F); SteelBlue = new(0xFF4682B4); Tan = new(0xFFD2B48C); Teal = new(0xFF008080);
            Thistle = new(0xFFD8BFD8); Tomato = new(0xFFFF6347); Transparent = new(0x00FFFFFF); Turquoise = new(0xFF40E0D0);
            Violet = new(0xFFEE82EE); Wheat = new(0xFFF5DEB3); White = new(0xFFFFFFFF); WhiteSmoke = new(0xFFF5F5F5);
            Yellow = new(0xFFFFFF00); YellowGreen = new(0xFF9ACD32);
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    public partial struct SKPoint
    {
        public static readonly SKPoint Empty = default;
        private float _x, _y;

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public SKPoint(float x, float y) { _x = x; _y = y; }

        public float X { get => _x; set => _x = value; }
        public float Y { get => _y; set => _y = value; }
        public bool IsEmpty => _x == 0f && _y == 0f;
        public float Length => MathF.Sqrt(_x * _x + _y * _y);
        public float LengthSquared => _x * _x + _y * _y;

        public void Offset(float dx, float dy) { _x += dx; _y += dy; }
        public void Offset(SKPoint p) { _x += p._x; _y += p._y; }
        public static SKPoint Add(SKPoint pt, SKPoint sz) => new(pt._x + sz._x, pt._y + sz._y);
        public static SKPoint Add(SKPoint pt, SKPointI sz) => new(pt._x + sz.X, pt._y + sz.Y);
        public static SKPoint Add(SKPoint pt, SKSize sz) => new(pt._x + sz.Width, pt._y + sz.Height);
        public static SKPoint Add(SKPoint pt, SKSizeI sz) => new(pt._x + sz.Width, pt._y + sz.Height);
        public static SKPoint Subtract(SKPoint pt, SKPoint sz) => new(pt._x - sz._x, pt._y - sz._y);
        public static SKPoint Subtract(SKPoint pt, SKPointI sz) => new(pt._x - sz.X, pt._y - sz.Y);
        public static SKPoint Subtract(SKPoint pt, SKSize sz) => new(pt._x - sz.Width, pt._y - sz.Height);
        public static SKPoint Subtract(SKPoint pt, SKSizeI sz) => new(pt._x - sz.Width, pt._y - sz.Height);
        public static float Distance(SKPoint point, SKPoint other) => MathF.Sqrt(DistanceSquared(point, other));
        public static float DistanceSquared(SKPoint point, SKPoint other)
        {
            float dx = point._x - other._x, dy = point._y - other._y;
            return dx * dx + dy * dy;
        }
        public static SKPoint Normalize(SKPoint point)
        {
            float len = point.Length;
            return len > 0f ? new SKPoint(point._x / len, point._y / len) : Empty;
        }
        public static SKPoint Reflect(SKPoint point, SKPoint normal)
        {
            float dot = point._x * normal._x + point._y * normal._y;
            return new SKPoint(point._x - 2f * dot * normal._x, point._y - 2f * dot * normal._y);
        }
        public bool Equals(SKPoint obj) => _x == obj._x && _y == obj._y;
        public override bool Equals(object? obj) => obj is SKPoint p && Equals(p);
        public override int GetHashCode() => HashCode.Combine(_x, _y);
        public override string ToString() => $"{{X={_x}, Y={_y}}}";
        public static bool operator ==(SKPoint left, SKPoint right) => left.Equals(right);
        public static bool operator !=(SKPoint left, SKPoint right) => !left.Equals(right);
        public static SKPoint operator +(SKPoint pt, SKPoint sz) => Add(pt, sz);
        public static SKPoint operator +(SKPoint pt, SKPointI sz) => Add(pt, sz);
        public static SKPoint operator +(SKPoint pt, SKSize sz) => Add(pt, sz);
        public static SKPoint operator +(SKPoint pt, SKSizeI sz) => Add(pt, sz);
        public static SKPoint operator -(SKPoint pt, SKPoint sz) => Subtract(pt, sz);
        public static SKPoint operator -(SKPoint pt, SKPointI sz) => Subtract(pt, sz);
        public static SKPoint operator -(SKPoint pt, SKSize sz) => Subtract(pt, sz);
        public static SKPoint operator -(SKPoint pt, SKSizeI sz) => Subtract(pt, sz);
        public static implicit operator Vector2(SKPoint point) => new(point._x, point._y);
        public static implicit operator SKPoint(Vector2 vector) => new(vector.X, vector.Y);
    }

    [StructLayout(LayoutKind.Sequential)]
    public partial struct SKPointI
    {
        public static readonly SKPointI Empty = default;
        private int _x, _y;

        public SKPointI(int x, int y) { _x = x; _y = y; }
        public SKPointI(SKSizeI sz) { _x = sz.Width; _y = sz.Height; }

        public int X { get => _x; set => _x = value; }
        public int Y { get => _y; set => _y = value; }
        public bool IsEmpty => _x == 0 && _y == 0;
        public int Length => (int)MathF.Sqrt(_x * _x + _y * _y);
        public int LengthSquared => _x * _x + _y * _y;

        public void Offset(int dx, int dy) { _x += dx; _y += dy; }
        public void Offset(SKPointI p) { _x += p._x; _y += p._y; }
        public static SKPointI Add(SKPointI pt, SKPointI sz) => new(pt._x + sz._x, pt._y + sz._y);
        public static SKPointI Add(SKPointI pt, SKSizeI sz) => new(pt._x + sz.Width, pt._y + sz.Height);
        public static SKPointI Subtract(SKPointI pt, SKPointI sz) => new(pt._x - sz._x, pt._y - sz._y);
        public static SKPointI Subtract(SKPointI pt, SKSizeI sz) => new(pt._x - sz.Width, pt._y - sz.Height);
        public static SKPointI Ceiling(SKPoint value) => new((int)MathF.Ceiling(value.X), (int)MathF.Ceiling(value.Y));
        public static SKPointI Round(SKPoint value) => new((int)MathF.Round(value.X), (int)MathF.Round(value.Y));
        public static SKPointI Truncate(SKPoint value) => new((int)value.X, (int)value.Y);
        public static float Distance(SKPointI point, SKPointI other) => MathF.Sqrt(DistanceSquared(point, other));
        public static float DistanceSquared(SKPointI point, SKPointI other) { float dx = point._x - other._x, dy = point._y - other._y; return dx * dx + dy * dy; }
        public bool Equals(SKPointI obj) => _x == obj._x && _y == obj._y;
        public override bool Equals(object? obj) => obj is SKPointI p && Equals(p);
        public override int GetHashCode() => HashCode.Combine(_x, _y);
        public override string ToString() => $"{{X={_x}, Y={_y}}}";
        public static bool operator ==(SKPointI left, SKPointI right) => left.Equals(right);
        public static bool operator !=(SKPointI left, SKPointI right) => !left.Equals(right);
        public static SKPointI operator +(SKPointI pt, SKPointI sz) => Add(pt, sz);
        public static SKPointI operator +(SKPointI pt, SKSizeI sz) => Add(pt, sz);
        public static SKPointI operator -(SKPointI pt, SKPointI sz) => Subtract(pt, sz);
        public static SKPointI operator -(SKPointI pt, SKSizeI sz) => Subtract(pt, sz);
        public static implicit operator SKPoint(SKPointI p) => new(p._x, p._y);
        public static explicit operator SKSizeI(SKPointI p) => new(p._x, p._y);
        public static implicit operator Vector2(SKPointI point) => new(point._x, point._y);
    }

    [StructLayout(LayoutKind.Sequential)]
    public partial struct SKPoint3
    {
        public static readonly SKPoint3 Empty = default;
        private float _x, _y, _z;
        public SKPoint3(float x, float y, float z) { _x = x; _y = y; _z = z; }
        public float X { get => _x; set => _x = value; }
        public float Y { get => _y; set => _y = value; }
        public float Z { get => _z; set => _z = value; }
        public bool IsEmpty => _x == 0f && _y == 0f && _z == 0f;
        public static SKPoint3 Add(SKPoint3 pt, SKPoint3 sz) => new(pt._x + sz._x, pt._y + sz._y, pt._z + sz._z);
        public static SKPoint3 Subtract(SKPoint3 pt, SKPoint3 sz) => new(pt._x - sz._x, pt._y - sz._y, pt._z - sz._z);
        public bool Equals(SKPoint3 obj) => _x == obj._x && _y == obj._y && _z == obj._z;
        public override bool Equals(object? obj) => obj is SKPoint3 p && Equals(p);
        public override int GetHashCode() => HashCode.Combine(_x, _y, _z);
        public override string ToString() => $"{{X={_x}, Y={_y}, Z={_z}}}";
        public static bool operator ==(SKPoint3 left, SKPoint3 right) => left.Equals(right);
        public static bool operator !=(SKPoint3 left, SKPoint3 right) => !left.Equals(right);
        public static SKPoint3 operator +(SKPoint3 pt, SKPoint3 sz) => Add(pt, sz);
        public static SKPoint3 operator -(SKPoint3 pt, SKPoint3 sz) => Subtract(pt, sz);
        public static implicit operator Vector3(SKPoint3 point) => new(point._x, point._y, point._z);
        public static implicit operator SKPoint3(Vector3 vector) => new(vector.X, vector.Y, vector.Z);
    }

    [StructLayout(LayoutKind.Sequential)]
    public partial struct SKSize
    {
        public static readonly SKSize Empty = default;
        private float _width, _height;
        public SKSize(float width, float height) { _width = width; _height = height; }
        public SKSize(SKPoint pt) { _width = pt.X; _height = pt.Y; }
        public float Width { get => _width; set => _width = value; }
        public float Height { get => _height; set => _height = value; }
        public bool IsEmpty => _width == 0f && _height == 0f;
        public SKPoint ToPoint() => new(_width, _height);
        public SKSizeI ToSizeI() => new((int)_width, (int)_height);
        public static SKSize Add(SKSize sz1, SKSize sz2) => new(sz1._width + sz2._width, sz1._height + sz2._height);
        public static SKSize Subtract(SKSize sz1, SKSize sz2) => new(sz1._width - sz2._width, sz1._height - sz2._height);
        public bool Equals(SKSize obj) => _width == obj._width && _height == obj._height;
        public override bool Equals(object? obj) => obj is SKSize s && Equals(s);
        public override int GetHashCode() => HashCode.Combine(_width, _height);
        public override string ToString() => $"{{Width={_width}, Height={_height}}}";
        public static bool operator ==(SKSize left, SKSize right) => left.Equals(right);
        public static bool operator !=(SKSize left, SKSize right) => !left.Equals(right);
        public static SKSize operator +(SKSize sz1, SKSize sz2) => Add(sz1, sz2);
        public static SKSize operator -(SKSize sz1, SKSize sz2) => Subtract(sz1, sz2);
        public static explicit operator SKPoint(SKSize size) => new(size._width, size._height);
        public static implicit operator SKSize(SKSizeI size) => new(size.Width, size.Height);
    }

    [StructLayout(LayoutKind.Sequential)]
    public partial struct SKSizeI
    {
        public static readonly SKSizeI Empty = default;
        private int _width, _height;
        public SKSizeI(int width, int height) { _width = width; _height = height; }
        public SKSizeI(SKPointI pt) { _width = pt.X; _height = pt.Y; }
        public int Width { get => _width; set => _width = value; }
        public int Height { get => _height; set => _height = value; }
        public bool IsEmpty => _width == 0 && _height == 0;
        public SKPointI ToPointI() => new(_width, _height);
        public static SKSizeI Add(SKSizeI sz1, SKSizeI sz2) => new(sz1._width + sz2._width, sz1._height + sz2._height);
        public static SKSizeI Subtract(SKSizeI sz1, SKSizeI sz2) => new(sz1._width - sz2._width, sz1._height - sz2._height);
        public bool Equals(SKSizeI obj) => _width == obj._width && _height == obj._height;
        public override bool Equals(object? obj) => obj is SKSizeI s && Equals(s);
        public override int GetHashCode() => HashCode.Combine(_width, _height);
        public override string ToString() => $"{{Width={_width}, Height={_height}}}";
        public static bool operator ==(SKSizeI left, SKSizeI right) => left.Equals(right);
        public static bool operator !=(SKSizeI left, SKSizeI right) => !left.Equals(right);
        public static SKSizeI operator +(SKSizeI sz1, SKSizeI sz2) => Add(sz1, sz2);
        public static SKSizeI operator -(SKSizeI sz1, SKSizeI sz2) => Subtract(sz1, sz2);
        public static explicit operator SKPointI(SKSizeI size) => new(size._width, size._height);
    }

    [StructLayout(LayoutKind.Sequential)]
    public partial struct SKRect
    {
        public static readonly SKRect Empty = default;
        private float _left, _top, _right, _bottom;

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public SKRect(float left, float top, float right, float bottom)
        {
            _left = left; _top = top; _right = right; _bottom = bottom;
        }

        public float Left { get => _left; set => _left = value; }
        public float Top { get => _top; set => _top = value; }
        public float Right { get => _right; set => _right = value; }
        public float Bottom { get => _bottom; set => _bottom = value; }
        public float Width => _right - _left;
        public float Height => _bottom - _top;
        public float MidX => _left + (_right - _left) * 0.5f;
        public float MidY => _top + (_bottom - _top) * 0.5f;
        public bool IsEmpty => _left >= _right || _top >= _bottom;

        public SKPoint Location
        {
            get => new(_left, _top);
            set { float w = Width, h = Height; _left = value.X; _top = value.Y; _right = value.X + w; _bottom = value.Y + h; }
        }

        public SKSize Size
        {
            get => new(Width, Height);
            set { _right = _left + value.Width; _bottom = _top + value.Height; }
        }

        public SKRect Standardized => new(MathF.Min(_left, _right), MathF.Min(_top, _bottom), MathF.Max(_left, _right), MathF.Max(_top, _bottom));

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public static SKRect Create(float x, float y, float width, float height) => new(x, y, x + width, y + height);
        public static SKRect Create(float width, float height) => new(0, 0, width, height);
        public static SKRect Create(SKSize size) => new(0, 0, size.Width, size.Height);
        public static SKRect Create(SKPoint location, SKSize size) => new(location.X, location.Y, location.X + size.Width, location.Y + size.Height);

        public bool Contains(float x, float y) => x >= _left && x < _right && y >= _top && y < _bottom;
        public bool Contains(SKPoint pt) => Contains(pt.X, pt.Y);
        public bool Contains(SKRect rect) => !IsEmpty && !rect.IsEmpty && _left <= rect._left && _top <= rect._top && _right >= rect._right && _bottom >= rect._bottom;
        public void Inflate(float x, float y) { _left -= x; _top -= y; _right += x; _bottom += y; }
        public void Inflate(SKSize size) => Inflate(size.Width, size.Height);
        public static SKRect Inflate(SKRect rect, float x, float y) { rect.Inflate(x, y); return rect; }
        public void Offset(float x, float y) { _left += x; _top += y; _right += x; _bottom += y; }
        public void Offset(SKPoint pos) => Offset(pos.X, pos.Y);
        public bool IntersectsWith(SKRect rect) => _left < rect._right && _right > rect._left && _top < rect._bottom && _bottom > rect._top;
        public bool IntersectsWithInclusive(SKRect rect) => _left <= rect._right && _right >= rect._left && _top <= rect._bottom && _bottom >= rect._top;
        public void Intersect(SKRect rect) => this = Intersect(this, rect);
        public static SKRect Intersect(SKRect a, SKRect b)
        {
            if (a.IsEmpty || b.IsEmpty) return Empty;
            float l = MathF.Max(a._left, b._left), t = MathF.Max(a._top, b._top);
            float r = MathF.Min(a._right, b._right), bt = MathF.Min(a._bottom, b._bottom);
            return r > l && bt > t ? new SKRect(l, t, r, bt) : Empty;
        }
        public void Union(SKRect rect) => this = Union(this, rect);
        public static SKRect Union(SKRect a, SKRect b)
        {
            if (a.IsEmpty) return b;
            if (b.IsEmpty) return a;
            return new(MathF.Min(a._left, b._left), MathF.Min(a._top, b._top), MathF.Max(a._right, b._right), MathF.Max(a._bottom, b._bottom));
        }
        public bool Equals(SKRect obj) => _left == obj._left && _top == obj._top && _right == obj._right && _bottom == obj._bottom;
        public override bool Equals(object? obj) => obj is SKRect r && Equals(r);
        public override int GetHashCode() => HashCode.Combine(_left, _top, _right, _bottom);
        public override string ToString() => $"{{Left={_left},Top={_top},Width={Width},Height={Height}}}";
        public static bool operator ==(SKRect left, SKRect right) => left.Equals(right);
        public static bool operator !=(SKRect left, SKRect right) => !left.Equals(right);
        public static implicit operator SKRect(SKRectI r) => new(r.Left, r.Top, r.Right, r.Bottom);
    }

    [StructLayout(LayoutKind.Sequential)]
    public partial struct SKRectI
    {
        public static readonly SKRectI Empty = default;
        private int _left, _top, _right, _bottom;

        public SKRectI(int left, int top, int right, int bottom) { _left = left; _top = top; _right = right; _bottom = bottom; }
        public int Left { get => _left; set => _left = value; }
        public int Top { get => _top; set => _top = value; }
        public int Right { get => _right; set => _right = value; }
        public int Bottom { get => _bottom; set => _bottom = value; }
        public int Width => _right - _left;
        public int Height => _bottom - _top;
        public int MidX => _left + (_right - _left) / 2;
        public int MidY => _top + (_bottom - _top) / 2;
        public bool IsEmpty => _left >= _right || _top >= _bottom;
        public SKPointI Location { get => new(_left, _top); set { int w = Width, h = Height; _left = value.X; _top = value.Y; _right = value.X + w; _bottom = value.Y + h; } }
        public SKSizeI Size { get => new(Width, Height); set { _right = _left + value.Width; _bottom = _top + value.Height; } }
        public SKRectI Standardized => new(Math.Min(_left, _right), Math.Min(_top, _bottom), Math.Max(_left, _right), Math.Max(_top, _bottom));

        public static SKRectI Create(int x, int y, int width, int height) => new(x, y, x + width, y + height);
        public static SKRectI Create(int width, int height) => new(0, 0, width, height);
        public static SKRectI Create(SKSizeI size) => new(0, 0, size.Width, size.Height);
        public static SKRectI Create(SKPointI location, SKSizeI size) => new(location.X, location.Y, location.X + size.Width, location.Y + size.Height);
        public static SKRectI Ceiling(SKRect value) => Ceiling(value, false);
        public static SKRectI Ceiling(SKRect value, bool outwards) => new((int)(outwards && value.Width > 0 ? MathF.Floor(value.Left) : MathF.Ceiling(value.Left)), (int)(outwards && value.Height > 0 ? MathF.Floor(value.Top) : MathF.Ceiling(value.Top)), (int)MathF.Ceiling(value.Right), (int)MathF.Ceiling(value.Bottom));
        public static SKRectI Floor(SKRect value) => Floor(value, false);
        public static SKRectI Floor(SKRect value, bool inwards) => new((int)(inwards && value.Width > 0 ? MathF.Ceiling(value.Left) : MathF.Floor(value.Left)), (int)(inwards && value.Height > 0 ? MathF.Ceiling(value.Top) : MathF.Floor(value.Top)), (int)MathF.Floor(value.Right), (int)MathF.Floor(value.Bottom));
        public static SKRectI Round(SKRect value) => new((int)MathF.Round(value.Left), (int)MathF.Round(value.Top), (int)MathF.Round(value.Right), (int)MathF.Round(value.Bottom));
        public static SKRectI Truncate(SKRect value) => new((int)value.Left, (int)value.Top, (int)value.Right, (int)value.Bottom);
        public bool Contains(int x, int y) => x >= _left && x < _right && y >= _top && y < _bottom;
        public bool Contains(SKPointI pt) => Contains(pt.X, pt.Y);
        public bool Contains(SKRectI rect) => !IsEmpty && !rect.IsEmpty && _left <= rect._left && _top <= rect._top && _right >= rect._right && _bottom >= rect._bottom;
        public void Inflate(int width, int height) { _left -= width; _top -= height; _right += width; _bottom += height; }
        public void Inflate(SKSizeI size) => Inflate(size.Width, size.Height);
        public static SKRectI Inflate(SKRectI rect, int x, int y) { rect.Inflate(x, y); return rect; }
        public void Offset(int x, int y) { _left += x; _top += y; _right += x; _bottom += y; }
        public void Offset(SKPointI pos) => Offset(pos.X, pos.Y);
        public bool IntersectsWith(SKRectI rect) => _left < rect._right && _right > rect._left && _top < rect._bottom && _bottom > rect._top;
        public bool IntersectsWithInclusive(SKRectI rect) => _left <= rect._right && _right >= rect._left && _top <= rect._bottom && _bottom >= rect._top;
        public void Intersect(SKRectI rect) => this = Intersect(this, rect);
        public static SKRectI Intersect(SKRectI a, SKRectI b)
        {
            if (a.IsEmpty || b.IsEmpty) return Empty;
            int l = Math.Max(a._left, b._left), t = Math.Max(a._top, b._top);
            int r = Math.Min(a._right, b._right), bt = Math.Min(a._bottom, b._bottom);
            return r > l && bt > t ? new SKRectI(l, t, r, bt) : Empty;
        }
        public void Union(SKRectI rect) => this = Union(this, rect);
        public static SKRectI Union(SKRectI a, SKRectI b)
        {
            if (a.IsEmpty) return b;
            if (b.IsEmpty) return a;
            return new(Math.Min(a._left, b._left), Math.Min(a._top, b._top), Math.Max(a._right, b._right), Math.Max(a._bottom, b._bottom));
        }
        public bool Equals(SKRectI obj) => _left == obj._left && _top == obj._top && _right == obj._right && _bottom == obj._bottom;
        public override bool Equals(object? obj) => obj is SKRectI r && Equals(r);
        public override int GetHashCode() => HashCode.Combine(_left, _top, _right, _bottom);
        public override string ToString() => $"{{Left={_left},Top={_top},Width={Width},Height={Height}}}";
        public static bool operator ==(SKRectI left, SKRectI right) => left.Equals(right);
        public static bool operator !=(SKRectI left, SKRectI right) => !left.Equals(right);
    }

    [StructLayout(LayoutKind.Sequential)]
    public partial struct SKMatrix
    {
        public static readonly SKMatrix Empty = default;
        public static readonly SKMatrix Identity = new(1, 0, 0, 0, 1, 0, 0, 0, 1);

        private float _scaleX, _skewX, _transX;
        private float _skewY, _scaleY, _transY;
        private float _persp0, _persp1, _persp2;

        public SKMatrix(float scaleX, float skewX, float transX, float skewY, float scaleY, float transY, float persp0, float persp1, float persp2)
        {
            _scaleX = scaleX; _skewX = skewX; _transX = transX;
            _skewY = skewY; _scaleY = scaleY; _transY = transY;
            _persp0 = persp0; _persp1 = persp1; _persp2 = persp2;
        }

        public SKMatrix(float[] values)
        {
            if (values is null || values.Length < 9) throw new ArgumentException("Matrix requires 9 elements", nameof(values));
            _scaleX = values[0]; _skewX = values[1]; _transX = values[2];
            _skewY = values[3]; _scaleY = values[4]; _transY = values[5];
            _persp0 = values[6]; _persp1 = values[7]; _persp2 = values[8];
        }

        public float ScaleX { get => _scaleX; set => _scaleX = value; }
        public float SkewX { get => _skewX; set => _skewX = value; }
        public float TransX { get => _transX; set => _transX = value; }
        public float SkewY { get => _skewY; set => _skewY = value; }
        public float ScaleY { get => _scaleY; set => _scaleY = value; }
        public float TransY { get => _transY; set => _transY = value; }
        public float Persp0 { get => _persp0; set => _persp0 = value; }
        public float Persp1 { get => _persp1; set => _persp1 = value; }
        public float Persp2 { get => _persp2; set => _persp2 = value; }

        public bool IsIdentity => Equals(Identity);
        public bool IsInvertible => TryInvert(out _);

        public float[] Values
        {
            get => [_scaleX, _skewX, _transX, _skewY, _scaleY, _transY, _persp0, _persp1, _persp2];
            set
            {
                if (value is null || value.Length < 9) throw new ArgumentException(nameof(value));
                _scaleX = value[0]; _skewX = value[1]; _transX = value[2];
                _skewY = value[3]; _scaleY = value[4]; _transY = value[5];
                _persp0 = value[6]; _persp1 = value[7]; _persp2 = value[8];
            }
        }

        public void GetValues(float[] values)
        {
            if (values is null || values.Length < 9) throw new ArgumentException(nameof(values));
            values[0] = _scaleX; values[1] = _skewX; values[2] = _transX;
            values[3] = _skewY; values[4] = _scaleY; values[5] = _transY;
            values[6] = _persp0; values[7] = _persp1; values[8] = _persp2;
        }

        internal void CopyTo(Span<float> dst)
        {
            dst[0] = _scaleX; dst[1] = _skewX; dst[2] = _transX;
            dst[3] = _skewY; dst[4] = _scaleY; dst[5] = _transY;
            dst[6] = _persp0; dst[7] = _persp1; dst[8] = _persp2;
        }

        public static SKMatrix CreateIdentity() => Identity;
        public static SKMatrix CreateTranslation(float x, float y) => new(1, 0, x, 0, 1, y, 0, 0, 1);
        public static SKMatrix CreateScale(float x, float y) => new(x, 0, 0, 0, y, 0, 0, 0, 1);
        public static SKMatrix CreateScale(float x, float y, float pivotX, float pivotY) => new(x, 0, pivotX - x * pivotX, 0, y, pivotY - y * pivotY, 0, 0, 1);
        public static SKMatrix CreateScaleTranslation(float sx, float sy, float tx, float ty) => new(sx, 0, tx, 0, sy, ty, 0, 0, 1);
        public static SKMatrix CreateSkew(float x, float y) => new(1, x, 0, y, 1, 0, 0, 0, 1);
        public static SKMatrix CreateRotation(float radians)
        {
            (float s, float c) = MathF.SinCos(radians);
            return new(c, -s, 0, s, c, 0, 0, 0, 1);
        }
        public static SKMatrix CreateRotation(float radians, float pivotX, float pivotY)
        {
            (float s, float c) = MathF.SinCos(radians);
            float tx = pivotX - pivotX * c + pivotY * s;
            float ty = pivotY - pivotX * s - pivotY * c;
            return new(c, -s, tx, s, c, ty, 0, 0, 1);
        }
        public static SKMatrix CreateRotationDegrees(float degrees) => CreateRotation(degrees * (MathF.PI / 180f));
        public static SKMatrix CreateRotationDegrees(float degrees, float pivotX, float pivotY) => CreateRotation(degrees * (MathF.PI / 180f), pivotX, pivotY);

        public static SKMatrix Concat(SKMatrix first, SKMatrix second)
        {
            return new SKMatrix(
                first._scaleX * second._scaleX + first._skewX * second._skewY + first._transX * second._persp0,
                first._scaleX * second._skewX + first._skewX * second._scaleY + first._transX * second._persp1,
                first._scaleX * second._transX + first._skewX * second._transY + first._transX * second._persp2,
                first._skewY * second._scaleX + first._scaleY * second._skewY + first._transY * second._persp0,
                first._skewY * second._skewX + first._scaleY * second._scaleY + first._transY * second._persp1,
                first._skewY * second._transX + first._scaleY * second._transY + first._transY * second._persp2,
                first._persp0 * second._scaleX + first._persp1 * second._skewY + first._persp2 * second._persp0,
                first._persp0 * second._skewX + first._persp1 * second._scaleY + first._persp2 * second._persp1,
                first._persp0 * second._transX + first._persp1 * second._transY + first._persp2 * second._persp2);
        }

        public static void Concat(ref SKMatrix target, SKMatrix first, SKMatrix second) => target = Concat(first, second);
        public SKMatrix PreConcat(SKMatrix matrix) => Concat(this, matrix);
        public SKMatrix PostConcat(SKMatrix matrix) => Concat(matrix, this);

        public bool TryInvert(out SKMatrix inverse)
        {
            double det = (double)_scaleX * ((double)_scaleY * _persp2 - (double)_transY * _persp1)
                       - (double)_skewX * ((double)_skewY * _persp2 - (double)_transY * _persp0)
                       + (double)_transX * ((double)_skewY * _persp1 - (double)_scaleY * _persp0);
            if (!double.IsFinite(det) || Math.Abs(det) <= 1e-30) { inverse = Empty; return false; }
            double inv = 1.0 / det;
            float m00 = (float)(((double)_scaleY * _persp2 - (double)_transY * _persp1) * inv);
            float m01 = (float)(((double)_transX * _persp1 - (double)_skewX * _persp2) * inv);
            float m02 = (float)(((double)_skewX * _transY - (double)_transX * _scaleY) * inv);
            float m10 = (float)(((double)_transY * _persp0 - (double)_skewY * _persp2) * inv);
            float m11 = (float)(((double)_scaleX * _persp2 - (double)_transX * _persp0) * inv);
            float m12 = (float)(((double)_transX * _skewY - (double)_scaleX * _transY) * inv);
            float m20 = (float)(((double)_skewY * _persp1 - (double)_scaleY * _persp0) * inv);
            float m21 = (float)(((double)_skewX * _persp0 - (double)_scaleX * _persp1) * inv);
            float m22 = (float)(((double)_scaleX * _scaleY - (double)_skewX * _skewY) * inv);
            if (!float.IsFinite(m00) || !float.IsFinite(m01) || !float.IsFinite(m02) ||
                !float.IsFinite(m10) || !float.IsFinite(m11) || !float.IsFinite(m12) ||
                !float.IsFinite(m20) || !float.IsFinite(m21) || !float.IsFinite(m22))
            {
                inverse = Empty;
                return false;
            }
            inverse = new SKMatrix(m00, m01, m02, m10, m11, m12, m20, m21, m22);
            return true;
        }

        public SKMatrix Invert() => TryInvert(out var inv) ? inv : Empty;

        public SKPoint MapPoint(float x, float y)
        {
            float w = _persp0 * x + _persp1 * y + _persp2;
            float invW = w != 0f ? 1f / w : 1f;
            return new((_scaleX * x + _skewX * y + _transX) * invW, (_skewY * x + _scaleY * y + _transY) * invW);
        }
        public SKPoint MapPoint(SKPoint point) => MapPoint(point.X, point.Y);
        public void MapPoints(Span<SKPoint> result, ReadOnlySpan<SKPoint> points)
        {
            int n = Math.Min(result.Length, points.Length);
            for (int i = 0; i < n; i++) result[i] = MapPoint(points[i]);
        }
        public void MapPoints(SKPoint[] result, SKPoint[] points)
        {
            if (result is null || points is null) return;
            MapPoints(result.AsSpan(), points.AsSpan());
        }
        public SKPoint[] MapPoints(SKPoint[] points)
        {
            if (points is null) return Array.Empty<SKPoint>();
            var res = new SKPoint[points.Length];
            MapPoints(res.AsSpan(), points.AsSpan());
            return res;
        }
        public SKPoint MapVector(float x, float y) => new(_scaleX * x + _skewX * y, _skewY * x + _scaleY * y);
        public SKPoint MapVector(SKPoint vector) => MapVector(vector.X, vector.Y);
        public void MapVectors(Span<SKPoint> result, ReadOnlySpan<SKPoint> vectors)
        {
            int n = Math.Min(result.Length, vectors.Length);
            for (int i = 0; i < n; i++) result[i] = MapVector(vectors[i]);
        }
        public void MapVectors(SKPoint[] result, SKPoint[] vectors)
        {
            if (result is null || vectors is null) return;
            MapVectors(result.AsSpan(), vectors.AsSpan());
        }
        public SKPoint[] MapVectors(SKPoint[] vectors)
        {
            if (vectors is null) return Array.Empty<SKPoint>();
            var res = new SKPoint[vectors.Length];
            MapVectors(res.AsSpan(), vectors.AsSpan());
            return res;
        }
        public float MapRadius(float radius)
        {
            var vx = MapVector(radius, 0f);
            var vy = MapVector(0f, radius);
            return MathF.Sqrt(vx.Length * vy.Length);
        }
        public SKRect MapRect(SKRect source)
        {
            var p1 = MapPoint(source.Left, source.Top);
            var p2 = MapPoint(source.Right, source.Top);
            var p3 = MapPoint(source.Left, source.Bottom);
            var p4 = MapPoint(source.Right, source.Bottom);
            return new SKRect(
                MathF.Min(MathF.Min(p1.X, p2.X), MathF.Min(p3.X, p4.X)),
                MathF.Min(MathF.Min(p1.Y, p2.Y), MathF.Min(p3.Y, p4.Y)),
                MathF.Max(MathF.Max(p1.X, p2.X), MathF.Max(p3.X, p4.X)),
                MathF.Max(MathF.Max(p1.Y, p2.Y), MathF.Max(p3.Y, p4.Y)));
        }

        public bool Equals(SKMatrix obj) =>
            _scaleX == obj._scaleX && _skewX == obj._skewX && _transX == obj._transX &&
            _skewY == obj._skewY && _scaleY == obj._scaleY && _transY == obj._transY &&
            _persp0 == obj._persp0 && _persp1 == obj._persp1 && _persp2 == obj._persp2;
        public override bool Equals(object? obj) => obj is SKMatrix m && Equals(m);
        public override int GetHashCode() => HashCode.Combine(_scaleX, _skewX, _transX, _skewY, _scaleY, _transY, _persp0, _persp2);
        public static bool operator ==(SKMatrix left, SKMatrix right) => left.Equals(right);
        public static bool operator !=(SKMatrix left, SKMatrix right) => !left.Equals(right);
    }

    public partial struct SKMatrix44
    {
        public static readonly SKMatrix44 Empty = default;
        public static readonly SKMatrix44 Identity = new(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1);

        public SKMatrix44() : this(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1) { }
        public SKMatrix44(SKMatrix src) : this(
            src.ScaleX, src.SkewX, 0, src.TransX,
            src.SkewY, src.ScaleY, 0, src.TransY,
            0, 0, 1, 0,
            src.Persp0, src.Persp1, 0, src.Persp2) { }
        public SKMatrix44(SKMatrix44 src) => this = src;
        public SKMatrix44(float m00, float m01, float m02, float m03, float m10, float m11, float m12, float m13, float m20, float m21, float m22, float m23, float m30, float m31, float m32, float m33)
        {
            M00 = m00; M01 = m01; M02 = m02; M03 = m03;
            M10 = m10; M11 = m11; M12 = m12; M13 = m13;
            M20 = m20; M21 = m21; M22 = m22; M23 = m23;
            M30 = m30; M31 = m31; M32 = m32; M33 = m33;
        }

        public float M00 { get; set; } public float M01 { get; set; } public float M02 { get; set; } public float M03 { get; set; }
        public float M10 { get; set; } public float M11 { get; set; } public float M12 { get; set; } public float M13 { get; set; }
        public float M20 { get; set; } public float M21 { get; set; } public float M22 { get; set; } public float M23 { get; set; }
        public float M30 { get; set; } public float M31 { get; set; } public float M32 { get; set; } public float M33 { get; set; }

        public float this[int row, int column]
        {
            get => (row, column) switch
            {
                (0, 0) => M00, (0, 1) => M01, (0, 2) => M02, (0, 3) => M03,
                (1, 0) => M10, (1, 1) => M11, (1, 2) => M12, (1, 3) => M13,
                (2, 0) => M20, (2, 1) => M21, (2, 2) => M22, (2, 3) => M23,
                (3, 0) => M30, (3, 1) => M31, (3, 2) => M32, (3, 3) => M33,
                _ => throw new ArgumentOutOfRangeException(),
            };
            set
            {
                switch (row, column)
                {
                    case (0, 0): M00 = value; break; case (0, 1): M01 = value; break; case (0, 2): M02 = value; break; case (0, 3): M03 = value; break;
                    case (1, 0): M10 = value; break; case (1, 1): M11 = value; break; case (1, 2): M12 = value; break; case (1, 3): M13 = value; break;
                    case (2, 0): M20 = value; break; case (2, 1): M21 = value; break; case (2, 2): M22 = value; break; case (2, 3): M23 = value; break;
                    case (3, 0): M30 = value; break; case (3, 1): M31 = value; break; case (3, 2): M32 = value; break; case (3, 3): M33 = value; break;
                    default: throw new ArgumentOutOfRangeException();
                }
            }
        }

        public SKMatrix Matrix => new(M00, M01, M03, M10, M11, M13, M30, M31, M33);
        public bool IsInvertible => TryInvert(out _);

        public static SKMatrix44 CreateIdentity() => Identity;
        public static SKMatrix44 CreateTranslation(float x, float y, float z) => new(1, 0, 0, x, 0, 1, 0, y, 0, 0, 1, z, 0, 0, 0, 1);
        public static SKMatrix44 CreateScale(float x, float y, float z) => new(x, 0, 0, 0, 0, y, 0, 0, 0, 0, z, 0, 0, 0, 0, 1);
        public static SKMatrix44 CreateScale(float x, float y, float z, float pivotX, float pivotY, float pivotZ)
            => new(x, 0, 0, pivotX - x * pivotX, 0, y, 0, pivotY - y * pivotY, 0, 0, z, pivotZ - z * pivotZ, 0, 0, 0, 1);
        public static SKMatrix44 CreateRotation(float x, float y, float z, float radians)
        {
            float len = MathF.Sqrt(x * x + y * y + z * z);
            if (len <= 0f) return Identity;
            x /= len; y /= len; z /= len;
            (float s, float c) = MathF.SinCos(radians);
            float t = 1f - c;
            return new(
                t * x * x + c, t * x * y - s * z, t * x * z + s * y, 0,
                t * x * y + s * z, t * y * y + c, t * y * z - s * x, 0,
                t * x * z - s * y, t * y * z + s * x, t * z * z + c, 0,
                0, 0, 0, 1);
        }
        public static SKMatrix44 CreateRotationDegrees(float x, float y, float z, float degrees)
            => CreateRotation(x, y, z, degrees * (MathF.PI / 180f));

        public static SKMatrix44 FromRowMajor(ReadOnlySpan<float> src)
            => new(src[0], src[1], src[2], src[3], src[4], src[5], src[6], src[7], src[8], src[9], src[10], src[11], src[12], src[13], src[14], src[15]);
        public static SKMatrix44 FromColumnMajor(ReadOnlySpan<float> src)
            => new(src[0], src[4], src[8], src[12], src[1], src[5], src[9], src[13], src[2], src[6], src[10], src[14], src[3], src[7], src[11], src[15]);

        public float[] ToRowMajor() => [M00, M01, M02, M03, M10, M11, M12, M13, M20, M21, M22, M23, M30, M31, M32, M33];
        public void ToRowMajor(Span<float> dst)
        {
            dst[0] = M00; dst[1] = M01; dst[2] = M02; dst[3] = M03;
            dst[4] = M10; dst[5] = M11; dst[6] = M12; dst[7] = M13;
            dst[8] = M20; dst[9] = M21; dst[10] = M22; dst[11] = M23;
            dst[12] = M30; dst[13] = M31; dst[14] = M32; dst[15] = M33;
        }
        public float[] ToColumnMajor() => [M00, M10, M20, M30, M01, M11, M21, M31, M02, M12, M22, M32, M03, M13, M23, M33];
        public void ToColumnMajor(Span<float> dst)
        {
            dst[0] = M00; dst[1] = M10; dst[2] = M20; dst[3] = M30;
            dst[4] = M01; dst[5] = M11; dst[6] = M21; dst[7] = M31;
            dst[8] = M02; dst[9] = M12; dst[10] = M22; dst[11] = M32;
            dst[12] = M03; dst[13] = M13; dst[14] = M23; dst[15] = M33;
        }

        private Matrix4x4 ToSystemMatrix() => new(M00, M10, M20, M30, M01, M11, M21, M31, M02, M12, M22, M32, M03, M13, M23, M33);
        private static SKMatrix44 FromSystemMatrix(Matrix4x4 m) => new(m.M11, m.M21, m.M31, m.M41, m.M12, m.M22, m.M32, m.M42, m.M13, m.M23, m.M33, m.M43, m.M14, m.M24, m.M34, m.M44);

        public float Determinant() => ToSystemMatrix().GetDeterminant();
        public bool TryInvert(out SKMatrix44 inverse)
        {
            if (Matrix4x4.Invert(ToSystemMatrix(), out var inv))
            {
                inverse = FromSystemMatrix(inv);
                return true;
            }
            inverse = Empty;
            return false;
        }
        public SKMatrix44 Invert() => TryInvert(out var inv) ? inv : Empty;
        public SKMatrix44 Transpose() => new(M00, M10, M20, M30, M01, M11, M21, M31, M02, M12, M22, M32, M03, M13, M23, M33);

        public static SKMatrix44 Add(SKMatrix44 value1, SKMatrix44 value2) => new(
            value1.M00 + value2.M00, value1.M01 + value2.M01, value1.M02 + value2.M02, value1.M03 + value2.M03,
            value1.M10 + value2.M10, value1.M11 + value2.M11, value1.M12 + value2.M12, value1.M13 + value2.M13,
            value1.M20 + value2.M20, value1.M21 + value2.M21, value1.M22 + value2.M22, value1.M23 + value2.M23,
            value1.M30 + value2.M30, value1.M31 + value2.M31, value1.M32 + value2.M32, value1.M33 + value2.M33);
        public static SKMatrix44 Subtract(SKMatrix44 value1, SKMatrix44 value2) => new(
            value1.M00 - value2.M00, value1.M01 - value2.M01, value1.M02 - value2.M02, value1.M03 - value2.M03,
            value1.M10 - value2.M10, value1.M11 - value2.M11, value1.M12 - value2.M12, value1.M13 - value2.M13,
            value1.M20 - value2.M20, value1.M21 - value2.M21, value1.M22 - value2.M22, value1.M23 - value2.M23,
            value1.M30 - value2.M30, value1.M31 - value2.M31, value1.M32 - value2.M32, value1.M33 - value2.M33);
        public static SKMatrix44 Negate(SKMatrix44 value) => new(
            -value.M00, -value.M01, -value.M02, -value.M03,
            -value.M10, -value.M11, -value.M12, -value.M13,
            -value.M20, -value.M21, -value.M22, -value.M23,
            -value.M30, -value.M31, -value.M32, -value.M33);
        public static SKMatrix44 Multiply(SKMatrix44 value1, float value2) => new(
            value1.M00 * value2, value1.M01 * value2, value1.M02 * value2, value1.M03 * value2,
            value1.M10 * value2, value1.M11 * value2, value1.M12 * value2, value1.M13 * value2,
            value1.M20 * value2, value1.M21 * value2, value1.M22 * value2, value1.M23 * value2,
            value1.M30 * value2, value1.M31 * value2, value1.M32 * value2, value1.M33 * value2);
        public static SKMatrix44 Concat(SKMatrix44 first, SKMatrix44 second) => new(
            first.M00 * second.M00 + first.M01 * second.M10 + first.M02 * second.M20 + first.M03 * second.M30,
            first.M00 * second.M01 + first.M01 * second.M11 + first.M02 * second.M21 + first.M03 * second.M31,
            first.M00 * second.M02 + first.M01 * second.M12 + first.M02 * second.M22 + first.M03 * second.M32,
            first.M00 * second.M03 + first.M01 * second.M13 + first.M02 * second.M23 + first.M03 * second.M33,
            first.M10 * second.M00 + first.M11 * second.M10 + first.M12 * second.M20 + first.M13 * second.M30,
            first.M10 * second.M01 + first.M11 * second.M11 + first.M12 * second.M21 + first.M13 * second.M31,
            first.M10 * second.M02 + first.M11 * second.M12 + first.M12 * second.M22 + first.M13 * second.M32,
            first.M10 * second.M03 + first.M11 * second.M13 + first.M12 * second.M23 + first.M13 * second.M33,
            first.M20 * second.M00 + first.M21 * second.M10 + first.M22 * second.M20 + first.M23 * second.M30,
            first.M20 * second.M01 + first.M21 * second.M11 + first.M22 * second.M21 + first.M23 * second.M31,
            first.M20 * second.M02 + first.M21 * second.M12 + first.M22 * second.M22 + first.M23 * second.M32,
            first.M20 * second.M03 + first.M21 * second.M13 + first.M22 * second.M23 + first.M23 * second.M33,
            first.M30 * second.M00 + first.M31 * second.M10 + first.M32 * second.M20 + first.M33 * second.M30,
            first.M30 * second.M01 + first.M31 * second.M11 + first.M32 * second.M21 + first.M33 * second.M31,
            first.M30 * second.M02 + first.M31 * second.M12 + first.M32 * second.M22 + first.M33 * second.M32,
            first.M30 * second.M03 + first.M31 * second.M13 + first.M32 * second.M23 + first.M33 * second.M33);
        public static void Concat(ref SKMatrix44 target, SKMatrix44 first, SKMatrix44 second) => target = Concat(first, second);
        public static SKMatrix44 Multiply(SKMatrix44 value1, SKMatrix44 value2) => Concat(value1, value2);
        public SKMatrix44 PreConcat(SKMatrix44 matrix) => Concat(this, matrix);
        public SKMatrix44 PostConcat(SKMatrix44 matrix) => Concat(matrix, this);

        public SKPoint MapPoint(float x, float y)
        {
            float w = M30 * x + M31 * y + M33;
            float invW = w != 0f ? 1f / w : 1f;
            return new((M00 * x + M01 * y + M03) * invW, (M10 * x + M11 * y + M13) * invW);
        }
        public SKPoint MapPoint(SKPoint point) => MapPoint(point.X, point.Y);
        public SKPoint3 MapPoint(float x, float y, float z)
        {
            float w = M30 * x + M31 * y + M32 * z + M33;
            float invW = w != 0f ? 1f / w : 1f;
            return new((M00 * x + M01 * y + M02 * z + M03) * invW, (M10 * x + M11 * y + M12 * z + M13) * invW, (M20 * x + M21 * y + M22 * z + M23) * invW);
        }
        public SKPoint3 MapPoint(SKPoint3 point) => MapPoint(point.X, point.Y, point.Z);

        public static implicit operator SKMatrix44(SKMatrix matrix) => new(matrix);
        public static implicit operator Matrix4x4(SKMatrix44 matrix) => matrix.ToSystemMatrix();
        public static implicit operator SKMatrix44(Matrix4x4 matrix) => FromSystemMatrix(matrix);
        public static SKMatrix44 operator +(SKMatrix44 value1, SKMatrix44 value2) => Add(value1, value2);
        public static SKMatrix44 operator -(SKMatrix44 value1, SKMatrix44 value2) => Subtract(value1, value2);
        public static SKMatrix44 operator -(SKMatrix44 value) => Negate(value);
        public static SKMatrix44 operator *(SKMatrix44 value1, SKMatrix44 value2) => Multiply(value1, value2);
        public static SKMatrix44 operator *(SKMatrix44 value1, float value2) => Multiply(value1, value2);

        public bool Equals(SKMatrix44 obj) =>
            M00 == obj.M00 && M01 == obj.M01 && M02 == obj.M02 && M03 == obj.M03 &&
            M10 == obj.M10 && M11 == obj.M11 && M12 == obj.M12 && M13 == obj.M13 &&
            M20 == obj.M20 && M21 == obj.M21 && M22 == obj.M22 && M23 == obj.M23 &&
            M30 == obj.M30 && M31 == obj.M31 && M32 == obj.M32 && M33 == obj.M33;
        public override bool Equals(object? obj) => obj is SKMatrix44 m && Equals(m);
        public override int GetHashCode() => HashCode.Combine(M00, M11, M22, M33, M03, M13, M23);
        public static bool operator ==(SKMatrix44 left, SKMatrix44 right) => left.Equals(right);
        public static bool operator !=(SKMatrix44 left, SKMatrix44 right) => !left.Equals(right);
    }

    public readonly partial struct SKCubicResampler
    {
        public static readonly SKCubicResampler CatmullRom = new(0f, 0.5f);
        public static readonly SKCubicResampler Mitchell = new(1f / 3f, 1f / 3f);
        private readonly float _b, _c;
        public SKCubicResampler(float b, float c) { _b = b; _c = c; }
        public float B => _b;
        public float C => _c;
        public bool Equals(SKCubicResampler obj) => _b == obj._b && _c == obj._c;
        public override bool Equals(object? obj) => obj is SKCubicResampler r && Equals(r);
        public override int GetHashCode() => HashCode.Combine(_b, _c);
        public static bool operator ==(SKCubicResampler left, SKCubicResampler right) => left.Equals(right);
        public static bool operator !=(SKCubicResampler left, SKCubicResampler right) => !left.Equals(right);
    }

    public readonly partial struct SKSamplingOptions
    {
        public static readonly SKSamplingOptions Default = new(SKFilterMode.Nearest, SKMipmapMode.None);
        private readonly int _maxAniso;
        private readonly bool _useCubic;
        private readonly SKCubicResampler _cubic;
        private readonly SKFilterMode _filter;
        private readonly SKMipmapMode _mipmap;

        public SKSamplingOptions(SKFilterMode filter) : this(filter, SKMipmapMode.None) { }
        public SKSamplingOptions(SKFilterMode filter, SKMipmapMode mipmap) { _filter = filter; _mipmap = mipmap; }
        public SKSamplingOptions(SKCubicResampler resampler) { _useCubic = true; _cubic = resampler; }
        public SKSamplingOptions(int maxAniso) { _maxAniso = maxAniso; }

        public int MaxAniso => _maxAniso;
        public bool IsAniso => _maxAniso > 0;
        public bool UseCubic => _useCubic;
        public SKCubicResampler Cubic => _cubic;
        public SKFilterMode Filter => _filter;
        public SKMipmapMode Mipmap => _mipmap;

        internal static SKSamplingOptions FromFilterQuality(SKFilterQuality quality) => quality switch
        {
            SKFilterQuality.Low => new SKSamplingOptions(SKFilterMode.Linear, SKMipmapMode.None),
            SKFilterQuality.Medium => new SKSamplingOptions(SKFilterMode.Linear, SKMipmapMode.Linear),
            SKFilterQuality.High => new SKSamplingOptions(SKCubicResampler.Mitchell),
            _ => Default,
        };

        internal FerroSkiaSamplingNative ToNative() => new()
        {
            MaxAniso = _maxAniso,
            UseCubic = _useCubic ? 1 : 0,
            CubicB = _cubic.B,
            CubicC = _cubic.C,
            Filter = (int)_filter,
            Mipmap = (int)_mipmap,
        };

        public bool Equals(SKSamplingOptions obj) => _maxAniso == obj._maxAniso && _useCubic == obj._useCubic && _cubic == obj._cubic && _filter == obj._filter && _mipmap == obj._mipmap;
        public override bool Equals(object? obj) => obj is SKSamplingOptions o && Equals(o);
        public override int GetHashCode() => HashCode.Combine(_maxAniso, _useCubic, _cubic, _filter, _mipmap);
        public static bool operator ==(SKSamplingOptions left, SKSamplingOptions right) => left.Equals(right);
        public static bool operator !=(SKSamplingOptions left, SKSamplingOptions right) => !left.Equals(right);
    }

    public partial struct SKImageInfo
    {
        public static readonly SKImageInfo Empty = default;
        public static readonly SKColorType PlatformColorType = SKColorType.Bgra8888;
        public static readonly int PlatformColorAlphaShift = 24;
        public static readonly int PlatformColorRedShift = 16;
        public static readonly int PlatformColorGreenShift = 8;
        public static readonly int PlatformColorBlueShift = 0;

        public int Width { get; set; }
        public int Height { get; set; }
        public SKColorType ColorType { get; set; }
        public SKAlphaType AlphaType { get; set; }
        public SKColorSpace? ColorSpace { get; set; }

        public SKImageInfo(int width, int height) : this(width, height, PlatformColorType, SKAlphaType.Premul, null) { }
        public SKImageInfo(int width, int height, SKColorType colorType) : this(width, height, colorType, SKAlphaType.Premul, null) { }
        public SKImageInfo(int width, int height, SKColorType colorType, SKAlphaType alphaType) : this(width, height, colorType, alphaType, null) { }
        public SKImageInfo(int width, int height, SKColorType colorType, SKAlphaType alphaType, SKColorSpace? colorspace)
        {
            Width = width; Height = height; ColorType = colorType; AlphaType = alphaType; ColorSpace = colorspace;
        }

        public int BytesPerPixel => ColorType.GetBytesPerPixel();
        public int BitsPerPixel => BytesPerPixel * 8;
        public int BitShiftPerPixel => ColorType.GetBitShiftPerPixel();
        public long RowBytes64 => (long)Width * BytesPerPixel;
        public int RowBytes => (int)RowBytes64;
        public long BytesSize64 => RowBytes64 * Height;
        public int BytesSize => (int)BytesSize64;
        public bool IsEmpty => Width <= 0 || Height <= 0;
        public bool IsOpaque => AlphaType == SKAlphaType.Opaque;
        public SKSizeI Size => new(Width, Height);
        public SKRectI Rect => SKRectI.Create(Width, Height);

        public SKImageInfo WithSize(int width, int height) => new(width, height, ColorType, AlphaType, ColorSpace);
        public SKImageInfo WithSize(SKSizeI size) => WithSize(size.Width, size.Height);
        public SKImageInfo WithColorType(SKColorType newColorType) => new(Width, Height, newColorType, AlphaType, ColorSpace);
        public SKImageInfo WithAlphaType(SKAlphaType newAlphaType) => new(Width, Height, ColorType, newAlphaType, ColorSpace);
        public SKImageInfo WithColorSpace(SKColorSpace? newColorSpace) => new(Width, Height, ColorType, AlphaType, newColorSpace);

        internal unsafe FerroSkiaImageInfoNative ToNative() => new()
        {
            Width = Width,
            Height = Height,
            ColorType = (int)ColorType,
            AlphaType = (int)AlphaType,
            ColorSpace = ColorSpace != null ? (void*)ColorSpace.Handle : null,
        };

        internal static SKImageInfo FromNative(in FerroSkiaImageInfoNative n) =>
            new(n.Width, n.Height, (SKColorType)n.ColorType, (SKAlphaType)n.AlphaType, null);

        public bool Equals(SKImageInfo obj) => Width == obj.Width && Height == obj.Height && ColorType == obj.ColorType && AlphaType == obj.AlphaType && Equals(ColorSpace, obj.ColorSpace);
        public override bool Equals(object? obj) => obj is SKImageInfo i && Equals(i);
        public override int GetHashCode() => HashCode.Combine(Width, Height, ColorType, AlphaType);
        public static bool operator ==(SKImageInfo left, SKImageInfo right) => left.Equals(right);
        public static bool operator !=(SKImageInfo left, SKImageInfo right) => !left.Equals(right);
    }

    public partial struct SKFontMetrics
    {
        internal float _top, _ascent, _descent, _bottom, _leading;
        internal float _avgCharWidth, _maxCharWidth, _xMin, _xMax, _xHeight, _capHeight;
        internal float? _underlineThickness, _underlinePosition, _strikeoutThickness, _strikeoutPosition;

        public float Top => _top;
        public float Ascent => _ascent;
        public float Descent => _descent;
        public float Bottom => _bottom;
        public float Leading => _leading;
        public float AverageCharacterWidth => _avgCharWidth;
        public float MaxCharacterWidth => _maxCharWidth;
        public float XMin => _xMin;
        public float XMax => _xMax;
        public float XHeight => _xHeight;
        public float CapHeight => _capHeight;
        public float? UnderlineThickness => _underlineThickness;
        public float? UnderlinePosition => _underlinePosition;
        public float? StrikeoutThickness => _strikeoutThickness;
        public float? StrikeoutPosition => _strikeoutPosition;

        internal static SKFontMetrics FromNative(in FerroSkiaFontMetricsNative n) => new()
        {
            _top = n.Top, _ascent = n.Ascent, _descent = n.Descent, _bottom = n.Bottom, _leading = n.Leading,
            _avgCharWidth = n.AvgCharWidth, _maxCharWidth = n.MaxCharWidth, _xMin = n.XMin, _xMax = n.XMax,
            _xHeight = n.XHeight, _capHeight = n.CapHeight,
            _underlineThickness = (n.Flags & (1u << 0)) != 0 ? n.UnderlineThickness : null,
            _underlinePosition = (n.Flags & (1u << 1)) != 0 ? n.UnderlinePosition : null,
            _strikeoutThickness = (n.Flags & (1u << 2)) != 0 ? n.StrikeoutThickness : null,
            _strikeoutPosition = (n.Flags & (1u << 3)) != 0 ? n.StrikeoutPosition : null,
        };

        public bool Equals(SKFontMetrics obj) =>
            _top == obj._top && _ascent == obj._ascent && _descent == obj._descent && _bottom == obj._bottom &&
            _leading == obj._leading && _avgCharWidth == obj._avgCharWidth && _maxCharWidth == obj._maxCharWidth &&
            _xMin == obj._xMin && _xMax == obj._xMax && _xHeight == obj._xHeight && _capHeight == obj._capHeight &&
            _underlineThickness == obj._underlineThickness && _underlinePosition == obj._underlinePosition &&
            _strikeoutThickness == obj._strikeoutThickness && _strikeoutPosition == obj._strikeoutPosition;
        public override bool Equals(object? obj) => obj is SKFontMetrics m && Equals(m);
        public override int GetHashCode() => HashCode.Combine(_top, _ascent, _descent, _bottom, _leading, _xHeight, _capHeight);
        public static bool operator ==(SKFontMetrics left, SKFontMetrics right) => left.Equals(right);
        public static bool operator !=(SKFontMetrics left, SKFontMetrics right) => !left.Equals(right);
    }

    public partial struct SKJpegEncoderOptions
    {
        public static readonly SKJpegEncoderOptions Default = new(100, SKJpegEncoderDownsample.Downsample420, SKJpegEncoderAlphaOption.Ignore);

        private readonly int _quality;
        private readonly SKJpegEncoderDownsample _downsample;
        private readonly SKJpegEncoderAlphaOption _alphaOption;

        public SKJpegEncoderOptions(int quality) : this(quality, SKJpegEncoderDownsample.Downsample420, SKJpegEncoderAlphaOption.Ignore) { }
        public SKJpegEncoderOptions(int quality, SKJpegEncoderDownsample downsample, SKJpegEncoderAlphaOption alphaOption)
        {
            _quality = quality;
            _downsample = downsample;
            _alphaOption = alphaOption;
        }

        public int Quality => _quality;
        public SKJpegEncoderDownsample Downsample => _downsample;
        public SKJpegEncoderAlphaOption AlphaOption => _alphaOption;

        public bool Equals(SKJpegEncoderOptions obj) => _quality == obj._quality && _downsample == obj._downsample && _alphaOption == obj._alphaOption;
        public override bool Equals(object? obj) => obj is SKJpegEncoderOptions o && Equals(o);
        public override int GetHashCode() => HashCode.Combine(_quality, _downsample, _alphaOption);
        public static bool operator ==(SKJpegEncoderOptions left, SKJpegEncoderOptions right) => left.Equals(right);
        public static bool operator !=(SKJpegEncoderOptions left, SKJpegEncoderOptions right) => !left.Equals(right);
    }

    public partial struct SKWebpEncoderOptions
    {
        public static readonly SKWebpEncoderOptions Default = new(SKWebpEncoderCompression.Lossy, 100f);

        private readonly SKWebpEncoderCompression _compression;
        private readonly float _quality;

        public SKWebpEncoderOptions(SKWebpEncoderCompression compression, float quality)
        {
            _compression = compression;
            _quality = quality;
        }

        public SKWebpEncoderCompression Compression => _compression;
        public float Quality => _quality;

        public bool Equals(SKWebpEncoderOptions obj) => _compression == obj._compression && _quality == obj._quality;
        public override bool Equals(object? obj) => obj is SKWebpEncoderOptions o && Equals(o);
        public override int GetHashCode() => HashCode.Combine(_compression, _quality);
        public static bool operator ==(SKWebpEncoderOptions left, SKWebpEncoderOptions right) => left.Equals(right);
        public static bool operator !=(SKWebpEncoderOptions left, SKWebpEncoderOptions right) => !left.Equals(right);
    }

    public static partial class SkiaExtensions
    {
        public static int GetBytesPerPixel(this SKColorType colorType) => colorType switch
        {
            SKColorType.Alpha8 or SKColorType.Gray8 or SKColorType.R8Unorm => 1,
            SKColorType.Rgb565 or SKColorType.Argb4444 or SKColorType.Rg88 or SKColorType.Alpha16 or SKColorType.AlphaF16 or SKColorType.R16Unorm or SKColorType.RF16 => 2,
            SKColorType.Rgba8888 or SKColorType.Rgb888x or SKColorType.Bgra8888 or SKColorType.Rgba1010102 or SKColorType.Rgb101010x or SKColorType.Bgra1010102 or SKColorType.Bgr101010x or SKColorType.Bgr101010xXR or SKColorType.Srgba8888 or SKColorType.Rg1616 or SKColorType.RgF16 => 4,
            SKColorType.RgbaF16 or SKColorType.RgbaF16Clamped or SKColorType.Rgba16161616 or SKColorType.Rgba10x6 or SKColorType.Bgra10101010XR or SKColorType.RgbF16F16F16x => 8,
            SKColorType.RgbaF32 => 16,
            _ => 0,
        };

        public static int GetBitShiftPerPixel(this SKColorType colorType) => GetBytesPerPixel(colorType) switch
        {
            1 => 0, 2 => 1, 4 => 2, 8 => 3, 16 => 4, _ => 0,
        };

        public static SKAlphaType GetAlphaType(this SKColorType colorType, SKAlphaType alphaType = SKAlphaType.Premul) =>
            colorType is SKColorType.Rgb565 or SKColorType.Rgb888x or SKColorType.Gray8 or SKColorType.Rgb101010x or SKColorType.Bgr101010x or SKColorType.Bgr101010xXR or SKColorType.RgbF16F16F16x
                ? SKAlphaType.Opaque
                : alphaType;
    }

    [StructLayout(LayoutKind.Sequential)]
    public partial struct SKRotationScaleMatrix
    {
        public static readonly SKRotationScaleMatrix Empty = default;
        public static readonly SKRotationScaleMatrix Identity = new(1f, 0f, 0f, 0f);

        public float SCos { get; set; }
        public float SSin { get; set; }
        public float TX { get; set; }
        public float TY { get; set; }

        public SKRotationScaleMatrix(float scos, float ssin, float tx, float ty)
        {
            SCos = scos; SSin = ssin; TX = tx; TY = ty;
        }

        public static SKRotationScaleMatrix CreateIdentity() => Identity;
        public static SKRotationScaleMatrix CreateTranslation(float x, float y) => new(1f, 0f, x, y);
        public static SKRotationScaleMatrix CreateScale(float s) => new(s, 0f, 0f, 0f);
        public static SKRotationScaleMatrix CreateRotation(float radians, float anchorX, float anchorY)
            => Create(1f, radians, 0f, 0f, anchorX, anchorY);
        public static SKRotationScaleMatrix CreateRotationDegrees(float degrees, float anchorX, float anchorY)
            => CreateDegrees(1f, degrees, 0f, 0f, anchorX, anchorY);
        public static SKRotationScaleMatrix CreateDegrees(float scale, float degrees, float tx, float ty, float anchorX, float anchorY)
            => Create(scale, degrees * (MathF.PI / 180f), tx, ty, anchorX, anchorY);
        public static SKRotationScaleMatrix Create(float scale, float radians, float tx, float ty, float anchorX, float anchorY)
        {
            (float sin, float cos) = MathF.SinCos(radians);
            float scos = scale * cos;
            float ssin = scale * sin;
            float x = tx - scos * anchorX + ssin * anchorY;
            float y = ty - ssin * anchorX - scos * anchorY;
            return new(scos, ssin, x, y);
        }

        public SKMatrix ToMatrix() => new(SCos, -SSin, TX, SSin, SCos, TY, 0f, 0f, 1f);

        public bool Equals(SKRotationScaleMatrix obj) => SCos == obj.SCos && SSin == obj.SSin && TX == obj.TX && TY == obj.TY;
        public override bool Equals(object? obj) => obj is SKRotationScaleMatrix m && Equals(m);
        public override int GetHashCode() => HashCode.Combine(SCos, SSin, TX, TY);
        public static bool operator ==(SKRotationScaleMatrix left, SKRotationScaleMatrix right) => left.Equals(right);
        public static bool operator !=(SKRotationScaleMatrix left, SKRotationScaleMatrix right) => !left.Equals(right);
    }

    public partial struct SKHighContrastConfig
    {
        public static readonly SKHighContrastConfig Default = new(false, SKHighContrastConfigInvertStyle.NoInvert, 0f);

        public bool Grayscale { get; set; }
        public SKHighContrastConfigInvertStyle InvertStyle { get; set; }
        public float Contrast { get; set; }

        public SKHighContrastConfig(bool grayscale, SKHighContrastConfigInvertStyle invertStyle, float contrast)
        {
            Grayscale = grayscale; InvertStyle = invertStyle; Contrast = contrast;
        }

        public bool IsValid =>
            InvertStyle is SKHighContrastConfigInvertStyle.NoInvert or SKHighContrastConfigInvertStyle.InvertBrightness or SKHighContrastConfigInvertStyle.InvertLightness
            && Contrast >= -1f && Contrast <= 1f;

        public bool Equals(SKHighContrastConfig obj) => Grayscale == obj.Grayscale && InvertStyle == obj.InvertStyle && Contrast == obj.Contrast;
        public override bool Equals(object? obj) => obj is SKHighContrastConfig c && Equals(c);
        public override int GetHashCode() => HashCode.Combine(Grayscale, InvertStyle, Contrast);
        public static bool operator ==(SKHighContrastConfig left, SKHighContrastConfig right) => left.Equals(right);
        public static bool operator !=(SKHighContrastConfig left, SKHighContrastConfig right) => !left.Equals(right);
    }

    public partial class SKRoundRect
    {
        internal SKRect _rect;
        internal readonly SKPoint[] _radii = new SKPoint[4];

        public SKRoundRect() { GC.SuppressFinalize(this); }
        public SKRoundRect(SKRect rect) { GC.SuppressFinalize(this); SetRect(rect); }
        public SKRoundRect(SKRect rect, float radius) { GC.SuppressFinalize(this); SetRect(rect, radius, radius); }
        public SKRoundRect(SKRect rect, float xRadius, float yRadius) { GC.SuppressFinalize(this); SetRect(rect, xRadius, yRadius); }
        public SKRoundRect(SKRoundRect rrect)
        {
            GC.SuppressFinalize(this);
            if (rrect != null)
            {
                _rect = rrect._rect;
                Array.Copy(rrect._radii, _radii, 4);
            }
        }

        internal float[] Floats()
        {
            var values = new float[12];
            MemoryMarshal.Write(MemoryMarshal.AsBytes(values.AsSpan()), in _rect);
            MemoryMarshal.Cast<SKPoint, float>(_radii).CopyTo(values.AsSpan(4));
            return values;
        }

        internal void SetFloats(float[] values)
        {
            _rect = MemoryMarshal.Cast<float, SKRect>(values)[0];
            MemoryMarshal.Cast<float, SKPoint>(values.AsSpan(4)).CopyTo(_radii);
        }

        internal static SKRoundRect FromFloats(float[] values)
        {
            var made = new SKRoundRect();
            made.SetFloats(values);
            return made;
        }

        public SKRect Rect => _rect;
        public float Width => _rect.Width;
        public float Height => _rect.Height;
        public SKPoint[] Radii => (SKPoint[])_radii.Clone();
        public bool IsValid => !_rect.IsEmpty;

        public SKPoint GetRadii(SKRoundRectCorner corner) => _radii[(int)corner];
        public void SetEmpty() { _rect = SKRect.Empty; Array.Clear(_radii); }
        public void SetRect(SKRect rect) { _rect = rect; Array.Clear(_radii); }
        public void SetRect(SKRect rect, float xRadius, float yRadius)
        {
            _rect = rect;
            var r = new SKPoint(xRadius, yRadius);
            _radii[0] = _radii[1] = _radii[2] = _radii[3] = r;
        }
        public void SetOval(SKRect rect) => SetRect(rect, rect.Width * 0.5f, rect.Height * 0.5f);
        public void SetRectRadii(SKRect rect, SKPoint[] radii) => SetRectRadii(rect, (ReadOnlySpan<SKPoint>)radii);
        public void SetRectRadii(SKRect rect, ReadOnlySpan<SKPoint> radii)
        {
            _rect = rect;
            int n = Math.Min(4, radii.Length);
            for (int i = 0; i < n; i++) _radii[i] = radii[i];
            for (int i = n; i < 4; i++) _radii[i] = SKPoint.Empty;
        }
        public void Offset(float dx, float dy) => _rect.Offset(dx, dy);
        public void Offset(SKPoint pos) => _rect.Offset(pos);
        public void Inflate(float dx, float dy) => _rect.Inflate(dx, dy);
        public void Inflate(SKSize size) => _rect.Inflate(size);
        public void Deflate(float dx, float dy) => _rect.Inflate(-dx, -dy);
        public void Deflate(SKSize size) => _rect.Inflate(-size.Width, -size.Height);
    }
}
